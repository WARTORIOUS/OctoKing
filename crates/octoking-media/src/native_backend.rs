use std::path::Path;
use std::time::Instant;

use octoking_audio::{load_audio_file, AudioBuffer, AudioPlayer};

use crate::analyzer::{analyze_mono_window, AudioVisFrame};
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
    waveform_cache: [f32; 64],
    band_energy_cache: (f32, f32, f32),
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
            waveform_cache: [0.0; 64],
            band_energy_cache: (0.0, 0.0, 0.0),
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

    fn clear_vis_cache(&mut self) {
        self.spectrum_cache = [0.0; 16];
        self.waveform_cache = [0.0; 64];
        self.band_energy_cache = (0.0, 0.0, 0.0);
    }

    fn decay_vis_cache(&mut self) {
        for b in &mut self.spectrum_cache {
            *b *= 0.72;
            if *b < 1e-4 {
                *b = 0.0;
            }
        }
        for w in &mut self.waveform_cache {
            *w *= 0.65;
            if w.abs() < 1e-4 {
                *w = 0.0;
            }
        }
        let (b, m, t) = self.band_energy_cache;
        let snap = |v: f32| if v < 1e-4 { 0.0 } else { v };
        self.band_energy_cache = (snap(b * 0.72), snap(m * 0.72), snap(t * 0.72));
    }

    fn update_spectrum_snapshot(&mut self) {
        if !self.is_playing || self.is_paused {
            self.decay_vis_cache();
            return;
        }
        let Some(buf) = self.active_buf.as_ref() else {
            self.clear_vis_cache();
            return;
        };
        let frame = self.player.position_frame();
        let ch = buf.channels.max(1) as usize;
        let total = buf.frame_count();
        if total == 0 || buf.samples.is_empty() || buf.sample_rate == 0 {
            self.clear_vis_cache();
            return;
        }
        let window_frames = (buf.sample_rate as usize / 25).clamp(256, 2048);
        let start_f = frame
            .saturating_sub(window_frames / 4)
            .min(total.saturating_sub(1));
        let end_f = (start_f + window_frames).min(total);
        let span = end_f.saturating_sub(start_f);
        if span == 0 {
            self.clear_vis_cache();
            return;
        }

        let vis = if ch == 1 {
            analyze_mono_window(&buf.samples[start_f..end_f], buf.sample_rate)
        } else {
            let inv = 1.0 / ch as f32;
            let mut mono = Vec::with_capacity(span);
            for f in start_f..end_f {
                let base = f * ch;
                let end = (base + ch).min(buf.samples.len());
                if end <= base {
                    break;
                }
                let sum: f32 = buf.samples[base..end].iter().copied().sum();
                mono.push(sum * inv);
            }
            analyze_mono_window(&mono, buf.sample_rate)
        };

        for band in 0..16 {
            self.spectrum_cache[band] = self.spectrum_cache[band] * 0.35 + vis.spectrum[band] * 0.65;
        }
        self.waveform_cache = vis.waveform;
        self.band_energy_cache = AudioVisFrame::energies_from_spectrum(&self.spectrum_cache);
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
        self.clear_vis_cache();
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
        let clamped = volume.clamp(0.0, 1.5);
        if (self.volume - clamped).abs() <= f32::EPSILON {
            return;
        }
        self.volume = clamped;
        if self.is_playing {
            let secs = self.state().position_secs;
            let was_paused = self.is_paused;
            if self.restart_from_source_secs(secs).is_ok() && was_paused {
                let _ = self.pause(true);
            }
        }
    }

    fn set_muted(&mut self, muted: bool) {
        if self.muted == muted {
            return;
        }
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
        let clamped = rate.clamp(0.25, 3.0);
        if (self.rate - clamped).abs() <= f32::EPSILON {
            return Ok(());
        }
        self.rate = clamped;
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
        if self.eq == *eq {
            return;
        }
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

    fn waveform_samples(&self) -> [f32; 64] {
        self.waveform_cache
    }

    fn band_energies(&self) -> (f32, f32, f32) {
        self.band_energy_cache
    }

    fn shutdown(&mut self) {
        self.stop();
        self.source_buf = None;
        self.active_buf = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_150_amplifies_buffer_and_persists_across_tracks() {
        let mut backend = NativeAudioBackend::new();
        backend.set_volume(1.5);
        assert!((backend.volume - 1.5).abs() < 1e-6);

        backend.source_buf = Some(AudioBuffer {
            sample_rate: 44_100,
            channels: 1,
            samples: vec![0.4, -0.4, 0.8, -0.8],
        });

        let processed = backend
            .build_processed_buffer()
            .expect("processed buffer");
        assert!((processed.samples[0] - 0.6).abs() < 1e-5);
        assert!((processed.samples[1] + 0.6).abs() < 1e-5);
        assert!((processed.samples[2] - 1.0).abs() < 1e-5);
        assert!((processed.samples[3] + 1.0).abs() < 1e-5);

        // Simulate loading a second track (stop + replace source_buf) and verifying volume survives.
        backend.stop();
        backend.source_buf = Some(AudioBuffer {
            sample_rate: 44_100,
            channels: 1,
            samples: vec![0.2, -0.2],
        });
        assert!((backend.volume - 1.5).abs() < 1e-6);
        let second = backend
            .build_processed_buffer()
            .expect("second processed buffer");
        assert!((second.samples[0] - 0.3).abs() < 1e-5);
        assert!((second.samples[1] + 0.3).abs() < 1e-5);

        // Verify upper clamp remains 1.5 (not 1.0).
        backend.set_volume(2.5);
        assert!((backend.volume - 1.5).abs() < 1e-6);
    }
}
