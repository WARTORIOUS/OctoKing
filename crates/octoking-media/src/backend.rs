use std::path::Path;

use serde::{Deserialize, Serialize};

pub const EQ_FREQS: [&str; 10] = [
    "60Hz", "170Hz", "310Hz", "600Hz", "1kHz", "3kHz", "6kHz", "12kHz", "14kHz", "16kHz",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BackendPreference {
    #[default]
    Auto,
    LibVlc,
    NativeAudio,
}

impl BackendPreference {
    pub const ALL: &'static [BackendPreference] = &[
        BackendPreference::Auto,
        BackendPreference::LibVlc,
        BackendPreference::NativeAudio,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (libVLC + Fallback)",
            Self::LibVlc => "VideoLAN libVLC",
            Self::NativeAudio => "Built-In Audio Engine",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AspectRatio {
    #[default]
    Auto,
    R16x9,
    R4x3,
    R21x9,
    R1x1,
    R9x16,
}

impl AspectRatio {
    pub const ALL: &'static [AspectRatio] = &[
        AspectRatio::Auto,
        AspectRatio::R16x9,
        AspectRatio::R4x3,
        AspectRatio::R21x9,
        AspectRatio::R1x1,
        AspectRatio::R9x16,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::R16x9 => "16:9",
            Self::R4x3 => "4:3",
            Self::R21x9 => "21:9",
            Self::R1x1 => "1:1",
            Self::R9x16 => "9:16",
        }
    }

    pub fn libvlc_str(self) -> Option<&'static str> {
        match self {
            Self::Auto => None,
            Self::R16x9 => Some("16:9"),
            Self::R4x3 => Some("4:3"),
            Self::R21x9 => Some("21:9"),
            Self::R1x1 => Some("1:1"),
            Self::R9x16 => Some("9:16"),
        }
    }

    pub fn target_ratio(self) -> Option<f32> {
        match self {
            Self::Auto => None,
            Self::R16x9 => Some(16.0 / 9.0),
            Self::R4x3 => Some(4.0 / 3.0),
            Self::R21x9 => Some(21.0 / 9.0),
            Self::R1x1 => Some(1.0),
            Self::R9x16 => Some(9.0 / 16.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EqPreset {
    Flat,
    Rock,
    Pop,
    Classical,
    Jazz,
    BassBoost,
    Vocal,
    Electronic,
    Soft,
}

impl EqPreset {
    pub const ALL: &'static [EqPreset] = &[
        EqPreset::Flat,
        EqPreset::Rock,
        EqPreset::Pop,
        EqPreset::Classical,
        EqPreset::Jazz,
        EqPreset::BassBoost,
        EqPreset::Vocal,
        EqPreset::Electronic,
        EqPreset::Soft,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Flat => "Flat",
            Self::Rock => "Rock",
            Self::Pop => "Pop",
            Self::Classical => "Classical",
            Self::Jazz => "Jazz",
            Self::BassBoost => "Bass Boost",
            Self::Vocal => "Vocal",
            Self::Electronic => "Electronic",
            Self::Soft => "Soft",
        }
    }

    /// 10-band Winamp-style EQ values in dB (`[-12.0, +12.0]`).
    pub fn bands_db(self) -> [f32; 10] {
        match self {
            Self::Flat => [0.0; 10],
            Self::Rock => [4.5, 3.0, -2.0, -3.5, -1.5, 2.0, 4.5, 6.0, 6.0, 6.0],
            Self::Pop => [-1.5, 2.5, 4.0, 4.5, 3.0, -1.0, -1.5, -1.5, -1.0, -1.0],
            Self::Classical => [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -3.5, -3.5, -3.5, -5.0],
            Self::Jazz => [3.5, 2.5, 1.0, 1.5, -1.5, -1.5, 0.0, 1.5, 3.0, 3.5],
            Self::BassBoost => [7.5, 6.0, 4.0, 1.5, 0.0, -1.0, -1.0, -1.0, 0.0, 0.0],
            Self::Vocal => [-2.5, -2.5, -1.5, 2.0, 4.5, 4.5, 3.5, 1.0, 0.0, -1.0],
            Self::Electronic => [4.5, 4.0, 1.0, 0.0, -2.0, 2.0, 1.0, 2.5, 4.5, 5.0],
            Self::Soft => [2.5, 1.0, -1.0, -2.0, -1.0, 2.0, 4.0, 5.0, 5.5, 6.0],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EqSettings {
    pub enabled: bool,
    pub preamp_db: f32,
    pub bands_db: [f32; 10],
}

impl Default for EqSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            preamp_db: 0.0,
            bands_db: [0.0; 10],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackInfo {
    pub id: i32,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaMetaInfo {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub codec_summary: String,
    pub video_dims: Option<(u32, u32)>,
    pub source_label: String,
}

#[derive(Debug, Clone)]
pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct PlaybackSnapshot {
    pub is_playing: bool,
    pub is_paused: bool,
    pub is_ended: bool,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub meta: MediaMetaInfo,
    pub audio_tracks: Vec<TrackInfo>,
    pub subtitle_tracks: Vec<TrackInfo>,
    pub active_audio_track: i32,
    pub active_subtitle_track: i32,
}

/// Engine-agnostic playback backend trait isolating libVLC from OctoKing's core/UI crates.
pub trait MediaBackend: Send {
    fn backend_name(&self) -> &str;
    fn backend_details(&self) -> String;
    fn supports_video(&self) -> bool;

    fn open_path(&mut self, path: &Path) -> Result<(), String>;
    fn open_url(&mut self, url: &str) -> Result<(), String>;

    fn play(&mut self) -> Result<(), String>;
    fn pause(&mut self, paused: bool) -> Result<(), String>;
    fn stop(&mut self);
    fn seek_secs(&mut self, secs: f64) -> Result<(), String>;
    fn set_volume(&mut self, volume: f32);
    fn set_muted(&mut self, muted: bool);
    fn set_rate(&mut self, rate: f32) -> Result<(), String>;

    fn state(&mut self) -> PlaybackSnapshot;

    fn select_audio_track(&mut self, track_id: i32) -> Result<(), String>;
    fn select_subtitle_track(&mut self, track_id: i32) -> Result<(), String>;
    fn add_subtitle_file(&mut self, path: &Path) -> Result<(), String>;
    fn set_aspect_ratio(&mut self, aspect: AspectRatio);
    fn set_eq(&mut self, eq: &EqSettings);

    fn take_video_frame(&mut self) -> Option<VideoFrame>;
    fn spectrum_levels(&self) -> [f32; 16];

    fn waveform_samples(&self) -> [f32; 64] {
        [0.0; 64]
    }

    fn band_energies(&self) -> (f32, f32, f32) {
        let s = self.spectrum_levels();
        let bass = s[0..4].iter().sum::<f32>() / 4.0;
        let mid = s[4..10].iter().sum::<f32>() / 6.0;
        let treble = s[10..16].iter().sum::<f32>() / 6.0;
        (bass.clamp(0.0, 1.0), mid.clamp(0.0, 1.0), treble.clamp(0.0, 1.0))
    }

    fn shutdown(&mut self);
}
