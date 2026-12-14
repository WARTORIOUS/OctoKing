use std::ffi::{c_void, CString};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use octoking_audio::{load_audio_file, save_wav_i16};

use crate::vlc_backend::{discover_vlc_dir, VlcApi};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConvertFormat {
    Wav,
    Mp3,
    Flac,
    Ogg,
    Mp4,
}

impl ConvertFormat {
    pub const ALL: &'static [ConvertFormat] = &[
        ConvertFormat::Wav,
        ConvertFormat::Mp3,
        ConvertFormat::Flac,
        ConvertFormat::Ogg,
        ConvertFormat::Mp4,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Wav => "WAV (Uncompressed PCM)",
            Self::Mp3 => "MP3 Audio",
            Self::Flac => "FLAC Lossless Audio",
            Self::Ogg => "OGG Vorbis Audio",
            Self::Mp4 => "MP4 (H.264 + AAC)",
        }
    }

    pub fn ext(self) -> &'static str {
        match self {
            Self::Wav => "wav",
            Self::Mp3 => "mp3",
            Self::Flac => "flac",
            Self::Ogg => "ogg",
            Self::Mp4 => "mp4",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ConvertJob {
    pub input: PathBuf,
    pub output: PathBuf,
    pub format: ConvertFormat,
    pub audio_bitrate_kbps: u32,
}

#[derive(Debug, Clone)]
pub enum ConvertProgress {
    Started(String),
    Finished(Result<PathBuf, String>),
}

/// Spawns a lazy one-shot background conversion / audio extraction job.
pub fn start_conversion(job: ConvertJob) -> Receiver<ConvertProgress> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(ConvertProgress::Started(format!(
            "Converting {} -> {}...",
            job.input.file_name().and_then(|n| n.to_str()).unwrap_or("input"),
            job.output.file_name().and_then(|n| n.to_str()).unwrap_or("output")
        )));

        let res = run_conversion(&job);
        let _ = tx.send(ConvertProgress::Finished(res));
    });
    rx
}

fn run_conversion(job: &ConvertJob) -> Result<PathBuf, String> {
    if !job.input.is_file() {
        return Err(format!("Input file does not exist: {}", job.input.display()));
    }
    if job.format == ConvertFormat::Wav {
        // Prefer pure-Rust WAV path when audio can be decoded cleanly by octoking-audio
        if let Ok(buf) = load_audio_file(&job.input) {
            save_wav_i16(&job.output, &buf)?;
            return Ok(job.output.clone());
        }
    }

    let Some(vlc_dir) = discover_vlc_dir() else {
        return Err("MP3/FLAC/OGG/MP4 transcoding requires VideoLAN libVLC; WAV fallback only supports audio sources.".to_string());
    };
    let api = VlcApi::load_from_dir(&vlc_dir)?;
    let instance = api.create_instance(&[]);
    if instance.is_null() {
        return Err("Failed to create libVLC instance for conversion".to_string());
    }

    let res = run_vlc_transcode(&api, instance, job);
    unsafe { (api.release)(instance) };
    res
}

fn build_sout_option(job: &ConvertJob) -> String {
    let dst = job.output.to_string_lossy().replace('"', "\\\"");
    let ab = job.audio_bitrate_kbps.clamp(64, 320);
    match job.format {
        ConvertFormat::Wav => format!(
            ":sout=#transcode{{acodec=s16l,channels=2,samplerate=44100}}:std{{access=file,mux=wav,dst=\"{dst}\"}}"
        ),
        ConvertFormat::Mp3 => format!(
            ":sout=#transcode{{acodec=mp3,ab={ab},channels=2,samplerate=44100}}:std{{access=file,mux=raw,dst=\"{dst}\"}}"
        ),
        ConvertFormat::Flac => format!(
            ":sout=#transcode{{acodec=flac,channels=2}}:std{{access=file,mux=raw,dst=\"{dst}\"}}"
        ),
        ConvertFormat::Ogg => format!(
            ":sout=#transcode{{acodec=vorb,ab={ab},channels=2}}:std{{access=file,mux=ogg,dst=\"{dst}\"}}"
        ),
        ConvertFormat::Mp4 => format!(
            ":sout=#transcode{{vcodec=h264,vb=2000,acodec=mp4a,ab={ab},channels=2}}:std{{access=file,mux=mp4,dst=\"{dst}\"}}"
        ),
    }
}

fn run_vlc_transcode(api: &VlcApi, instance: *mut c_void, job: &ConvertJob) -> Result<PathBuf, String> {
    let in_str = job.input.to_string_lossy().into_owned();
    let c_in = CString::new(in_str).map_err(|_| "Invalid NUL in input path")?;
    let media = unsafe { (api.media_new_path)(instance, c_in.as_ptr()) };
    if media.is_null() {
        return Err("libVLC failed to open conversion source".to_string());
    }

    // Add sout option dynamically if libvlc_media_add_option exists
    if let Ok(add_opt) = unsafe {
        api.lib.get::<unsafe extern "C" fn(*mut c_void, *const std::ffi::c_char)>(
            b"libvlc_media_add_option\0",
        )
    } {
        let sout = build_sout_option(job);
        if let Ok(cs) = CString::new(sout) {
            unsafe { add_opt(media, cs.as_ptr()) };
        }
    }

    let player = unsafe { (api.player_new)(instance) };
    if player.is_null() {
        unsafe { (api.media_release)(media) };
        return Err("libVLC could not create conversion player".to_string());
    }

    unsafe {
        (api.player_set_media)(player, media);
        (api.media_release)(media);
    }

    if unsafe { (api.player_play)(player) } != 0 {
        unsafe { (api.player_release)(player) };
        return Err("libVLC conversion failed to start".to_string());
    }

    // Wait until Ended (6) or Error (7), capped safely at 10 minutes
    let mut succeeded = false;
    for _ in 0..6000 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let st = unsafe { (api.player_get_state)(player) };
        if st == 6 {
            succeeded = true;
            break;
        }
        if st == 7 {
            break;
        }
    }

    unsafe {
        (api.player_stop)(player);
        (api.player_release)(player);
    }

    if succeeded && job.output.is_file() {
        Ok(job.output.clone())
    } else {
        Err("Media conversion did not complete cleanly (verify source format & libVLC plugins).".to_string())
    }
}
