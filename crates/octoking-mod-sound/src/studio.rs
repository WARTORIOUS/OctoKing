use std::collections::HashMap;
use std::path::{Path, PathBuf};

use octoking_audio::{
    add_echo, amplify_db, change_speed, delete_range, fade_in, fade_out, load_audio_file,
    normalize, radio_filter, reverse, save_wav_f32, save_wav_i16, silence_range, trim, AudioBuffer,
    AudioLayer, AudioProject,
};

const MAX_UNDO_HISTORY: usize = 40;
const PEAK_CACHE_BUCKETS: usize = 4096;

#[derive(Debug, Clone)]
struct ProjectSnapshot {
    project: AudioProject,
    active_layer_id: Option<u64>,
    selection: Option<(f32, f32)>,
    cursor_secs: f32,
}

#[derive(Debug, Clone)]
struct CachedLayerPeaks {
    revision: u64,
    peaks: Vec<(f32, f32)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SoundEffect {
    ChangeSpeed(f32),
    Reverse,
    Echo { delay_ms: f32, decay: f32, mix: f32 },
    FadeIn,
    FadeOut,
    Normalize(f32),
    AmplifyDb(f32),
    RadioFilter,
    TrimToSelection,
    DeleteSelection,
    Silence,
}

pub struct SoundStudio {
    pub project: AudioProject,
    pub active_layer_id: Option<u64>,
    pub cursor_secs: f32,
    pub selection: Option<(f32, f32)>,
    pub next_layer_id: u64,
    pub recording_counter: usize,
    pub dirty: bool,
    pub current_file: Option<PathBuf>,
    undo_stack: Vec<ProjectSnapshot>,
    redo_stack: Vec<ProjectSnapshot>,
    layer_revisions: HashMap<u64, u64>,
    peak_cache: HashMap<u64, CachedLayerPeaks>,
}

impl Default for SoundStudio {
    fn default() -> Self {
        Self::new()
    }
}

impl SoundStudio {
    pub fn new() -> Self {
        Self {
            project: AudioProject::new(44_100),
            active_layer_id: None,
            cursor_secs: 0.0,
            selection: None,
            next_layer_id: 1,
            recording_counter: 0,
            dirty: false,
            current_file: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            layer_revisions: HashMap::new(),
            peak_cache: HashMap::new(),
        }
    }

    pub fn new_project(&mut self) {
        self.project = AudioProject::new(44_100);
        self.active_layer_id = None;
        self.cursor_secs = 0.0;
        self.selection = None;
        self.next_layer_id = 1;
        self.recording_counter = 0;
        self.dirty = false;
        self.current_file = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.layer_revisions.clear();
        self.peak_cache.clear();
    }

    pub fn alloc_layer_id(&mut self) -> u64 {
        let id = self.next_layer_id.max(1);
        self.next_layer_id = id + 1;
        id
    }

    fn bump_layer_revision(&mut self, layer_id: u64) {
        let rev = self.layer_revisions.entry(layer_id).or_insert(0);
        *rev = rev.saturating_add(1);
        self.peak_cache.remove(&layer_id);
    }

    fn invalidate_all_peaks(&mut self) {
        for layer in &self.project.layers {
            let rev = self.layer_revisions.entry(layer.id).or_insert(0);
            *rev = rev.saturating_add(1);
        }
        self.peak_cache.clear();
    }

    pub fn active_layer_index(&self) -> Option<usize> {
        let id = self.active_layer_id?;
        self.project.layers.iter().position(|l| l.id == id)
    }

    pub fn active_layer(&self) -> Option<&AudioLayer> {
        let idx = self.active_layer_index()?;
        self.project.layers.get(idx)
    }

    pub fn active_layer_mut(&mut self) -> Option<&mut AudioLayer> {
        let idx = self.active_layer_index()?;
        self.project.layers.get_mut(idx)
    }

    pub fn ensure_valid_active_layer(&mut self) {
        if let Some(id) = self.active_layer_id {
            if self.project.layers.iter().any(|l| l.id == id) {
                return;
            }
        }
        self.active_layer_id = self.project.layers.first().map(|l| l.id);
    }

