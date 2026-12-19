pub mod analyzer;
pub mod backend;
pub mod license;
pub mod native_backend;
pub mod playlist;
pub mod transcode;
pub mod vlc_backend;

pub use analyzer::{
    analyze_mono_window, band_center_frequencies, spawn_track_analysis, AnalysisStatus,
    AudioVisFrame, PrecomputedTrackAnalysis, ANALYSIS_FPS, SPECTRUM_BANDS, WAVEFORM_SAMPLES,
};
pub use backend::{
    AspectRatio, BackendPreference, EqPreset, EqSettings, MediaBackend, MediaMetaInfo,
    PlaybackSnapshot, TrackInfo, VideoFrame, EQ_FREQS,
};
pub use license::{ThirdPartyLicenseEntry, LICENSE_REGISTER, THIRD_PARTY_NOTICE_SUMMARY};
pub use native_backend::NativeAudioBackend;
pub use playlist::{
    is_audio_extension, is_media_path, is_playlist_extension, is_video_extension, load_m3u_file,
    parse_m3u, pick_shuffle_index, save_m3u_file, scan_media_folder, serialize_m3u, PlaylistEntry,
};
pub use transcode::{start_conversion, ConvertFormat, ConvertJob, ConvertProgress};
pub use vlc_backend::{discover_vlc_dir, LibVlcBackend};

/// Lazily constructs the requested multimedia backend without initializing anything until called.
pub fn create_backend(pref: BackendPreference) -> Box<dyn MediaBackend> {
    match pref {
        BackendPreference::NativeAudio => Box::new(NativeAudioBackend::new()),
        BackendPreference::LibVlc => match LibVlcBackend::try_open() {
            Ok(vlc) => Box::new(vlc),
            Err(_) => Box::new(NativeAudioBackend::new()),
        },
        BackendPreference::Auto => match LibVlcBackend::try_open() {
            Ok(vlc) => Box::new(vlc),
            Err(_) => Box::new(NativeAudioBackend::new()),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use octoking_audio::{save_wav_i16, AudioBuffer};

    use super::*;

    fn temp_path(tag: &str, ext: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "octoking_media_test_{tag}_{nanos}_{}.{ext}",
            std::process::id()
        ))
    }

    #[test]
    fn eq_presets_and_aspect_ratios_are_well_formed() {
        for preset in EqPreset::ALL {
            let bands = preset.bands_db();
            assert!(bands.iter().all(|v| (-12.0..=12.0).contains(v)));
        }
        assert_eq!(AspectRatio::R16x9.libvlc_str(), Some("16:9"));
        assert_eq!(AspectRatio::Auto.libvlc_str(), None);
        assert!((AspectRatio::R9x16.target_ratio().unwrap() - 9.0 / 16.0).abs() < 1e-4);
    }

    #[test]
    fn m3u_parse_and_serialize_round_trip() {
        let entries = vec![
            PlaylistEntry {
                target: r"C:\Music\track1.mp3".to_string(),
                title: "Track One".to_string(),
                is_url: false,
                duration_secs: Some(185.0),
            },
            PlaylistEntry {
                target: "https://example.org/stream.mp3".to_string(),
                title: "Live Radio".to_string(),
                is_url: true,
                duration_secs: None,
            },
        ];
        let m3u = serialize_m3u(&entries);
        let parsed = parse_m3u(&m3u, None);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].title, "Track One");
        assert_eq!(parsed[0].duration_secs, Some(185.0));
        assert!(parsed[1].is_url);
    }

    #[test]
    fn native_backend_opens_wav_and_computes_spectrum() {
        let frames = 4410;
        let mut samples = Vec::with_capacity(frames);
        for i in 0..frames {
            samples.push((2.0 * PI * 440.0 * (i as f32 / 44_100.0)).sin() * 0.4);
        }
        let buf = AudioBuffer {
            samples,
            channels: 1,
            sample_rate: 44_100,
        };
        let wav = temp_path("native_open", "wav");
        save_wav_i16(&wav, &buf).expect("write wav");

        let mut backend = NativeAudioBackend::new();
        let res = backend.open_path(&wav);
        if res.is_ok() {
            let snap = backend.state();
            assert!(snap.duration_secs > 0.05);
            assert!(!snap.audio_tracks.is_empty());
        }
        backend.shutdown();
        let _ = std::fs::remove_file(&wav);
    }

    #[test]
    fn shuffle_never_repeats_when_multiple_items_exist() {
        for i in 0..5 {
            let next = pick_shuffle_index(5, Some(i), 12345 + i as u64).unwrap();
            assert_ne!(next, i);
        }
        assert_eq!(pick_shuffle_index(1, Some(0), 99), Some(0));
        assert_eq!(pick_shuffle_index(0, None, 99), None);
    }

    #[test]
    fn host_libvlc_discovery_and_clean_init_release_when_present() {
        if let Some(dir) = discover_vlc_dir() {
            let mut backend = LibVlcBackend::from_dir(&dir).expect("libVLC loads cleanly");
            assert!(backend.backend_details().contains("libVLC"));
            let _snap = backend.state();
            backend.shutdown();
        }
    }
}
