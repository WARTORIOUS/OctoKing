use std::f64::consts::PI;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use octoking_audio::load_audio_file;

pub const SPECTRUM_BANDS: usize = 16;
pub const WAVEFORM_SAMPLES: usize = 64;
pub const ANALYSIS_FPS: u32 = 25;

const MIN_BAND_HZ: f64 = 45.0;
const MAX_BAND_HZ: f64 = 12_000.0;
const MIN_DB: f64 = -60.0;
const MAX_DB: f64 = 0.0;
const MAX_FFT_LEN: usize = 2048;

/// Normalized real-time audio visualization snapshot for spectrum bars, oscilloscope, and band-reactive FX.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioVisFrame {
    pub spectrum: [f32; SPECTRUM_BANDS],
    pub waveform: [f32; WAVEFORM_SAMPLES],
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
}

impl Default for AudioVisFrame {
    fn default() -> Self {
        Self {
            spectrum: [0.0; SPECTRUM_BANDS],
            waveform: [0.0; WAVEFORM_SAMPLES],
            bass: 0.0,
            mid: 0.0,
            treble: 0.0,
        }
    }
}

impl AudioVisFrame {
    /// Linearly interpolates between two visualization frames.
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let inv = 1.0 - t;
        let mut spectrum = [0.0; SPECTRUM_BANDS];
        for (out, (a, b)) in spectrum
            .iter_mut()
            .zip(self.spectrum.iter().zip(other.spectrum.iter()))
        {
            *out = *a * inv + *b * t;
        }
        let mut waveform = [0.0; WAVEFORM_SAMPLES];
        for (out, (a, b)) in waveform
            .iter_mut()
            .zip(self.waveform.iter().zip(other.waveform.iter()))
        {
            *out = *a * inv + *b * t;
        }
        Self {
            spectrum,
            waveform,
            bass: self.bass * inv + other.bass * t,
            mid: self.mid * inv + other.mid * t,
            treble: self.treble * inv + other.treble * t,
        }
    }

    /// Computes `(bass, mid, treble)` normalized averages from spectrum bands `0..4`, `4..10`, `10..16`.
    pub fn energies_from_spectrum(spectrum: &[f32; SPECTRUM_BANDS]) -> (f32, f32, f32) {
        let bass = spectrum[0..4].iter().sum::<f32>() / 4.0;
        let mid = spectrum[4..10].iter().sum::<f32>() / 6.0;
        let treble = spectrum[10..16].iter().sum::<f32>() / 6.0;
        (
            bass.clamp(0.0, 1.0),
            mid.clamp(0.0, 1.0),
            treble.clamp(0.0, 1.0),
        )
    }
}

/// Computes the 16 logarithmically spaced center frequencies from `45 Hz` to `12000 Hz`.
pub fn band_center_frequencies() -> [f64; SPECTRUM_BANDS] {
    let mut freqs = [0.0; SPECTRUM_BANDS];
    let ratio = MAX_BAND_HZ / MIN_BAND_HZ;
    for (i, slot) in freqs.iter_mut().enumerate() {
        *slot = MIN_BAND_HZ * ratio.powf(i as f64 / (SPECTRUM_BANDS - 1) as f64);
    }
    freqs
}

