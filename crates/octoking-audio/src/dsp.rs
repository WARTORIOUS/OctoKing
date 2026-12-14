use std::f32::consts::PI;

use crate::buffer::AudioBuffer;

/// Changes playback speed (and pitch) by `factor` (>1.0 faster/shorter, <1.0 slower/longer).
pub fn change_speed(buf: &AudioBuffer, factor: f32) -> AudioBuffer {
    let frames = buf.frame_count();
    if frames == 0 || buf.channels == 0 || !factor.is_finite() {
        return buf.clone();
    }
    let factor = factor.clamp(0.05, 20.0);
    if (factor - 1.0).abs() < 1e-6 {
        return buf.clone();
    }

    let ch = buf.channels as usize;
    let out_frames = ((frames as f64) / (factor as f64)).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(out_frames * ch);

    for i in 0..out_frames {
        let src_pos = (i as f64) * (factor as f64);
        let idx0 = (src_pos.floor() as usize).min(frames - 1);
        let idx1 = (idx0 + 1).min(frames - 1);
        let frac = (src_pos - idx0 as f64) as f32;
        let base0 = idx0 * ch;
        let base1 = idx1 * ch;
        for c in 0..ch {
            let s0 = buf.samples[base0 + c];
            let s1 = buf.samples[base1 + c];
            out.push(s0 + (s1 - s0) * frac);
        }
    }

    AudioBuffer {
        samples: out,
        channels: buf.channels,
        sample_rate: buf.sample_rate,
    }
}

/// Reverses the audio buffer in time while preserving channel ordering per frame.
pub fn reverse(buf: &AudioBuffer) -> AudioBuffer {
    let frames = buf.frame_count();
    if frames <= 1 || buf.channels == 0 {
        return buf.clone();
    }
    let ch = buf.channels as usize;
    let mut out = Vec::with_capacity(frames * ch);
    for f in (0..frames).rev() {
        let base = f * ch;
        out.extend_from_slice(&buf.samples[base..base + ch]);
    }
    AudioBuffer {
        samples: out,
        channels: buf.channels,
        sample_rate: buf.sample_rate,
    }
}

/// Applies a feedback echo effect with `delay_ms`, `decay` (0..=0.95), and wet `mix` (0..=1).
pub fn add_echo(buf: &AudioBuffer, delay_ms: f32, decay: f32, mix: f32) -> AudioBuffer {
    let frames = buf.frame_count();
    if frames == 0 || buf.channels == 0 || buf.sample_rate == 0 {
        return buf.clone();
    }
    let delay_ms = if delay_ms.is_finite() {
        delay_ms.max(1.0)
    } else {
        250.0
    };
    let delay_frames = ((delay_ms / 1000.0) * buf.sample_rate as f32).round() as usize;
    if delay_frames == 0 {
        return buf.clone();
    }
    let decay = if decay.is_finite() {
        decay.clamp(0.0, 0.95)
    } else {
        0.5
    };
    let mix = if mix.is_finite() {
        mix.clamp(0.0, 1.0)
    } else {
        0.5
    };

    let ch = buf.channels as usize;
    let mut delay_line = vec![0.0_f32; frames * ch];
    let mut out = vec![0.0_f32; frames * ch];

    for f in 0..frames {
        let base = f * ch;
        for c in 0..ch {
            let idx = base + c;
            let dry = buf.samples[idx];
            let delayed = if f >= delay_frames {
                delay_line[(f - delay_frames) * ch + c] * decay
            } else {
                0.0
            };
            delay_line[idx] = dry + delayed;
            out[idx] = dry + delayed * mix;
        }
    }

    AudioBuffer {
        samples: out,
        channels: buf.channels,
        sample_rate: buf.sample_rate,
    }
}

/// Applies a linear fade-in over `[start_frame, end_frame)`.
pub fn fade_in(buf: &AudioBuffer, start_frame: usize, end_frame: usize) -> AudioBuffer {
    let mut out = buf.clone();
    let frames = out.frame_count();
    let start = start_frame.min(frames);
    let end = end_frame.min(frames);
    if start >= end || out.channels == 0 {
        return out;
    }
    let ch = out.channels as usize;
    let span = end - start;
    for f in start..end {
        let gain = if span <= 1 {
            0.0
        } else {
            (f - start) as f32 / (span - 1) as f32
        };
        let base = f * ch;
        for s in &mut out.samples[base..base + ch] {
            *s *= gain;
        }
    }
    out
}

/// Applies a linear fade-out over `[start_frame, end_frame)`.
pub fn fade_out(buf: &AudioBuffer, start_frame: usize, end_frame: usize) -> AudioBuffer {
    let mut out = buf.clone();
    let frames = out.frame_count();
    let start = start_frame.min(frames);
    let end = end_frame.min(frames);
    if start >= end || out.channels == 0 {
        return out;
    }
    let ch = out.channels as usize;
    let span = end - start;
    for f in start..end {
        let gain = if span <= 1 {
            0.0
        } else {
            (end - 1 - f) as f32 / (span - 1) as f32
        };
        let base = f * ch;
        for s in &mut out.samples[base..base + ch] {
            *s *= gain;
        }
    }
    out
}

