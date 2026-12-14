use std::path::Path;
use std::time::Instant;

use octoking_audio::{load_audio_file, AudioBuffer, AudioPlayer};

use crate::backend::{
    AspectRatio, EqSettings, MediaBackend, MediaMetaInfo, PlaybackSnapshot, TrackInfo, VideoFrame,
};

/// Built-in pure-Rust audio fallback backend powered by `octoking-audio`.
pub struct NativeAudioBackend {
    player: AudioPlayer,
    source_buf: Option<AudioBuffer>,
    active_buf: Option<AudioBuffer>,
    meta: MediaMetaInfo,
    volume: f32,
    muted: bool,
    rate: f32,
    eq: EqSettings,
    is_playing: bool,
    is_paused: bool,
    cursor_secs: f64,
    last_tick: Instant,
    spectrum_cache: [f32; 16],
}

impl Default for NativeAudioBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeAudioBackend {
    pub fn new() -> Self {
        Self {
            player: AudioPlayer::new(),
            source_buf: None,
            active_buf: None,
            meta: MediaMetaInfo::default(),
            volume: 1.0,
            muted: false,
            rate: 1.0,
            eq: EqSettings::default(),
            is_playing: false,
            is_paused: false,
            cursor_secs: 0.0,
            last_tick: Instant::now(),
            spectrum_cache: [0.0; 16],
        }
    }

    fn build_processed_buffer(&self) -> Option<AudioBuffer> {
        let src = self.source_buf.as_ref()?;
        let mut buf = if (self.rate - 1.0).abs() > 0.01 {
            octoking_audio::change_speed(src, self.rate)
        } else {
            src.clone()
        };

        let effective_gain = if self.muted {
            0.0
        } else {
            let eq_boost_db = if self.eq.enabled {
                let avg = self.eq.bands_db.iter().sum::<f32>() / 10.0;
                self.eq.preamp_db + avg * 0.4
            } else {
                0.0
            };
            self.volume.clamp(0.0, 1.5) * 10.0_f32.powf(eq_boost_db / 20.0)
        };

        if (effective_gain - 1.0).abs() > 1e-4 {
            for s in &mut buf.samples {
                *s = (*s * effective_gain).clamp(-1.0, 1.0);
            }
        }
        Some(buf)
    }

    fn restart_from_source_secs(&mut self, src_secs: f64) -> Result<(), String> {
        let Some(processed) = self.build_processed_buffer() else {
            return Err("No audio loaded".to_string());
        };
        let scaled_secs = (src_secs / self.rate.max(0.25) as f64).max(0.0);
        let start_frame = ((scaled_secs * processed.sample_rate as f64).round() as usize)
            .min(processed.frame_count().saturating_sub(1));
        self.active_buf = Some(processed.clone());
        self.player.play(processed, None, start_frame, false)?;
        self.is_playing = true;
        self.is_paused = false;
        self.cursor_secs = src_secs;
        self.last_tick = Instant::now();
        Ok(())
    }

    fn update_spectrum_snapshot(&mut self) {
        if !self.is_playing || self.is_paused {
            for b in &mut self.spectrum_cache {
                *b *= 0.72;
            }
            return;
        }
        let Some(buf) = self.active_buf.as_ref() else {
            return;
        };
        let frame = self.player.position_frame();
        let ch = buf.channels.max(1) as usize;
        let total = buf.frame_count();
        if total == 0 || buf.samples.is_empty() {
            return;
        }
        let window_frames = (buf.sample_rate as usize / 30).clamp(64, 1536);
        let start_f = frame.min(total.saturating_sub(1));
        let end_f = (start_f + window_frames).min(total);
        let span = (end_f - start_f).max(1);

        // Simple per-band finite-difference & energy estimate across 16 perceptual windows
        let mut prev_l = 0.0_f32;
        let mut sums = [0.0_f32; 16];
        let mut diff_sums = [0.0_f32; 16];
        for (i, f) in (start_f..end_f).enumerate() {
            let s = buf.samples[f * ch];
            let diff = (s - prev_l).abs();
            prev_l = s;
            let bin = (i * 16) / span;
            sums[bin] += s.abs();
            diff_sums[bin] += diff;
        }
        let per_bin = (span as f32 / 16.0).max(1.0);
        let live_peak = self.player.live_peak().max(0.05);
        for band in 0..16 {
            let low_weight = 1.0 - (band as f32 / 15.0);
            let high_weight = band as f32 / 15.0;
            let raw = (sums[band] / per_bin) * (1.2 + low_weight * 0.9)
                + (diff_sums[band] / per_bin) * (0.4 + high_weight * 1.4);
            let scaled = (raw * 1.6).max(live_peak * (0.35 + 0.45 * low_weight)).clamp(0.0, 1.0);
            self.spectrum_cache[band] = self.spectrum_cache[band] * 0.35 + scaled * 0.65;
        }
    }
}

impl MediaBackend for NativeAudioBackend {
    fn backend_name(&self) -> &str {
        "Built-In Audio Engine"
    }

    fn backend_details(&self) -> String {
        "OctoKing Native Audio (symphonia + hound + cpal, MIT/Apache-2.0/MPL-2.0)".to_string()
    }

    fn supports_video(&self) -> bool {
        false
    }