/// Analyzes a mono PCM slice into a 16-band spectrum, 64-sample waveform, and `(bass, mid, treble)` energies.
///
/// Uses a Hann-windowed radix-2 DFT (pure Rust, zero external crates) mapped across 16
/// logarithmically spaced frequency bands (`45 Hz` .. `12000 Hz`) with dB normalization into `0.0..=1.0`.
pub fn analyze_mono_window(samples: &[f32], sample_rate: u32) -> AudioVisFrame {
    if samples.is_empty() || sample_rate == 0 {
        return AudioVisFrame::default();
    }

    let waveform = downsample_waveform(samples);

    // Quick silence gate to guarantee exact zeros on silent frames.
    let peak = samples
        .iter()
        .copied()
        .filter(|s| s.is_finite())
        .fold(0.0_f32, |acc, s| acc.max(s.abs()));
    if peak <= 1e-7 {
        return AudioVisFrame {
            spectrum: [0.0; SPECTRUM_BANDS],
            waveform,
            bass: 0.0,
            mid: 0.0,
            treble: 0.0,
        };
    }

    let fft_src = if samples.len() > MAX_FFT_LEN {
        let start = (samples.len() - MAX_FFT_LEN) / 2;
        &samples[start..start + MAX_FFT_LEN]
    } else {
        samples
    };
    let win_len = fft_src.len();
    let fft_len = win_len.next_power_of_two().clamp(256, MAX_FFT_LEN);

    let mut re = vec![0.0_f64; fft_len];
    let mut im = vec![0.0_f64; fft_len];
    let mut window_sum = 0.0_f64;

    if win_len == 1 {
        re[0] = sanitize_sample(fft_src[0]) as f64;
        window_sum = 1.0;
    } else {
        let denom = (win_len - 1) as f64;
        for (i, &s) in fft_src.iter().enumerate() {
            let w = 0.5 * (1.0 - (2.0 * PI * i as f64 / denom).cos());
            re[i] = sanitize_sample(s) as f64 * w;
            window_sum += w;
        }
    }

    fft_in_place(&mut re, &mut im);

    let half_bins = fft_len / 2;
    let inv_scale = if window_sum > 1e-9 {
        2.0 / window_sum
    } else {
        0.0
    };
    let sr = sample_rate as f64;
    let bin_hz = sr / fft_len as f64;
    let nyquist = sr * 0.5;

    let centers = band_center_frequencies();
    let step_sqrt = (MAX_BAND_HZ / MIN_BAND_HZ).powf(0.5 / (SPECTRUM_BANDS - 1) as f64);

    let mut spectrum = [0.0_f32; SPECTRUM_BANDS];
    for (band, &center) in centers.iter().enumerate() {
        let f_low = (center / step_sqrt).max(20.0);
        let f_high = (center * step_sqrt).min(nyquist * 0.99);
        if f_low >= nyquist || half_bins == 0 {
            continue;
        }

        let mut mag = 0.0_f64;
        let bin_low = ((f_low / bin_hz).floor() as usize).clamp(1, half_bins);
        let bin_high = ((f_high / bin_hz).ceil() as usize).clamp(bin_low, half_bins);

        if bin_high >= bin_low && (f_high / bin_hz) - (f_low / bin_hz) >= 1.0 {
            for k in bin_low..=bin_high {
                let m = (re[k] * re[k] + im[k] * im[k]).sqrt() * inv_scale;
                if m > mag {
                    mag = m;
                }
            }
        } else {
            // Narrow low-frequency band: evaluate Goertzel at center frequency (exact for sub-bin spacing).
            let exact_k = (center / bin_hz).clamp(0.0, half_bins as f64);
            let k0 = exact_k.floor() as usize;
            let k1 = (k0 + 1).min(half_bins);
            let frac = exact_k - k0 as f64;
            let m0 = (re[k0] * re[k0] + im[k0] * im[k0]).sqrt() * inv_scale;
            let m1 = (re[k1] * re[k1] + im[k1] * im[k1]).sqrt() * inv_scale;
            mag = m0 * (1.0 - frac) + m1 * frac;
        }

        if mag > 1e-7 {
            let db = 20.0 * mag.log10();
            spectrum[band] = ((db - MIN_DB) / (MAX_DB - MIN_DB)).clamp(0.0, 1.0) as f32;
        }
    }

    let (bass, mid, treble) = AudioVisFrame::energies_from_spectrum(&spectrum);
    AudioVisFrame {
        spectrum,
        waveform,
        bass,
        mid,
        treble,
    }
}