    pub fn push_undo(&mut self) {
        let snap = ProjectSnapshot {
            project: self.project.clone(),
            active_layer_id: self.active_layer_id,
            selection: self.selection,
            cursor_secs: self.cursor_secs,
        };
        self.undo_stack.push(snap);
        if self.undo_stack.len() > MAX_UNDO_HISTORY {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        let current = ProjectSnapshot {
            project: self.project.clone(),
            active_layer_id: self.active_layer_id,
            selection: self.selection,
            cursor_secs: self.cursor_secs,
        };
        self.redo_stack.push(current);
        self.project = prev.project;
        self.active_layer_id = prev.active_layer_id;
        self.selection = prev.selection;
        self.cursor_secs = prev.cursor_secs;
        self.ensure_valid_active_layer();
        self.invalidate_all_peaks();
        self.dirty = true;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        let current = ProjectSnapshot {
            project: self.project.clone(),
            active_layer_id: self.active_layer_id,
            selection: self.selection,
            cursor_secs: self.cursor_secs,
        };
        self.undo_stack.push(current);
        self.project = next.project;
        self.active_layer_id = next.active_layer_id;
        self.selection = next.selection;
        self.cursor_secs = next.cursor_secs;
        self.ensure_valid_active_layer();
        self.invalidate_all_peaks();
        self.dirty = true;
        true
    }

    pub fn set_selection(&mut self, a: f32, b: f32) {
        let max_dur = self.project.duration_secs().max(0.0);
        let start = a.min(b).clamp(0.0, max_dur);
        let end = a.max(b).clamp(0.0, max_dur);
        if (end - start) > 1e-4 {
            self.selection = Some((start, end));
        } else {
            self.selection = None;
        }
    }

    pub fn clear_selection(&mut self) {
        self.selection = None;
    }

    pub fn add_empty_layer(&mut self) -> u64 {
        self.push_undo();
        let id = self.alloc_layer_id();
        let name = format!("Layer {}", self.project.layers.len() + 1);
        self.project.layers.push(AudioLayer {
            id,
            name,
            buffer: AudioBuffer::new_silent(1, self.project.sample_rate, 0),
            offset_secs: 0.0,
            volume: 1.0,
            pan: 0.0,
            muted: false,
            solo: false,
        });
        self.active_layer_id = Some(id);
        self.bump_layer_revision(id);
        self.dirty = true;
        id
    }

    /// Inserts recorded audio into the active layer if it is empty, or creates a new `"Recording N"` layer.
    pub fn add_recorded_buffer(&mut self, buf: AudioBuffer) -> Result<u64, String> {
        if buf.frame_count() == 0 {
            return Err("No audio frames were captured".to_string());
        }
        self.push_undo();
        self.recording_counter += 1;
        let rec_name = format!("Recording {}", self.recording_counter);

        if self.project.layers.is_empty() {
            self.project.sample_rate = buf.sample_rate.max(1);
        }

        if let Some(idx) = self.active_layer_index() {
            if self.project.layers[idx].buffer.frame_count() == 0 {
                let id = self.project.layers[idx].id;
                if self.project.layers[idx].name.starts_with("Layer ") {
                    self.project.layers[idx].name = rec_name;
                }
                self.project.layers[idx].buffer = buf;
                self.bump_layer_revision(id);
                self.dirty = true;
                return Ok(id);
            }
        }

        let id = self.alloc_layer_id();
        self.project.layers.push(AudioLayer {
            id,
            name: rec_name,
            buffer: buf,
            offset_secs: 0.0,
            volume: 1.0,
            pan: 0.0,
            muted: false,
            solo: false,
        });
        self.active_layer_id = Some(id);
        self.bump_layer_revision(id);
        self.dirty = true;
        Ok(id)
    }

    pub fn duplicate_active_layer(&mut self) -> Result<u64, String> {
        let idx = self
            .active_layer_index()
            .ok_or_else(|| "No active layer to duplicate".to_string())?;
        self.push_undo();
        let id = self.alloc_layer_id();
        let mut cloned = self.project.layers[idx].clone();
        cloned.id = id;
        cloned.name = format!("{} (Copy)", cloned.name);
        self.project.layers.insert(idx + 1, cloned);
        self.active_layer_id = Some(id);
        self.bump_layer_revision(id);
        self.dirty = true;
        Ok(id)
    }

    pub fn delete_layer(&mut self, layer_id: u64) -> bool {
        let Some(pos) = self.project.layers.iter().position(|l| l.id == layer_id) else {
            return false;
        };
        self.push_undo();
        self.project.layers.remove(pos);
        self.peak_cache.remove(&layer_id);
        self.layer_revisions.remove(&layer_id);
        if self.active_layer_id == Some(layer_id) {
            let next_idx = pos.min(self.project.layers.len().saturating_sub(1));
            self.active_layer_id = self.project.layers.get(next_idx).map(|l| l.id);
        }
        self.clamp_cursor_and_selection();
        self.dirty = true;
        true
    }

    pub fn move_layer_up(&mut self, layer_id: u64) -> bool {
        let Some(pos) = self.project.layers.iter().position(|l| l.id == layer_id) else {
            return false;
        };
        if pos == 0 {
            return false;
        }
        self.push_undo();
        self.project.layers.swap(pos - 1, pos);
        self.dirty = true;
        true
    }

    pub fn move_layer_down(&mut self, layer_id: u64) -> bool {
        let Some(pos) = self.project.layers.iter().position(|l| l.id == layer_id) else {
            return false;
        };
        if pos + 1 >= self.project.layers.len() {
            return false;
        }
        self.push_undo();
        self.project.layers.swap(pos, pos + 1);
        self.dirty = true;
        true
    }

    pub fn mixdown_layers(&mut self) -> Result<u64, String> {
        if self.project.layers.is_empty() {
            return Err("No layers to mix down".to_string());
        }
        let mixed = self.project.mixdown();
        if mixed.frame_count() == 0 {
            return Err("Audible mixdown is empty".to_string());
        }
        self.push_undo();
        let id = self.alloc_layer_id();
        self.project.layers = vec![AudioLayer {
            id,
            name: "Mixdown".to_string(),
            buffer: mixed,
            offset_secs: 0.0,
            volume: 1.0,
            pan: 0.0,
            muted: false,
            solo: false,
        }];
        self.active_layer_id = Some(id);
        self.invalidate_all_peaks();
        self.clamp_cursor_and_selection();
        self.dirty = true;
        Ok(id)
    }

    pub fn open_audio_file(&mut self, path: &Path) -> Result<String, String> {
        let buf = load_audio_file(path)?;
        let name = layer_name_from_path(path);
        self.project = AudioProject::new(buf.sample_rate.max(1));
        self.next_layer_id = 1;
        self.recording_counter = 0;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.layer_revisions.clear();
        self.peak_cache.clear();

        let id = self.alloc_layer_id();
        self.project.layers.push(AudioLayer {
            id,
            name: name.clone(),
            buffer: buf,
            offset_secs: 0.0,
            volume: 1.0,
            pan: 0.0,
            muted: false,
            solo: false,
        });
        self.active_layer_id = Some(id);
        self.bump_layer_revision(id);
        self.cursor_secs = 0.0;
        self.selection = None;
        self.dirty = false;
        self.current_file = Some(path.to_path_buf());
        Ok(name)
    }

    pub fn import_layer_file(&mut self, path: &Path) -> Result<u64, String> {
        let buf = load_audio_file(path)?;
        let name = layer_name_from_path(path);
        self.push_undo();
        if self.project.layers.is_empty() {
            self.project.sample_rate = buf.sample_rate.max(1);
        }
        let id = self.alloc_layer_id();
        self.project.layers.push(AudioLayer {
            id,
            name,
            buffer: buf,
            offset_secs: 0.0,
            volume: 1.0,
            pan: 0.0,
            muted: false,
            solo: false,
        });
        self.active_layer_id = Some(id);
        self.bump_layer_revision(id);
        self.dirty = true;
        Ok(id)
    }

    pub fn export_wav_i16(&mut self, path: &Path) -> Result<(), String> {
        let mixed = self.project.mixdown();
        if mixed.frame_count() == 0 {
            return Err("Nothing to export (project is empty or muted)".to_string());
        }
        save_wav_i16(path, &mixed)?;
        self.dirty = false;
        self.current_file = Some(path.to_path_buf());
        Ok(())
    }

    pub fn export_wav_f32(&mut self, path: &Path) -> Result<(), String> {
        let mixed = self.project.mixdown();
        if mixed.frame_count() == 0 {
            return Err("Nothing to export (project is empty or muted)".to_string());
        }
        save_wav_f32(path, &mixed)?;
        self.dirty = false;
        self.current_file = Some(path.to_path_buf());
        Ok(())
    }

    pub fn layer_selection_frames(&self, layer: &AudioLayer) -> Option<(usize, usize)> {
        let (sel_start, sel_end) = self.selection?;
        if sel_end <= sel_start || layer.buffer.sample_rate == 0 {
            return None;
        }
        let total_frames = layer.buffer.frame_count();
        if total_frames == 0 {
            return None;
        }
        let offset = if layer.offset_secs.is_finite() {
            layer.offset_secs.max(0.0)
        } else {
            0.0
        };
        let local_start = (sel_start - offset).max(0.0);
        let local_end = (sel_end - offset).max(0.0);
        let sr = layer.buffer.sample_rate as f32;
        let start_frame = ((local_start * sr).round() as usize).min(total_frames);
        let end_frame = ((local_end * sr).round() as usize).min(total_frames);
        if end_frame > start_frame {
            Some((start_frame, end_frame))
        } else {
            None
        }
    }

    pub fn apply_effect(&mut self, effect: SoundEffect) -> Result<String, String> {
        let idx = self
            .active_layer_index()
            .ok_or_else(|| "Select a layer first".to_string())?;
        let layer = &self.project.layers[idx];
        if layer.buffer.frame_count() == 0 {
            return Err("Active layer has no audio samples".to_string());
        }

        let sel_frames = self.layer_selection_frames(layer);
        let total_frames = layer.buffer.frame_count();
        let layer_id = layer.id;
        let layer_offset = layer.offset_secs.max(0.0);
        let sr = layer.buffer.sample_rate.max(1) as f32;

        // Validate selection-only edits before pushing undo.
        if matches!(
            effect,
            SoundEffect::TrimToSelection | SoundEffect::DeleteSelection
        ) && sel_frames.is_none()
        {
            return Err("Select a waveform range on the active layer first".to_string());
        }

        self.push_undo();
        let buf = &self.project.layers[idx].buffer;

        let (new_buf, updated_selection, label) = match effect {
            SoundEffect::ChangeSpeed(factor) => {
                let (out, next_sel) = apply_slice_transform(
                    buf,
                    sel_frames,
                    layer_offset,
                    sr,
                    |slice| change_speed(slice, factor),
                );
                (out, next_sel, format!("Speed {factor:.2}x"))
            }
            SoundEffect::Reverse => {
                let (out, next_sel) =
                    apply_slice_transform(buf, sel_frames, layer_offset, sr, reverse);
                (out, next_sel, "Reverse".to_string())
            }
            SoundEffect::Echo {
                delay_ms,
                decay,
                mix,
            } => {
                let (out, next_sel) =
                    apply_slice_transform(buf, sel_frames, layer_offset, sr, |slice| {
                        add_echo(slice, delay_ms, decay, mix)
                    });
                (out, next_sel, "Echo".to_string())
            }
            SoundEffect::FadeIn => {
                let (s, e) = sel_frames.unwrap_or((0, total_frames));
                (fade_in(buf, s, e), self.selection, "Fade In".to_string())
            }
            SoundEffect::FadeOut => {
                let (s, e) = sel_frames.unwrap_or((0, total_frames));
                (fade_out(buf, s, e), self.selection, "Fade Out".to_string())
            }
            SoundEffect::Normalize(target_peak) => {
                let (out, next_sel) =
                    apply_slice_transform(buf, sel_frames, layer_offset, sr, |slice| {
                        normalize(slice, target_peak)
                    });
                (out, next_sel, "Normalize".to_string())
            }
            SoundEffect::AmplifyDb(db) => {
                let (s, e) = sel_frames.unwrap_or((0, total_frames));
                (
                    amplify_db(buf, db, s, e),
                    self.selection,
                    format!("Amplify {db:+.1} dB"),
                )
            }
            SoundEffect::RadioFilter => {
                let (out, next_sel) =
                    apply_slice_transform(buf, sel_frames, layer_offset, sr, radio_filter);
                (out, next_sel, "Warm Radio Filter".to_string())
            }
            SoundEffect::TrimToSelection => {
                let (s, e) = sel_frames.expect("validated above");
                (trim(buf, s, e), None, "Trim to Selection".to_string())
            }
            SoundEffect::DeleteSelection => {
                let (s, e) = sel_frames.expect("validated above");
                (delete_range(buf, s, e), None, "Delete Selection".to_string())
            }
            SoundEffect::Silence => {
                let (s, e) = sel_frames.unwrap_or((0, total_frames));
                (
                    silence_range(buf, s, e),
                    self.selection,
                    "Silence".to_string(),
                )
            }
        };

        self.project.layers[idx].buffer = new_buf;
        if let Some(new_sel) = updated_selection {
            self.selection = Some(new_sel);
        } else if matches!(
            effect,
            SoundEffect::TrimToSelection | SoundEffect::DeleteSelection
        ) {
            self.selection = None;
        }
        self.bump_layer_revision(layer_id);
        self.clamp_cursor_and_selection();
        self.dirty = true;
        Ok(label)
    }

    pub fn clamp_cursor_and_selection(&mut self) {
        let dur = self.project.duration_secs().max(0.0);
        self.cursor_secs = self.cursor_secs.clamp(0.0, dur);
        if let Some((s, e)) = self.selection {
            let ns = s.clamp(0.0, dur);
            let ne = e.clamp(0.0, dur);
            if ne - ns > 1e-4 {
                self.selection = Some((ns, ne));
            } else {
                self.selection = None;
            }
        }
    }

    /// Returns cached `(min, max)` amplitude buckets for `layer_id` (computed lazily on buffer edits).
    pub fn layer_peaks(&mut self, layer_id: u64) -> &[(f32, f32)] {
        let rev = *self.layer_revisions.get(&layer_id).unwrap_or(&0);
        let needs_rebuild = match self.peak_cache.get(&layer_id) {
            Some(entry) => entry.revision != rev,
            None => true,
        };
        if needs_rebuild {
            let peaks = if let Some(layer) = self.project.layers.iter().find(|l| l.id == layer_id)
            {
                let frames = layer.buffer.frame_count();
                if frames == 0 {
                    Vec::new()
                } else {
                    let buckets = frames.min(PEAK_CACHE_BUCKETS);
                    layer.buffer.waveform_peaks(buckets)
                }
            } else {
                Vec::new()
            };
            self.peak_cache.insert(
                layer_id,
                CachedLayerPeaks {
                    revision: rev,
                    peaks,
                },
            );
        }
        self.peak_cache
            .get(&layer_id)
            .map(|e| e.peaks.as_slice())
            .unwrap_or(&[])
    }
}

fn apply_slice_transform<F>(
    buf: &AudioBuffer,
    sel_frames: Option<(usize, usize)>,
    layer_offset: f32,
    sr: f32,
    transform: F,
) -> (AudioBuffer, Option<(f32, f32)>)
where
    F: FnOnce(&AudioBuffer) -> AudioBuffer,
{
    let Some((start, end)) = sel_frames else {
        return (transform(buf), None);
    };
    let total_frames = buf.frame_count();
    if start == 0 && end >= total_frames {
        let out = transform(buf);
        let new_end = layer_offset + out.frame_count() as f32 / sr;
        return (out, Some((layer_offset, new_end)));
    }
    let ch = buf.channels.max(1) as usize;
    let slice = trim(buf, start, end);
    let transformed = transform(&slice);
    let new_slice_frames = transformed.frame_count();

    let mut out_samples = Vec::with_capacity(
        (start + new_slice_frames + total_frames.saturating_sub(end)) * ch,
    );
    out_samples.extend_from_slice(&buf.samples[..start * ch]);
    out_samples.extend_from_slice(&transformed.samples);
    out_samples.extend_from_slice(&buf.samples[end * ch..]);

    let out = AudioBuffer {
        samples: out_samples,
        channels: buf.channels,
        sample_rate: buf.sample_rate,
    };
    let new_sel_start = layer_offset + start as f32 / sr;
    let new_sel_end = layer_offset + (start + new_slice_frames) as f32 / sr;
    (out, Some((new_sel_start, new_sel_end)))
}

fn layer_name_from_path(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Audio Layer")
        .to_string()
}