    fn open_path(&mut self, path: &Path) -> Result<(), String> {
        self.stop();
        let buf = load_audio_file(path)?;
        let title = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Audio Track")
            .to_string();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_uppercase)
            .unwrap_or_else(|| "PCM".to_string());
        self.meta = MediaMetaInfo {
            title,
            artist: String::new(),
            album: String::new(),
            genre: String::new(),
            codec_summary: format!("{ext} • {} Hz • {} ch", buf.sample_rate, buf.channels),
            video_dims: None,
            source_label: path.to_string_lossy().into_owned(),
        };
        self.source_buf = Some(buf);
        self.cursor_secs = 0.0;
        self.restart_from_source_secs(0.0)
    }

    fn open_url(&mut self, _url: &str) -> Result<(), String> {
        Err("Network streams require VideoLAN libVLC (not found on this system).".to_string())
    }

    fn play(&mut self) -> Result<(), String> {
        if self.is_paused && !self.player.is_finished() {
            self.player.resume();
            self.is_paused = false;
            self.is_playing = true;
            self.last_tick = Instant::now();
            return Ok(());
        }
        let pos = if self.player.is_finished() {
            0.0
        } else {
            self.cursor_secs
        };
        self.restart_from_source_secs(pos)
    }

    fn pause(&mut self, paused: bool) -> Result<(), String> {
        if paused {
            if self.is_playing {
                self.player.pause();
                self.is_paused = true;
            }
        } else if self.is_paused {
            self.player.resume();
            self.is_paused = false;
            self.last_tick = Instant::now();
        }
        Ok(())
    }

    fn stop(&mut self) {
        self.player.stop();
        self.is_playing = false;
        self.is_paused = false;
        self.cursor_secs = 0.0;
        self.spectrum_cache = [0.0; 16];
    }

    fn seek_secs(&mut self, secs: f64) -> Result<(), String> {
        let dur = self
            .source_buf
            .as_ref()
            .map(|b| b.duration_secs() as f64)
            .unwrap_or(0.0);
        let clamped = secs.clamp(0.0, dur.max(0.0));
        self.cursor_secs = clamped;
        if self.is_playing || self.is_paused {
            let was_paused = self.is_paused;
            self.restart_from_source_secs(clamped)?;
            if was_paused {
                self.pause(true)?;
            }
        }
        Ok(())
    }

    fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.5);
        if self.is_playing {
            let secs = self.state().position_secs;
            let was_paused = self.is_paused;
            if self.restart_from_source_secs(secs).is_ok() && was_paused {
                let _ = self.pause(true);
            }
        }
    }

    fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        if self.is_playing {
            let secs = self.state().position_secs;
            let was_paused = self.is_paused;
            if self.restart_from_source_secs(secs).is_ok() && was_paused {
                let _ = self.pause(true);
            }
        }
    }

    fn set_rate(&mut self, rate: f32) -> Result<(), String> {
        self.rate = rate.clamp(0.25, 3.0);
        if self.is_playing {
            let secs = self.state().position_secs;
            let was_paused = self.is_paused;
            self.restart_from_source_secs(secs)?;
            if was_paused {
                self.pause(true)?;
            }
        }
        Ok(())
    }

    fn state(&mut self) -> PlaybackSnapshot {
        let dur = self
            .source_buf
            .as_ref()
            .map(|b| b.duration_secs() as f64)
            .unwrap_or(0.0);

        let pos = if let Some(buf) = self.active_buf.as_ref() {
            if self.is_playing && !self.player.is_finished() && buf.sample_rate > 0 {
                let active_secs = self.player.position_frame() as f64 / buf.sample_rate as f64;
                let mapped = (active_secs * self.rate as f64).min(dur);
                self.cursor_secs = mapped;
                mapped
            } else {
                self.cursor_secs.min(dur)
            }
        } else {
            self.cursor_secs.min(dur)
        };

        let ended = self.is_playing && self.player.is_finished() && !self.is_paused;
        if ended {
            self.is_playing = false;
            self.cursor_secs = dur;
        }
        self.update_spectrum_snapshot();

        PlaybackSnapshot {
            is_playing: self.is_playing && !self.is_paused,
            is_paused: self.is_paused,
            is_ended: ended,
            position_secs: pos,
            duration_secs: dur,
            meta: self.meta.clone(),
            audio_tracks: vec![TrackInfo {
                id: 1,
                name: "Track 1 (Default)".to_string(),
            }],
            subtitle_tracks: Vec::new(),
            active_audio_track: 1,
            active_subtitle_track: -1,
        }
    }

    fn select_audio_track(&mut self, _track_id: i32) -> Result<(), String> {
        Ok(())
    }

    fn select_subtitle_track(&mut self, _track_id: i32) -> Result<(), String> {
        Err("Subtitles require VideoLAN libVLC".to_string())
    }

    fn add_subtitle_file(&mut self, _path: &Path) -> Result<(), String> {
        Err("Subtitles require VideoLAN libVLC".to_string())
    }

    fn set_aspect_ratio(&mut self, _aspect: AspectRatio) {}

    fn set_eq(&mut self, eq: &EqSettings) {
        self.eq = eq.clone();
        if self.is_playing {
            let secs = self.state().position_secs;
            let was_paused = self.is_paused;
            if self.restart_from_source_secs(secs).is_ok() && was_paused {
                let _ = self.pause(true);
            }
        }
    }

    fn take_video_frame(&mut self) -> Option<VideoFrame> {
        None
    }

    fn spectrum_levels(&self) -> [f32; 16] {
        self.spectrum_cache
    }

    fn shutdown(&mut self) {
        self.stop();
        self.source_buf = None;
        self.active_buf = None;
    }
}
