/// Interleaved floating-point PCM audio buffer.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioBuffer {
    pub samples: Vec<f32>,
    pub channels: u16,
    pub sample_rate: u32,
}

impl AudioBuffer {
    /// Creates a silent buffer with the given channel count, sample rate, and frame count.
    pub fn new_silent(channels: u16, sample_rate: u32, frame_count: usize) -> Self {
        let ch = channels.max(1);
        let sr = sample_rate.max(1);
        Self {
            samples: vec![0.0; frame_count.saturating_mul(ch as usize)],
            channels: ch,
            sample_rate: sr,
        }
    }

    /// Number of audio frames (samples per channel).
    pub fn frame_count(&self) -> usize {
        if self.channels == 0 {
            return 0;
        }
        self.samples.len() / self.channels as usize
    }

    /// Duration of the buffer in seconds.
    pub fn duration_secs(&self) -> f32 {
        if self.sample_rate == 0 {
            return 0.0;
        }
        self.frame_count() as f32 / self.sample_rate as f32
    }

    /// Peak absolute amplitude across all samples.
    pub fn peak(&self) -> f32 {
        self.samples
            .iter()
            .fold(0.0_f32, |acc, &s| acc.max(s.abs()))
    }

    /// Converts the buffer to mono by averaging channels per frame.
    pub fn to_mono(&self) -> Self {
        if self.channels == 1 {
            return self.clone();
        }
        let frames = self.frame_count();
        if self.channels == 0 || frames == 0 {
            return Self {
                samples: Vec::new(),
                channels: 1,
                sample_rate: self.sample_rate.max(1),
            };
        }
        let ch = self.channels as usize;
        let inv = 1.0 / ch as f32;
        let mut out = Vec::with_capacity(frames);
        for f in 0..frames {
            let base = f * ch;
            let sum: f32 = self.samples[base..base + ch].iter().copied().sum();
            out.push(sum * inv);
        }
        Self {
            samples: out,
            channels: 1,
            sample_rate: self.sample_rate,
        }
    }

    /// Converts the buffer to stereo (duplicating mono or keeping the first two channels).
    pub fn to_stereo(&self) -> Self {
        if self.channels == 2 {
            return self.clone();
        }
        let frames = self.frame_count();
        if self.channels == 0 || frames == 0 {
            return Self {
                samples: Vec::new(),
                channels: 2,
                sample_rate: self.sample_rate.max(1),
            };
        }
        let ch = self.channels as usize;
        let mut out = Vec::with_capacity(frames * 2);
        for f in 0..frames {
            let base = f * ch;
            let l = self.samples[base];
            let r = if ch >= 2 { self.samples[base + 1] } else { l };
            out.push(l);
            out.push(r);
        }
        Self {
            samples: out,
            channels: 2,
            sample_rate: self.sample_rate,
        }
    }

    /// Computes `(min, max)` amplitude pairs across `buckets` evenly spaced time windows.
    pub fn waveform_peaks(&self, buckets: usize) -> Vec<(f32, f32)> {
        if buckets == 0 {
            return Vec::new();
        }
        let frames = self.frame_count();
        if frames == 0 || self.channels == 0 {
            return vec![(0.0, 0.0); buckets];
        }
        let ch = self.channels as usize;
        let mut peaks = Vec::with_capacity(buckets);
        for b in 0..buckets {
            let start_f = (b * frames) / buckets;
            let mut end_f = ((b + 1) * frames) / buckets;
            if end_f <= start_f {
                end_f = (start_f + 1).min(frames);
            }
            let mut min_v = f32::INFINITY;
            let mut max_v = f32::NEG_INFINITY;
            for f in start_f..end_f {
                let base = f * ch;
                for &s in &self.samples[base..base + ch] {
                    if s < min_v {
                        min_v = s;
                    }
                    if s > max_v {
                        max_v = s;
                    }
                }
            }
            if !min_v.is_finite() || !max_v.is_finite() {
                peaks.push((0.0, 0.0));
            } else {
                peaks.push((min_v, max_v));
            }
        }
        peaks
    }

    /// Resamples the buffer to `target_rate` using linear interpolation.
    pub fn resample_to(&self, target_rate: u32) -> Self {
        let target_rate = target_rate.max(1);
        if self.sample_rate == target_rate || self.frame_count() == 0 || self.channels == 0 {
            let mut cloned = self.clone();
            cloned.sample_rate = target_rate;
            return cloned;
        }
        let src_frames = self.frame_count();
        let ch = self.channels as usize;
        let src_rate = self.sample_rate.max(1) as f64;
        let dst_rate = target_rate as f64;
        let out_frames = ((src_frames as f64) * dst_rate / src_rate)
            .round()
            .max(1.0) as usize;

        let mut out = Vec::with_capacity(out_frames * ch);
        let ratio = src_rate / dst_rate;
        for i in 0..out_frames {
            let src_pos = (i as f64) * ratio;
            let idx0 = (src_pos.floor() as usize).min(src_frames - 1);
            let idx1 = (idx0 + 1).min(src_frames - 1);
            let frac = (src_pos - idx0 as f64) as f32;
            let base0 = idx0 * ch;
            let base1 = idx1 * ch;
            for c in 0..ch {
                let s0 = self.samples[base0 + c];
                let s1 = self.samples[base1 + c];
                out.push(s0 + (s1 - s0) * frac);
            }
        }

        Self {
            samples: out,
            channels: self.channels,
            sample_rate: target_rate,
        }
    }
}
