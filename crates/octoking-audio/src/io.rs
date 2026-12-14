use std::fs::File;
use std::path::Path;

use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::buffer::AudioBuffer;

/// Loads an audio file (WAV fast-path via `hound`, or MP3/FLAC/OGG/M4A/AAC via `symphonia`).
pub fn load_audio_file(path: &Path) -> Result<AudioBuffer, String> {
    if !path.is_file() {
        return Err(format!("Audio file not found: {}", path.display()));
    }

    let is_wav = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("wav"))
        .unwrap_or(false);

    if is_wav {
        if let Ok(buf) = load_wav_hound(path) {
            return Ok(buf);
        }
    }

    load_with_symphonia(path)
}

fn load_wav_hound(path: &Path) -> Result<AudioBuffer, String> {
    let mut reader = WavReader::open(path).map_err(|e| format!("WAV open error: {e}"))?;
    let spec = reader.spec();
    let channels = spec.channels.max(1);
    let sample_rate = spec.sample_rate.max(1);

    let samples: Vec<f32> = match spec.sample_format {
        SampleFormat::Float => reader
            .samples::<f32>()
            .collect::<Result<Vec<f32>, _>>()
            .map_err(|e| format!("WAV decode error: {e}"))?,
        SampleFormat::Int => {
            let bits = spec.bits_per_sample;
            if bits == 0 || bits > 32 {
                return Err(format!("Unsupported WAV bit depth: {bits}"));
            }
            let max_val = ((1_i64 << (bits - 1)) as f32).max(1.0);
            reader
                .samples::<i32>()
                .map(|r| r.map(|v| v as f32 / max_val))
                .collect::<Result<Vec<f32>, _>>()
                .map_err(|e| format!("WAV decode error: {e}"))?
        }
    };

    Ok(AudioBuffer {
        samples,
        channels,
        sample_rate,
    })
}

fn load_with_symphonia(path: &Path) -> Result<AudioBuffer, String> {
    let file = File::open(path).map_err(|e| format!("Failed to open audio file: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| format!("Unsupported or invalid audio format: {e}"))?;

    let mut format = probed.format;
    let track = format
        .default_track()
        .ok_or_else(|| "No audio tracks found in file".to_string())?;

    let track_id = track.id;
    let codec_params = track.codec_params.clone();
    let mut decoder = symphonia::default::get_codecs()
        .make(&codec_params, &DecoderOptions::default())
        .map_err(|e| format!("Audio decoder initialization failed: {e}"))?;

    let mut sample_rate = codec_params.sample_rate.unwrap_or(0);
    let mut channels = codec_params.channels.map(|c| c.count() as u16).unwrap_or(0);
    let mut samples: Vec<f32> = Vec::new();
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(SymphoniaError::IoError(err))
                if err.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(SymphoniaError::ResetRequired) => {
                decoder.reset();
                continue;
            }
            Err(err) => return Err(format!("Error reading audio packet: {err}")),
        };

        if packet.track_id() != track_id {
            continue;
        }

        match decoder.decode(&packet) {
            Ok(decoded) => {
                let spec = *decoded.spec();
                if sample_rate == 0 {
                    sample_rate = spec.rate;
                }
                if channels == 0 {
                    channels = spec.channels.count() as u16;
                }
                let needed_cap = decoded.capacity() as u64;
                let sbuf = sample_buf.get_or_insert_with(|| SampleBuffer::new(needed_cap, spec));
                if sbuf.capacity() < decoded.capacity() {
                    *sbuf = SampleBuffer::new(needed_cap, spec);
                }
                sbuf.copy_interleaved_ref(decoded);
                samples.extend_from_slice(sbuf.samples());
            }
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(SymphoniaError::IoError(_)) => break,
            Err(err) => return Err(format!("Audio decode error: {err}")),
        }
    }

    if sample_rate == 0 || channels == 0 {
        return Err("Could not determine audio sample rate or channel count".to_string());
    }

    Ok(AudioBuffer {
        samples,
        channels,
        sample_rate,
    })
}

/// Saves an `AudioBuffer` as a 16-bit signed integer PCM WAV file.
pub fn save_wav_i16(path: &Path, buf: &AudioBuffer) -> Result<(), String> {
    let spec = WavSpec {
        channels: buf.channels.max(1),
        sample_rate: buf.sample_rate.max(1),
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut writer =
        WavWriter::create(path, spec).map_err(|e| format!("Failed to create WAV file: {e}"))?;
    for &s in &buf.samples {
        let clamped = s.clamp(-1.0, 1.0);
        let scaled = (clamped * i16::MAX as f32).round() as i16;
        writer
            .write_sample(scaled)
            .map_err(|e| format!("Failed writing WAV sample: {e}"))?;
    }
    writer
        .finalize()
        .map_err(|e| format!("Failed finalizing WAV file: {e}"))
}

/// Saves an `AudioBuffer` as a 32-bit IEEE float PCM WAV file.
pub fn save_wav_f32(path: &Path, buf: &AudioBuffer) -> Result<(), String> {
    let spec = WavSpec {
        channels: buf.channels.max(1),
        sample_rate: buf.sample_rate.max(1),
        bits_per_sample: 32,
        sample_format: SampleFormat::Float,
    };
    let mut writer =
        WavWriter::create(path, spec).map_err(|e| format!("Failed to create WAV file: {e}"))?;
    for &s in &buf.samples {
        writer
            .write_sample(s)
            .map_err(|e| format!("Failed writing WAV sample: {e}"))?;
    }
    writer
        .finalize()
        .map_err(|e| format!("Failed finalizing WAV file: {e}"))
}