fn sanitize_sample(s: f32) -> f32 {
    if s.is_finite() {
        s.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// Downsamples a mono PCM slice to 64 signed values in `-1.0..=1.0`, preserving peak amplitude per bucket.
fn downsample_waveform(samples: &[f32]) -> [f32; WAVEFORM_SAMPLES] {
    let mut out = [0.0_f32; WAVEFORM_SAMPLES];
    let len = samples.len();
    if len == 0 {
        return out;
    }
    if len < WAVEFORM_SAMPLES {
        for (i, slot) in out.iter_mut().enumerate() {
            let pos = (i as f32) * (len.saturating_sub(1) as f32) / (WAVEFORM_SAMPLES - 1) as f32;
            let idx0 = pos.floor() as usize;
            let idx1 = (idx0 + 1).min(len - 1);
            let frac = pos - idx0 as f32;
            let s0 = sanitize_sample(samples[idx0]);
            let s1 = sanitize_sample(samples[idx1]);
            *slot = s0 + (s1 - s0) * frac;
        }
        return out;
    }

    for (i, slot) in out.iter_mut().enumerate() {
        let start = (i * len) / WAVEFORM_SAMPLES;
        let end = (((i + 1) * len) / WAVEFORM_SAMPLES).max(start + 1).min(len);
        let mut best = 0.0_f32;
        let mut best_abs = -1.0_f32;
        for &raw in &samples[start..end] {
            let s = sanitize_sample(raw);
            let a = s.abs();
            if a > best_abs {
                best_abs = a;
                best = s;
            }
        }
        *slot = best;
    }
    out
}

/// Iterative in-place radix-2 Cooley-Tukey FFT (`re.len() == im.len()`, power of two).
fn fft_in_place(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    debug_assert_eq!(n, im.len());
    debug_assert!(n.is_power_of_two());

    // Bit-reversal permutation.
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    let mut len = 2usize;
    while len <= n {
        let half = len / 2;
        let angle = -2.0 * PI / len as f64;
        let w_len_re = angle.cos();
        let w_len_im = angle.sin();
        let mut start = 0;
        while start < n {
            let mut w_re = 1.0_f64;
            let mut w_im = 0.0_f64;
            for k in 0..half {
                let even = start + k;
                let odd = even + half;
                let t_re = w_re * re[odd] - w_im * im[odd];
                let t_im = w_re * im[odd] + w_im * re[odd];
                let u_re = re[even];
                let u_im = im[even];
                re[even] = u_re + t_re;
                im[even] = u_im + t_im;
                re[odd] = u_re - t_re;
                im[odd] = u_im - t_im;
                let next_w_re = w_re * w_len_re - w_im * w_len_im;
                let next_w_im = w_re * w_len_im + w_im * w_len_re;
                w_re = next_w_re;
                w_im = next_w_im;
            }
            start += len;
        }
        len <<= 1;
    }
}

/// Lifecycle state of a background track analysis job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalysisStatus {
    Pending,
    Ready,
    Failed,
}

struct AnalysisStore {
    status: AnalysisStatus,
    fps: f64,
    frames: Vec<AudioVisFrame>,
}

/// Handle to an asynchronously precomputed track analysis sampled smoothly by playback timestamp.
pub struct PrecomputedTrackAnalysis {
    cancel: Arc<AtomicBool>,
    store: Arc<Mutex<AnalysisStore>>,
}

impl PrecomputedTrackAnalysis {
    /// Spawns a background worker to decode `path` via `octoking_audio::load_audio_file` and analyze it at ~25 fps.
    pub fn spawn_track_analysis(path: PathBuf) -> Self {
        spawn_track_analysis(path)
    }

    /// Signals the background worker to abort cleanly as soon as possible.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Current status of the background analysis job.
    pub fn status(&self) -> AnalysisStatus {
        self.store
            .lock()
            .map(|g| g.status)
            .unwrap_or(AnalysisStatus::Failed)
    }

    /// Returns `true` when precomputed frames are ready for sampling.
    pub fn is_ready(&self) -> bool {
        self.status() == AnalysisStatus::Ready
    }

    /// Returns `true` if decoding failed or the file format was unsupported.
    pub fn is_failed(&self) -> bool {
        self.status() == AnalysisStatus::Failed
    }

    /// Samples the precomputed analysis at `pos_secs` with smooth linear interpolation between adjacent frames.
    pub fn sample_at(&self, pos_secs: f64) -> Option<AudioVisFrame> {
        let guard = self.store.lock().ok()?;
        if guard.status != AnalysisStatus::Ready || guard.frames.is_empty() {
            return None;
        }
        let max_idx = guard.frames.len() - 1;
        let idx_f = (pos_secs.max(0.0) * guard.fps).min(max_idx as f64);
        let idx0 = (idx_f.floor() as usize).min(max_idx);
        let idx1 = (idx0 + 1).min(max_idx);
        let frac = (idx_f - idx0 as f64).clamp(0.0, 1.0) as f32;
        Some(guard.frames[idx0].lerp(guard.frames[idx1], frac))
    }
}

impl Drop for PrecomputedTrackAnalysis {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Spawns a background worker thread that decodes `path` and computes `AudioVisFrame`s at ~25 fps.
pub fn spawn_track_analysis(path: PathBuf) -> PrecomputedTrackAnalysis {
    let cancel = Arc::new(AtomicBool::new(false));
    let store = Arc::new(Mutex::new(AnalysisStore {
        status: AnalysisStatus::Pending,
        fps: ANALYSIS_FPS as f64,
        frames: Vec::new(),
    }));

    let cancel_bg = Arc::clone(&cancel);
    let store_bg = Arc::clone(&store);

    thread::Builder::new()
        .name("octoking-audio-analyzer".to_string())
        .spawn(move || {
            if cancel_bg.load(Ordering::Relaxed) {
                return;
            }
            let buf = match load_audio_file(&path) {
                Ok(b) => b,
                Err(_) => {
                    if let Ok(mut guard) = store_bg.lock() {
                        guard.status = AnalysisStatus::Failed;
                    }
                    return;
                }
            };
            if cancel_bg.load(Ordering::Relaxed) || buf.samples.is_empty() || buf.sample_rate == 0 {
                if !cancel_bg.load(Ordering::Relaxed) {
                    if let Ok(mut guard) = store_bg.lock() {
                        guard.status = AnalysisStatus::Failed;
                    }
                }
                return;
            }

            let sample_rate = buf.sample_rate;
            let mono_owned;
            let mono: &[f32] = if buf.channels <= 1 {
                &buf.samples
            } else {
                mono_owned = buf.to_mono().samples;
                &mono_owned
            };

            let frame_step = (sample_rate / ANALYSIS_FPS).max(1) as usize;
            let window_len = frame_step.clamp(1024, MAX_FFT_LEN);
            let total_frames = mono.len().div_ceil(frame_step);
            let mut frames = Vec::with_capacity(total_frames);

            for k in 0..total_frames {
                if (k & 31) == 0 && cancel_bg.load(Ordering::Relaxed) {
                    return;
                }
                let center = k * frame_step;
                let start = center.saturating_sub(window_len / 2);
                let end = (start + window_len).min(mono.len());
                if end <= start {
                    frames.push(AudioVisFrame::default());
                } else {
                    frames.push(analyze_mono_window(&mono[start..end], sample_rate));
                }
            }

            if cancel_bg.load(Ordering::Relaxed) {
                return;
            }

            let fps = sample_rate as f64 / frame_step as f64;
            if let Ok(mut guard) = store_bg.lock() {
                guard.fps = fps;
                guard.frames = frames;
                guard.status = AnalysisStatus::Ready;
            }
        })
        .ok();

    PrecomputedTrackAnalysis { cancel, store }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI as PI_F32;

    use super::*;

    fn sine_wave(freq_hz: f32, sample_rate: u32, len: usize, amp: f32) -> Vec<f32> {
        (0..len)
            .map(|i| (2.0 * PI_F32 * freq_hz * i as f32 / sample_rate as f32).sin() * amp)
            .collect()
    }

    #[test]
    fn bass_100hz_sine_peaks_in_bass_band() {
        let samples = sine_wave(100.0, 44_100, 2048, 0.7);
        let frame = analyze_mono_window(&samples, 44_100);
        assert!(
            frame.bass > frame.treble * 2.5,
            "expected bass ({}) > treble ({}) * 2.5",
            frame.bass,
            frame.treble
        );
        assert!(
            frame.bass > 0.25,
            "expected strong bass energy, got {}",
            frame.bass
        );
        assert!(
            frame.treble < 0.05,
            "expected near-zero treble leakage, got {}",
            frame.treble
        );
    }

    #[test]
    fn treble_6000hz_sine_peaks_in_treble_band() {
        let samples = sine_wave(6_000.0, 44_100, 2048, 0.7);
        let frame = analyze_mono_window(&samples, 44_100);
        assert!(
            frame.treble > frame.bass * 2.5,
            "expected treble ({}) > bass ({}) * 2.5",
            frame.treble,
            frame.bass
        );
        assert!(
            frame.treble > 0.15,
            "expected strong treble energy, got {}",
            frame.treble
        );
        assert!(
            frame.bass < 0.05,
            "expected near-zero bass leakage, got {}",
            frame.bass
        );
    }

    #[test]
    fn silence_produces_zeros() {
        let silence = vec![0.0_f32; 2048];
        let frame = analyze_mono_window(&silence, 44_100);
        assert!(frame.spectrum.iter().all(|&v| v.abs() < 1e-6));
        assert!(frame.waveform.iter().all(|&v| v.abs() < 1e-6));
        assert!(frame.bass.abs() < 1e-6);
        assert!(frame.mid.abs() < 1e-6);
        assert!(frame.treble.abs() < 1e-6);
    }

    #[test]
    fn waveform_captures_peak_amplitude() {
        let samples = sine_wave(440.0, 44_100, 2048, 0.82);
        let frame = analyze_mono_window(&samples, 44_100);
        let max_pos = frame.waveform.iter().copied().fold(0.0_f32, f32::max);
        let max_neg = frame.waveform.iter().copied().fold(0.0_f32, f32::min);
        assert!(
            (max_pos - 0.82).abs() < 0.05,
            "expected waveform positive peak near 0.82, got {max_pos}"
        );
        assert!(
            (max_neg + 0.82).abs() < 0.05,
            "expected waveform negative peak near -0.82, got {max_neg}"
        );
    }

    #[test]
    fn precomputed_analysis_interpolates_smoothly_and_cancels() {
        let mut a = AudioVisFrame::default();
        a.spectrum[0] = 0.0;
        a.bass = 0.0;
        let mut b = AudioVisFrame::default();
        b.spectrum[0] = 1.0;
        b.bass = 1.0;
        let mid = a.lerp(b, 0.25);
        assert!((mid.spectrum[0] - 0.25).abs() < 1e-6);
        assert!((mid.bass - 0.25).abs() < 1e-6);

        let handle = PrecomputedTrackAnalysis {
            cancel: Arc::new(AtomicBool::new(false)),
            store: Arc::new(Mutex::new(AnalysisStore {
                status: AnalysisStatus::Ready,
                fps: 25.0,
                frames: vec![a, b],
            })),
        };
        let sampled = handle.sample_at(0.02).expect("ready handle samples");
        assert!((sampled.spectrum[0] - 0.5).abs() < 1e-5);
        handle.cancel();
        assert!(handle.cancel.load(Ordering::Relaxed));
    }
}