/// Amplifies `[start_frame, end_frame)` by `db` decibels.
pub fn amplify_db(buf: &AudioBuffer, db: f32, start_frame: usize, end_frame: usize) -> AudioBuffer {
    let mut out = buf.clone();
    if !db.is_finite() || out.channels == 0 {
        return out;
    }
    let frames = out.frame_count();
    let start = start_frame.min(frames);
    let end = end_frame.min(frames);
    if start >= end {
        return out;
    }
    let gain = 10.0_f32.powf(db / 20.0);
    let ch = out.channels as usize;
    for s in &mut out.samples[start * ch..end * ch] {
        *s *= gain;
    }
    out
}

/// Normalizes the buffer so its peak absolute sample equals `target_peak`.
pub fn normalize(buf: &AudioBuffer, target_peak: f32) -> AudioBuffer {
    if !target_peak.is_finite() || target_peak <= 0.0 || buf.samples.is_empty() {
        return buf.clone();
    }
    let peak = buf.peak();
    if peak <= 1e-9 {
        return buf.clone();
    }
    let scale = target_peak / peak;
    AudioBuffer {
        samples: buf.samples.iter().map(|&s| s * scale).collect(),
        channels: buf.channels,
        sample_rate: buf.sample_rate,
    }
}

/// Returns a new buffer containing only `[start_frame, end_frame)`.
pub fn trim(buf: &AudioBuffer, start_frame: usize, end_frame: usize) -> AudioBuffer {
    let frames = buf.frame_count();
    let start = start_frame.min(frames);
    let end = end_frame.min(frames);
    if start >= end || buf.channels == 0 {
        return AudioBuffer {
            samples: Vec::new(),
            channels: buf.channels,
            sample_rate: buf.sample_rate,
        };
    }
    let ch = buf.channels as usize;
    AudioBuffer {
        samples: buf.samples[start * ch..end * ch].to_vec(),
        channels: buf.channels,
        sample_rate: buf.sample_rate,
    }
}

/// Deletes frames in `[start_frame, end_frame)` and concatenates the remaining audio.
pub fn delete_range(buf: &AudioBuffer, start_frame: usize, end_frame: usize) -> AudioBuffer {
    let frames = buf.frame_count();
    let start = start_frame.min(frames);
    let end = end_frame.min(frames);
    if start >= end || buf.channels == 0 {
        return buf.clone();
    }
    let ch = buf.channels as usize;
    let mut out = Vec::with_capacity((frames - (end - start)) * ch);
    out.extend_from_slice(&buf.samples[..start * ch]);
    out.extend_from_slice(&buf.samples[end * ch..]);
    AudioBuffer {
        samples: out,
        channels: buf.channels,
        sample_rate: buf.sample_rate,
    }
}

/// Silences frames in `[start_frame, end_frame)` by zeroing them out.
pub fn silence_range(buf: &AudioBuffer, start_frame: usize, end_frame: usize) -> AudioBuffer {
    let mut out = buf.clone();
    let frames = out.frame_count();
    let start = start_frame.min(frames);
    let end = end_frame.min(frames);
    if start >= end || out.channels == 0 {
        return out;
    }
    let ch = out.channels as usize;
    out.samples[start * ch..end * ch].fill(0.0);
    out
}

/// Applies a band-limited vintage radio / walkie-talkie filter with gentle saturation.
pub fn radio_filter(buf: &AudioBuffer) -> AudioBuffer {
    let frames = buf.frame_count();
    if frames == 0 || buf.channels == 0 || buf.sample_rate == 0 {
        return buf.clone();
    }

    let sr = buf.sample_rate as f32;
    let ch = buf.channels as usize;

    // 1-pole RC high-pass (~350 Hz) + 1-pole RC low-pass (~3000 Hz)
    let dt = 1.0 / sr;
    let rc_hp = 1.0 / (2.0 * PI * 350.0);
    let alpha_hp = rc_hp / (rc_hp + dt);
    let rc_lp = 1.0 / (2.0 * PI * 3000.0);
    let alpha_lp = dt / (rc_lp + dt);

    let mut hp_prev_in = vec![0.0_f32; ch];
    let mut hp_prev_out = vec![0.0_f32; ch];
    let mut lp_prev_out = vec![0.0_f32; ch];
    let mut out = Vec::with_capacity(frames * ch);

    for f in 0..frames {
        let base = f * ch;
        for c in 0..ch {
            let x = buf.samples[base + c];
            let hp = alpha_hp * (hp_prev_out[c] + x - hp_prev_in[c]);
            hp_prev_in[c] = x;
            hp_prev_out[c] = hp;

            let lp = lp_prev_out[c] + alpha_lp * (hp - lp_prev_out[c]);
            lp_prev_out[c] = lp;

            // Subtle warm radio saturation
            let driven = (lp * 1.8).tanh() * 0.85;
            out.push(driven);
        }
    }

    AudioBuffer {
        samples: out,
        channels: buf.channels,
        sample_rate: buf.sample_rate,
    }
}
