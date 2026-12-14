use crate::buffer::AudioBuffer;

/// A single track/layer in a multi-track audio project.
#[derive(Debug, Clone)]
pub struct AudioLayer {
    pub id: u64,
    pub name: String,
    pub buffer: AudioBuffer,
    pub offset_secs: f32,
    pub volume: f32,
    pub pan: f32,
    pub muted: bool,
    pub solo: bool,
}

/// Multi-layer audio timeline that mixes layers down to stereo.
#[derive(Debug, Clone)]
pub struct AudioProject {
    pub sample_rate: u32,
    pub layers: Vec<AudioLayer>,
}

impl Default for AudioProject {
    fn default() -> Self {
        Self::new(44_100)
    }
}

impl AudioProject {
    /// Creates an empty project at the given target sample rate.
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(1),
            layers: Vec::new(),
        }
    }

    /// Total timeline duration across all layers in seconds.
    pub fn duration_secs(&self) -> f32 {
        self.layers
            .iter()
            .map(|layer| {
                let offset = if layer.offset_secs.is_finite() {
                    layer.offset_secs.max(0.0)
                } else {
                    0.0
                };
                offset + layer.buffer.duration_secs()
            })
            .fold(0.0_f32, f32::max)
    }

    /// Mixes all audible layers down into a stereo `AudioBuffer` at `self.sample_rate`.
    pub fn mixdown(&self) -> AudioBuffer {
        let sr = self.sample_rate.max(1);
        let any_solo = self.layers.iter().any(|l| l.solo);

        let mut prepared: Vec<(usize, AudioBuffer, f32, f32)> = Vec::new();
        let mut total_frames = 0_usize;

        for layer in &self.layers {
            let offset = if layer.offset_secs.is_finite() {
                layer.offset_secs.max(0.0)
            } else {
                0.0
            };
            let start_frame = (offset * sr as f32).round() as usize;
            let resampled = if layer.buffer.sample_rate == sr {
                layer.buffer.clone()
            } else {
                layer.buffer.resample_to(sr)
            };
            let end_frame = start_frame.saturating_add(resampled.frame_count());
            if end_frame > total_frames {
                total_frames = end_frame;
            }

            let audible = !layer.muted && (!any_solo || layer.solo);
            if !audible || resampled.frame_count() == 0 || resampled.channels == 0 {
                continue;
            }

            let vol = if layer.volume.is_finite() {
                layer.volume.max(0.0)
            } else {
                1.0
            };
            let pan = if layer.pan.is_finite() {
                layer.pan.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            let left_gain = vol * (1.0 - pan.max(0.0));
            let right_gain = vol * (1.0 + pan.min(0.0));
            prepared.push((start_frame, resampled, left_gain, right_gain));
        }

        let mut out = AudioBuffer::new_silent(2, sr, total_frames);
        for (start_frame, buf, left_gain, right_gain) in prepared {
            let frames = buf.frame_count();
            let ch = buf.channels as usize;
            for f in 0..frames {
                let src_base = f * ch;
                let l = buf.samples[src_base];
                let r = if ch >= 2 { buf.samples[src_base + 1] } else { l };
                let dst_base = (start_frame + f) * 2;
                out.samples[dst_base] += l * left_gain;
                out.samples[dst_base + 1] += r * right_gain;
            }
        }

        out
    }
}
