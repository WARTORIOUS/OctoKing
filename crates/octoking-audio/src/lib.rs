pub mod buffer;
pub mod device;
pub mod dsp;
pub mod io;
pub mod mixer;

pub use buffer::AudioBuffer;
pub use device::{
    list_input_devices, list_output_devices, AudioPlayer, AudioRecorder, DeviceInfo,
};
pub use dsp::{
    add_echo, amplify_db, change_speed, delete_range, fade_in, fade_out, normalize, radio_filter,
    reverse, silence_range, trim,
};
pub use io::{load_audio_file, save_wav_f32, save_wav_i16};
pub use mixer::{AudioLayer, AudioProject};

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    fn temp_wav_path(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "octoking_audio_test_{tag}_{nanos}_{}.wav",
            std::process::id()
        ))
    }

    fn sine_buffer(freq_hz: f32, sample_rate: u32, channels: u16, frames: usize) -> AudioBuffer {
        let mut samples = Vec::with_capacity(frames * channels as usize);
        for f in 0..frames {
            let v = (2.0 * PI * freq_hz * (f as f32 / sample_rate as f32)).sin() * 0.5;
            for _ in 0..channels {
                samples.push(v);
            }
        }
        AudioBuffer {
            samples,
            channels,
            sample_rate,
        }
    }

    #[test]
    fn buffer_conversions_peaks_and_resample() {
        let stereo = AudioBuffer {
            samples: vec![0.2, 0.6, -0.4, 0.0, 0.8, 0.4, -0.2, -0.6],
            channels: 2,
            sample_rate: 8000,
        };
        assert_eq!(stereo.frame_count(), 4);
        assert!((stereo.duration_secs() - 4.0 / 8000.0).abs() < 1e-6);

        let mono = stereo.to_mono();
        assert_eq!(mono.channels, 1);
        assert_eq!(mono.frame_count(), 4);
        assert!((mono.samples[0] - 0.4).abs() < 1e-6);
        assert!((mono.samples[1] - (-0.2)).abs() < 1e-6);

        let back_stereo = mono.to_stereo();
        assert_eq!(back_stereo.channels, 2);
        assert_eq!(back_stereo.samples.len(), 8);
        assert!((back_stereo.samples[0] - back_stereo.samples[1]).abs() < 1e-6);

        let peaks = stereo.waveform_peaks(2);
        assert_eq!(peaks.len(), 2);
        assert!((peaks[0].0 - (-0.4)).abs() < 1e-6);
        assert!((peaks[0].1 - 0.6).abs() < 1e-6);
        assert!((peaks[1].0 - (-0.6)).abs() < 1e-6);
        assert!((peaks[1].1 - 0.8).abs() < 1e-6);

        let resampled = stereo.resample_to(16000);
        assert_eq!(resampled.sample_rate, 16000);
        assert_eq!(resampled.frame_count(), 8);
    }

    #[test]
    fn wav_i16_and_f32_round_trip() {
        let buf = sine_buffer(440.0, 44_100, 2, 1024);

        let path_i16 = temp_wav_path("i16");
        save_wav_i16(&path_i16, &buf).expect("save_wav_i16 succeeds");
        let loaded_i16 = load_audio_file(&path_i16).expect("load i16 wav succeeds");
        assert_eq!(loaded_i16.channels, 2);
        assert_eq!(loaded_i16.sample_rate, 44_100);
        assert_eq!(loaded_i16.frame_count(), 1024);
        for (a, b) in buf.samples.iter().zip(loaded_i16.samples.iter()) {
            assert!((a - b).abs() < 1e-3, "i16 quantization mismatch: {a} vs {b}");
        }
        let _ = std::fs::remove_file(&path_i16);

        let path_f32 = temp_wav_path("f32");
        save_wav_f32(&path_f32, &buf).expect("save_wav_f32 succeeds");
        let loaded_f32 = load_audio_file(&path_f32).expect("load f32 wav succeeds");
        assert_eq!(loaded_f32.channels, 2);
        assert_eq!(loaded_f32.sample_rate, 44_100);
        assert_eq!(loaded_f32.frame_count(), 1024);
        for (a, b) in buf.samples.iter().zip(loaded_f32.samples.iter()) {
            assert!((a - b).abs() < 1e-6, "f32 mismatch: {a} vs {b}");
        }
        let _ = std::fs::remove_file(&path_f32);
    }

    #[test]
    fn dsp_change_speed_reverse_echo_normalize_and_edits() {
        let buf = AudioBuffer {
            samples: vec![0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8],
            channels: 1,
            sample_rate: 1000,
        };

        let faster = change_speed(&buf, 2.0);
        assert_eq!(faster.frame_count(), 4);
        let slower = change_speed(&buf, 0.5);
        assert_eq!(slower.frame_count(), 16);

        let rev = reverse(&buf);
        assert_eq!(rev.samples, vec![0.8, 0.7, 0.6, 0.5, 0.4, 0.3, 0.2, 0.1]);

        // Stereo reverse preserves L/R channel order per frame
        let stereo = AudioBuffer {
            samples: vec![1.0, 2.0, 3.0, 4.0],
            channels: 2,
            sample_rate: 1000,
        };
        assert_eq!(reverse(&stereo).samples, vec![3.0, 4.0, 1.0, 2.0]);

        // Echo on impulse
        let mut impulse = AudioBuffer::new_silent(1, 1000, 300);
        impulse.samples[0] = 1.0;
        let echoed = add_echo(&impulse, 100.0, 0.5, 0.5);
        assert!((echoed.samples[0] - 1.0).abs() < 1e-6);
        assert!((echoed.samples[100] - 0.25).abs() < 1e-6);
        assert!((echoed.samples[200] - 0.125).abs() < 1e-6);

        // Normalize
        let quiet = AudioBuffer {
            samples: vec![0.1, -0.25, 0.05],
            channels: 1,
            sample_rate: 1000,
        };
        let norm = normalize(&quiet, 0.8);
        assert!((norm.peak() - 0.8).abs() < 1e-6);

        // Fade, amplify, trim, delete, silence, radio
        let ones = AudioBuffer {
            samples: vec![1.0; 10],
            channels: 1,
            sample_rate: 8000,
        };
        let fi = fade_in(&ones, 0, 5);
        assert!((fi.samples[0] - 0.0).abs() < 1e-6);
        assert!((fi.samples[4] - 1.0).abs() < 1e-6);
        let fo = fade_out(&ones, 5, 10);
        assert!((fo.samples[5] - 1.0).abs() < 1e-6);
        assert!((fo.samples[9] - 0.0).abs() < 1e-6);

        let amp = amplify_db(&ones, 6.0206, 0, 2);
        assert!((amp.samples[0] - 2.0).abs() < 1e-2);
        assert!((amp.samples[2] - 1.0).abs() < 1e-6);

        assert_eq!(trim(&buf, 2, 5).samples, vec![0.3, 0.4, 0.5]);
        assert_eq!(delete_range(&buf, 2, 6).samples, vec![0.1, 0.2, 0.7, 0.8]);
        assert_eq!(
            silence_range(&buf, 2, 4).samples,
            vec![0.1, 0.2, 0.0, 0.0, 0.5, 0.6, 0.7, 0.8]
        );

        let tone = sine_buffer(1000.0, 16_000, 1, 256);
        let radio = radio_filter(&tone);
        assert_eq!(radio.frame_count(), 256);
        assert!(radio.peak() > 0.05);
    }

    #[test]
    fn project_mixdown_respects_mute_solo_pan_and_offset() {
        let mut project = AudioProject::new(100);
        project.layers.push(AudioLayer {
            id: 1,
            name: "Left".to_string(),
            buffer: AudioBuffer {
                samples: vec![0.5, 0.5],
                channels: 1,
                sample_rate: 100,
            },
            offset_secs: 0.0,
            volume: 1.0,
            pan: -1.0, // Left only
            muted: false,
            solo: false,
        });
        project.layers.push(AudioLayer {
            id: 2,
            name: "Offset Right".to_string(),
            buffer: AudioBuffer {
                samples: vec![0.4, 0.4],
                channels: 1,
                sample_rate: 100,
            },
            offset_secs: 0.02, // 2 frames offset at 100 Hz
            volume: 0.5,
            pan: 1.0, // Right only
            muted: false,
            solo: false,
        });
        project.layers.push(AudioLayer {
            id: 3,
            name: "Muted".to_string(),
            buffer: AudioBuffer {
                samples: vec![0.9, 0.9],
                channels: 1,
                sample_rate: 100,
            },
            offset_secs: 0.0,
            volume: 1.0,
            pan: 0.0,
            muted: true,
            solo: false,
        });

        assert!((project.duration_secs() - 0.04).abs() < 1e-5);

        let mixed = project.mixdown();
        assert_eq!(mixed.channels, 2);
        assert_eq!(mixed.sample_rate, 100);
        assert_eq!(mixed.frame_count(), 4);
        // Frame 0: Layer 1 left=0.5, right=0.0
        assert!((mixed.samples[0] - 0.5).abs() < 1e-6);
        assert!((mixed.samples[1] - 0.0).abs() < 1e-6);
        // Frame 2: Layer 2 left=0.0, right=0.4 * 0.5 = 0.2
        assert!((mixed.samples[4] - 0.0).abs() < 1e-6);
        assert!((mixed.samples[5] - 0.2).abs() < 1e-6);

        // Now solo Layer 2
        project.layers[1].solo = true;
        let solo_mix = project.mixdown();
        assert!((solo_mix.samples[0] - 0.0).abs() < 1e-6);
        assert!((solo_mix.samples[1] - 0.0).abs() < 1e-6);
        assert!((solo_mix.samples[4] - 0.0).abs() < 1e-6);
        assert!((solo_mix.samples[5] - 0.2).abs() < 1e-6);
    }

    #[test]
    fn lazy_device_player_and_missing_device_errors_cleanly() {
        let mut player = AudioPlayer::new();
        assert!(player.is_finished());
        assert!(!player.is_paused());
        assert_eq!(player.position_frame(), 0);
        assert_eq!(player.live_peak(), 0.0);

        let tone = sine_buffer(440.0, 44_100, 1, 512);
        let err = player
            .play(tone, Some("__nonexistent_octoking_device__"), 0, false)
            .unwrap_err();
        assert!(err.contains("not found"));

        let rec_err = AudioRecorder::start(Some("__nonexistent_octoking_device__"))
            .err()
            .expect("missing input device should return Err");
        assert!(rec_err.contains("not found"));
    }
}
