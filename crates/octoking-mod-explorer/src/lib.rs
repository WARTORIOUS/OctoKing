pub mod fs_worker;
pub mod ops;
pub mod preview;

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::TryRecvError;

use egui::{Color32, CornerRadius, Rect, RichText, Sense, Stroke, Ui};
use octoking_core::{
    IconId, ModuleCategory, ModuleCommand, ModuleMeta, OctoModule, ServiceContext,
};
use octoking_mod_search::filter::{is_notepad_editable, is_paint_editable, FileKind};
use octoking_mod_search::media_probe;
use octoking_ui::{
    active_palette, bevel_frame_sunken, classic_button, classic_menu_bar, classic_status_bar,
    classic_status_pane, classic_toggle_button, classic_toolbar_strip, classic_vertical_separator,
    RetroPalette,
};
use serde::{Deserialize, Serialize};

use crate::fs_worker::{
    default_start_dir, detect_drives, detect_quick_access, format_breadcrumbs, start_folder_load,
    DriveRoot, ExplorerEntry, FolderLoadHandle, FolderLoadMessage, QuickAccessItem,
};
use crate::ops::{
    can_drop_into, compute_auto_fit_width, create_new_folder, delete_entry, format_media_cell,
    format_size, format_timestamp, format_type_cell, is_archive_supported,
    is_image_viewer_supported, is_sound_studio_supported, matches_live_filter,
    normalize_col_widths, paste_entries, rename_entry, resize_col_width, sort_entries,
    ClipboardOp, FileClipboard, SortColumn, AUTO_FIT_CAP, DEFAULT_COL_WIDTHS,
};
use crate::preview::{render_preview_details, PreviewState};

const DEFAULT_SIDEBAR_WIDTH: f32 = 200.0;
const SIDEBAR_MIN_WIDTH: f32 = 120.0;
const SIDEBAR_MAX_WIDTH: f32 = 460.0;
const DEFAULT_PREVIEW_HEIGHT: f32 = 172.0;
const PREVIEW_MIN_HEIGHT: f32 = 88.0;
const MAX_MEDIA_PROBES_PER_FRAME: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ViewMode {
    #[default]
    Details,
    Icons,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct ExplorerPrefs {
    last_dir: Option<String>,
    view_mode: Option<ViewMode>,
    show_hidden: Option<bool>,
    folders_first: Option<bool>,
    preview_open: Option<bool>,
    sidebar_width: Option<f32>,
    preview_height: Option<f32>,
    col_widths: Option<Vec<f32>>,
}

struct PendingDragMove {
    start_pos: egui::Pos2,
    anchor_vis_pos: usize,
    anchor_path: PathBuf,
}

struct ActiveDragMove {
    sources: Vec<PathBuf>,
    is_copy: bool,
}

struct MarqueeState {
    start_pos: egui::Pos2,
    current_pos: egui::Pos2,
    was_dragged: bool,
    additive: bool,
    initial_selection: HashSet<PathBuf>,
}

enum ActiveModal {
    NewFolder {
        name: String,
        error: Option<String>,
        focus_pending: bool,
    },
    Rename {
        target: PathBuf,
        new_name: String,
        error: Option<String>,
        focus_pending: bool,
    },
    DeleteConfirm {
        targets: Vec<PathBuf>,
    },
}

enum ContextAction {
    Open(PathBuf, bool),
    OpenModule { module_id: &'static str, path: PathBuf },
    Reveal(PathBuf),
    DeepSearch(PathBuf),
    Cut(Vec<PathBuf>),
    Copy(Vec<PathBuf>),
    Paste,
    NewFolder,
    Rename(PathBuf),
    Delete(Vec<PathBuf>),
    CopyText(String, &'static str),
    Refresh,
    ToggleHidden,
}

pub struct ExplorerModule {
    initialized: bool,

    // Navigation & directory data
    current_dir: PathBuf,
    address_input: String,
    back_stack: Vec<PathBuf>,
    forward_stack: Vec<PathBuf>,
    quick_access: Vec<QuickAccessItem>,
    drives: Vec<DriveRoot>,

    // Directory entries & filtering/sorting
    all_entries: Vec<ExplorerEntry>,
    visible_indices: Vec<usize>,
    subfolder_indices: Vec<usize>,
    filter_text: String,
    show_hidden: bool,
    folders_first: bool,
    sort_col: SortColumn,
    sort_asc: bool,

    // Async loader
    load_handle: Option<FolderLoadHandle>,
    load_elapsed_ms: u64,
    status_note: String,
    pending_select_path: Option<PathBuf>,

    // Selection
    selected_paths: HashSet<PathBuf>,
    primary_selected: Option<PathBuf>,
    selection_anchor: Option<usize>,

    // View & layout state
    view_mode: ViewMode,
    sidebar_width: f32,
    preview_open: bool,
    preview_height: f32,
    col_widths: [f32; 6],
    table_scroll_x: f32,

    // Drag-and-drop & marquee selection
    pending_drag_move: Option<PendingDragMove>,
    drag_move: Option<ActiveDragMove>,
    hovered_drop_target: Option<PathBuf>,
    marquee: Option<MarqueeState>,

    // Preview & operations
    preview: PreviewState,
    clipboard: Option<FileClipboard>,
    active_modal: Option<ActiveModal>,
}

impl Default for ExplorerModule {
    fn default() -> Self {
        Self::new()
    }
}

impl ExplorerModule {
    pub fn new() -> Self {
        let start = default_start_dir();
        Self {
            initialized: false,
            address_input: start.to_string_lossy().into_owned(),
            current_dir: start,
            back_stack: Vec::new(),
            forward_stack: Vec::new(),
            quick_access: Vec::new(),
            drives: Vec::new(),
            all_entries: Vec::new(),
            visible_indices: Vec::new(),
            subfolder_indices: Vec::new(),
            filter_text: String::new(),
            show_hidden: false,
            folders_first: true,
            sort_col: SortColumn::Name,
            sort_asc: true,
            load_handle: None,
            load_elapsed_ms: 0,
            status_note: "Ready".to_string(),
            pending_select_path: None,
            selected_paths: HashSet::new(),
            primary_selected: None,
            selection_anchor: None,
            view_mode: ViewMode::Details,
            sidebar_width: DEFAULT_SIDEBAR_WIDTH,
            preview_open: true,
            preview_height: DEFAULT_PREVIEW_HEIGHT,
            col_widths: DEFAULT_COL_WIDTHS,
            table_scroll_x: 0.0,
            pending_drag_move: None,
            drag_move: None,
            hovered_drop_target: None,
            marquee: None,
            preview: PreviewState::default(),
            clipboard: None,
            active_modal: None,
        }
    }

    fn ensure_initialized(&mut self, ctx: &mut ServiceContext) {
        if self.initialized {
            return;
        }
        self.initialized = true;
        self.quick_access = detect_quick_access();
        self.drives = detect_drives();

        if let Some(prefs) = ctx.settings.get_module_pref::<ExplorerPrefs>("explorer") {
            if let Some(mode) = prefs.view_mode {
                self.view_mode = mode;
            }
            if let Some(hidden) = prefs.show_hidden {
                self.show_hidden = hidden;
            }
            if let Some(ff) = prefs.folders_first {
                self.folders_first = ff;
            }
            if let Some(preview_open) = prefs.preview_open {
                self.preview_open = preview_open;
            }
            if let Some(sw) = prefs.sidebar_width {
                self.sidebar_width = sw.clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH);
            }
            if let Some(ph) = prefs.preview_height {
                if ph.is_finite() {
                    self.preview_height = ph.max(PREVIEW_MIN_HEIGHT);
                }
            }
            if let Some(widths) = prefs.col_widths {
                self.col_widths = normalize_col_widths(&widths);
            }
            if let Some(dir_str) = prefs.last_dir {
                let saved = PathBuf::from(dir_str);
                if saved.is_dir() {
                    self.current_dir = saved;
                    self.address_input = self.current_dir.to_string_lossy().into_owned();
                }
            }
        }

        let target = self.current_dir.clone();
        self.begin_load_dir(target, Some(&ctx.egui_ctx));
    }

    fn save_prefs(&self, ctx: &mut ServiceContext) {
        let prefs = ExplorerPrefs {
            last_dir: Some(self.current_dir.to_string_lossy().into_owned()),
            view_mode: Some(self.view_mode),
            show_hidden: Some(self.show_hidden),
            folders_first: Some(self.folders_first),
            preview_open: Some(self.preview_open),
            sidebar_width: Some(self.sidebar_width),
            preview_height: Some(self.preview_height),
            col_widths: Some(self.col_widths.to_vec()),
        };
        if ctx.settings.set_module_pref("explorer", &prefs).is_ok() {
            let _ = ctx.settings.save();
        }
    }

    fn stop_loader(&mut self) {
        if let Some(mut handle) = self.load_handle.take() {
            handle.join();
        }
    }

    fn begin_load_dir(&mut self, dir: PathBuf, egui_ctx: Option<&egui::Context>) {
        self.stop_loader();
        self.current_dir = dir.clone();
        self.address_input = dir.to_string_lossy().into_owned();
        self.all_entries.clear();
        self.visible_indices.clear();
        self.subfolder_indices.clear();
        self.selected_paths.clear();
        self.primary_selected = None;
        self.selection_anchor = None;
        self.pending_drag_move = None;
        self.drag_move = None;
        self.hovered_drop_target = None;
        self.marquee = None;
        self.preview.clear();
        self.load_elapsed_ms = 0;
        self.status_note = "Loading...".to_string();
        self.load_handle = Some(start_folder_load(dir, egui_ctx.cloned()));
    }

    fn navigate_to(&mut self, dir: PathBuf, push_history: bool, ctx: &mut ServiceContext) {
        if !dir.exists() {
            ctx.notify_error(format!("Folder does not exist: {}", dir.display()));
            return;
        }
        if !dir.is_dir() {
            ctx.notify_error(format!("Not a folder: {}", dir.display()));
            return;
        }
        if push_history && dir != self.current_dir {
            self.back_stack.push(self.current_dir.clone());
            self.forward_stack.clear();
        }
        let egui_ctx = ctx.egui_ctx.clone();
        self.begin_load_dir(dir, Some(&egui_ctx));
        self.save_prefs(ctx);
    }

    fn refresh(&mut self, ctx: &mut ServiceContext) {
        let keep_primary = self.primary_selected.clone();
        let dir = self.current_dir.clone();
        let egui_ctx = ctx.egui_ctx.clone();
        self.begin_load_dir(dir, Some(&egui_ctx));
        self.pending_select_path = keep_primary;
    }

    fn go_back(&mut self, ctx: &mut ServiceContext) {
        while let Some(prev) = self.back_stack.pop() {
            if prev.is_dir() {
                self.forward_stack.push(self.current_dir.clone());
                self.navigate_to(prev, false, ctx);
                return;
            }
        }
    }

    fn go_forward(&mut self, ctx: &mut ServiceContext) {
        while let Some(next) = self.forward_stack.pop() {
            if next.is_dir() {
                self.back_stack.push(self.current_dir.clone());
                self.navigate_to(next, false, ctx);
                return;
            }
        }
    }

    fn go_up(&mut self, ctx: &mut ServiceContext) {
        if let Some(parent) = self.current_dir.parent() {
            let parent_buf = parent.to_path_buf();
            let old = self.current_dir.clone();
            self.navigate_to(parent_buf, true, ctx);
            self.pending_select_path = Some(old);
        }
    }

    fn poll_loader(&mut self, ctx: &mut ServiceContext) {
        let mut finished = false;
        let mut added_any = false;
        let mut error_msg: Option<String> = None;

        if let Some(ref handle) = self.load_handle {
            loop {
                match handle.rx.try_recv() {
                    Ok(FolderLoadMessage::Batch(batch)) => {
                        if !batch.is_empty() {
                            self.all_entries.extend(batch);
                            added_any = true;
                        }
                    }
                    Ok(FolderLoadMessage::Done {
                        elapsed_ms,
                        cancelled,
                        error,
                    }) => {
                        self.load_elapsed_ms = elapsed_ms;
                        finished = true;
                        if let Some(err) = error {
                            error_msg = Some(err);
                            self.status_note = "Error".to_string();
                        } else if cancelled {
                            self.status_note = "Cancelled".to_string();
                        } else {
                            self.status_note = format!("{elapsed_ms} ms");
                        }
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        finished = true;
                        self.status_note = "Ready".to_string();
                        break;
                    }
                }
            }
        }

        if finished {
            self.load_handle = None;
        }
        if let Some(err) = error_msg {
            ctx.notify_error(err);
        }
        if added_any || finished {
            self.sort_and_rebuild_views();
        }
        if let Some(ref pending) = self.pending_select_path.clone() {
            if self.all_entries.iter().any(|e| &e.path == pending) {
                self.selected_paths.clear();
                self.selected_paths.insert(pending.clone());
                self.primary_selected = Some(pending.clone());
                self.pending_select_path = None;
            } else if finished {
                self.pending_select_path = None;
            }
        }
    }

    fn sort_and_rebuild_views(&mut self) {
        sort_entries(
            &mut self.all_entries,
            self.sort_col,
            self.sort_asc,
            self.folders_first,
        );
        self.rebuild_visible_indices();
    }

    fn rebuild_visible_indices(&mut self) {
        self.visible_indices.clear();
        self.subfolder_indices.clear();

        for (idx, entry) in self.all_entries.iter().enumerate() {
            if entry.is_dir && (self.show_hidden || !entry.is_hidden) {
                self.subfolder_indices.push(idx);
            }
            if matches_live_filter(entry, &self.filter_text, self.show_hidden) {
                self.visible_indices.push(idx);
            }
        }

        // Subfolders in sidebar always alphabetically sorted
        let entries = &self.all_entries;
        self.subfolder_indices
            .sort_by(|&a, &b| entries[a].name_lower.cmp(&entries[b].name_lower));
    }

    fn primary_entry(&self) -> Option<&ExplorerEntry> {
        let path = self.primary_selected.as_ref()?;
        self.all_entries.iter().find(|e| &e.path == path)
    }

    fn selected_paths_ordered(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for &idx in &self.visible_indices {
            let p = &self.all_entries[idx].path;
            if self.selected_paths.contains(p) {
                out.push(p.clone());
            }
        }
        if out.is_empty() {
            if let Some(ref p) = self.primary_selected {
                out.push(p.clone());
            }
        }
        out
    }

    fn select_single(&mut self, visible_pos: usize) {
        if let Some(&entry_idx) = self.visible_indices.get(visible_pos) {
            let path = self.all_entries[entry_idx].path.clone();
            self.selected_paths.clear();
            self.selected_paths.insert(path.clone());
            self.primary_selected = Some(path);
            self.selection_anchor = Some(visible_pos);
        }
    }

    fn select_all(&mut self) {
        self.selected_paths.clear();
        for &idx in &self.visible_indices {
            self.selected_paths.insert(self.all_entries[idx].path.clone());
        }
        if let Some(ref primary) = self.primary_selected {
            if !self.selected_paths.contains(primary) {
                self.primary_selected = None;
            }
        }
        if self.primary_selected.is_none() {
            self.primary_selected = self
                .visible_indices
                .first()
                .map(|&i| self.all_entries[i].path.clone());
        }
        self.selection_anchor = if self.visible_indices.is_empty() {
            None
        } else {
            Some(0)
        };
    }

    fn perform_drop_transfer(
        &mut self,
        sources: &[PathBuf],
        is_copy: bool,
        target_dir: &Path,
        ctx: &mut ServiceContext,
    ) {
        if !can_drop_into(sources, target_dir) {
            return;
        }
        let op = if is_copy {
            ClipboardOp::Copy
        } else {
            ClipboardOp::Cut
        };
        match paste_entries(sources, op, target_dir) {
            Ok(created) => {
                if !is_copy {
                    for p in sources {
                        self.preview.invalidate_path(p);
                    }
                    if let Some(ref mut clip) = self.clipboard {
                        if clip.op == ClipboardOp::Cut {
                            clip.paths.retain(|p| !sources.contains(p));
                            if clip.paths.is_empty() {
                                self.clipboard = None;
                            }
                        }
                    }
                }
                let verb = if is_copy { "Copied" } else { "Moved" };
                let target_label = target_display_name(target_dir);
                ctx.notify_info(format!("{verb} {} item(s) to {target_label}", created.len()));
                self.refresh(ctx);
            }
            Err(err) => {
                ctx.notify_error(err);
                self.refresh(ctx);
            }
        }
    }

    fn update_drag_and_marquee_pre_render(&mut self, ui: &Ui) {
        let cancel = self.active_modal.is_some()
            || ui.input(|i| i.key_pressed(egui::Key::Escape));
        if cancel {
            self.pending_drag_move = None;
            self.drag_move = None;
            self.hovered_drop_target = None;
            self.marquee = None;
            return;
        }

        self.hovered_drop_target = None;

        if let Some(ref pending) = self.pending_drag_move {
            let still_active = ui.input(|i| i.pointer.primary_down() || i.pointer.primary_released());
            if still_active {
                let pos = ui.input(|i| i.pointer.latest_pos().or(i.pointer.interact_pos()));
                if let Some(pos) = pos {
                    if pos.distance(pending.start_pos) > 6.0 {
                        if let Some(pending) = self.pending_drag_move.take() {
                            if !self.selected_paths.contains(&pending.anchor_path) {
                                self.select_single(pending.anchor_vis_pos);
                            }
                            let sources = self.selected_paths_ordered();
                            if !sources.is_empty() {
                                let is_copy = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
                                self.drag_move = Some(ActiveDragMove { sources, is_copy });
                            }
                        }
                    } else if ui.input(|i| i.pointer.primary_released()) {
                        self.pending_drag_move = None;
                    }
                } else if ui.input(|i| i.pointer.primary_released()) {
                    self.pending_drag_move = None;
                }
            } else {
                self.pending_drag_move = None;
            }
        }

        if let Some(ref mut drag) = self.drag_move {
            drag.is_copy = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
        }
    }

    fn handle_row_click(&mut self, visible_pos: usize, modifiers: egui::Modifiers) {
        let Some(&entry_idx) = self.visible_indices.get(visible_pos) else {
            return;
        };
        let path = self.all_entries[entry_idx].path.clone();

        if modifiers.shift {
            let anchor = self.selection_anchor.unwrap_or(visible_pos);
            let (lo, hi) = if anchor <= visible_pos {
                (anchor, visible_pos)
            } else {
                (visible_pos, anchor)
            };
            if !modifiers.ctrl && !modifiers.command {
                self.selected_paths.clear();
            }
            for pos in lo..=hi {
                if let Some(&ei) = self.visible_indices.get(pos) {
                    self.selected_paths.insert(self.all_entries[ei].path.clone());
                }
            }
            self.primary_selected = Some(path);
        } else if modifiers.ctrl || modifiers.command {
            if self.selected_paths.contains(&path) {
                self.selected_paths.remove(&path);
                if self.primary_selected.as_ref() == Some(&path) {
                    self.primary_selected = self.selected_paths.iter().next().cloned();
                }
            } else {
                self.selected_paths.insert(path.clone());
                self.primary_selected = Some(path);
                self.selection_anchor = Some(visible_pos);
            }
        } else {
            self.select_single(visible_pos);
        }
    }

    fn open_path_or_dir(&mut self, path: &Path, is_dir: bool, ctx: &mut ServiceContext) {
        if is_dir {
            self.navigate_to(path.to_path_buf(), true, ctx);
        } else {
            ctx.push_command(ModuleCommand::OpenPathExternal(path.to_path_buf()));
        }
    }

    fn open_primary(&mut self, ctx: &mut ServiceContext) {
        if let Some(entry) = self.primary_entry().cloned() {
            self.open_path_or_dir(&entry.path, entry.is_dir, ctx);
        }
    }

    fn open_in_module(&self, module_id: &'static str, path: PathBuf, ctx: &mut ServiceContext) {
        ctx.push_command(ModuleCommand::OpenModule {
            module_id: module_id.to_string(),
            file: Some(path),
        });
    }

    fn open_deep_search(&self, folder: PathBuf, ctx: &mut ServiceContext) {
        ctx.push_command(ModuleCommand::OpenModule {
            module_id: "search".to_string(),
            file: Some(folder),
        });
    }

    fn set_clipboard(&mut self, op: ClipboardOp, paths: Vec<PathBuf>, ctx: &mut ServiceContext) {
        if paths.is_empty() {
            return;
        }
        let count = paths.len();
        self.clipboard = Some(FileClipboard { op, paths });
        let verb = if op == ClipboardOp::Cut {
            "Cut"
        } else {
            "Copied"
        };
        ctx.notify_info(format!("{verb} {count} item(s) to file clipboard"));
    }

    fn perform_paste(&mut self, ctx: &mut ServiceContext) {
        let Some(clip) = self.clipboard.clone() else {
            ctx.notify_warn("Clipboard is empty.");
            return;
        };
        match paste_entries(&clip.paths, clip.op, &self.current_dir) {
            Ok(created) => {
                let first_created = created.first().cloned();
                if clip.op == ClipboardOp::Cut {
                    self.clipboard = None;
                }
                ctx.notify_info(format!("Pasted {} item(s)", created.len()));
                self.refresh(ctx);
                self.pending_select_path = first_created;
            }
            Err(err) => {
                ctx.notify_error(err);
            }
        }
    }

    fn trigger_new_folder_modal(&mut self) {
        self.active_modal = Some(ActiveModal::NewFolder {
            name: "New Folder".to_string(),
            error: None,
            focus_pending: true,
        });
    }

    fn trigger_rename_modal(&mut self, target: PathBuf) {
        let current_name = target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        self.active_modal = Some(ActiveModal::Rename {
            target,
            new_name: current_name,
            error: None,
            focus_pending: true,
        });
    }

    fn trigger_delete_modal(&mut self, targets: Vec<PathBuf>) {
        if targets.is_empty() {
            return;
        }
        self.active_modal = Some(ActiveModal::DeleteConfirm { targets });
    }

    fn copy_text(&self, text: &str, desc: &str, ctx: &mut ServiceContext) {
        match ctx.clipboard_set_text(text) {
            Ok(()) => ctx.notify_info(format!("Copied {desc}")),
            Err(e) => ctx.notify_error(e),
        }
    }

    fn execute_context_action(&mut self, action: ContextAction, ctx: &mut ServiceContext) {
        match action {
            ContextAction::Open(path, is_dir) => self.open_path_or_dir(&path, is_dir, ctx),
            ContextAction::OpenModule { module_id, path } => {
                self.open_in_module(module_id, path, ctx)
            }
            ContextAction::Reveal(path) => {
                ctx.push_command(ModuleCommand::RevealInFolder(path));
            }
            ContextAction::DeepSearch(dir) => self.open_deep_search(dir, ctx),
            ContextAction::Cut(paths) => self.set_clipboard(ClipboardOp::Cut, paths, ctx),
            ContextAction::Copy(paths) => self.set_clipboard(ClipboardOp::Copy, paths, ctx),
            ContextAction::Paste => self.perform_paste(ctx),
            ContextAction::NewFolder => self.trigger_new_folder_modal(),
            ContextAction::Rename(path) => self.trigger_rename_modal(path),
            ContextAction::Delete(paths) => self.trigger_delete_modal(paths),
            ContextAction::CopyText(text, desc) => self.copy_text(&text, desc, ctx),
            ContextAction::Refresh => self.refresh(ctx),
            ContextAction::ToggleHidden => {
                self.show_hidden = !self.show_hidden;
                self.rebuild_visible_indices();
                self.save_prefs(ctx);
            }
        }
    }

    fn handle_shortcuts(&mut self, ui: &Ui, ctx: &mut ServiceContext) {
        if self.active_modal.is_some() || ui.ctx().wants_keyboard_input() {
            return;
        }

        let (
            f5,
            f2,
            del,
            enter,
            backspace,
            alt_left,
            alt_right,
            ctrl_c,
            ctrl_x,
            ctrl_v,
            ctrl_a,
            ctrl_shift_n,
        ) = ui.input(|i| {
            let ctrl = i.modifiers.ctrl || i.modifiers.command;
            let alt = i.modifiers.alt;
            let shift = i.modifiers.shift;
            (
                i.key_pressed(egui::Key::F5),
                i.key_pressed(egui::Key::F2),
                i.key_pressed(egui::Key::Delete),
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Backspace),
                alt && i.key_pressed(egui::Key::ArrowLeft),
                alt && i.key_pressed(egui::Key::ArrowRight),
                ctrl && !shift && i.key_pressed(egui::Key::C),
                ctrl && !shift && i.key_pressed(egui::Key::X),
                ctrl && !shift && i.key_pressed(egui::Key::V),
                ctrl && !shift && i.key_pressed(egui::Key::A),
                ctrl && shift && i.key_pressed(egui::Key::N),
            )
        });

        if f5 {
            self.refresh(ctx);
        } else if f2 {
            if let Some(path) = self.primary_selected.clone() {
                self.trigger_rename_modal(path);
            }
        } else if del {
            let targets = self.selected_paths_ordered();
            self.trigger_delete_modal(targets);
        } else if enter {
            self.open_primary(ctx);
        } else if backspace {
            self.go_up(ctx);
        } else if alt_left {
            self.go_back(ctx);
        } else if alt_right {
            self.go_forward(ctx);
        } else if ctrl_c {
            let paths = self.selected_paths_ordered();
            self.set_clipboard(ClipboardOp::Copy, paths, ctx);
        } else if ctrl_x {
            let paths = self.selected_paths_ordered();
            self.set_clipboard(ClipboardOp::Cut, paths, ctx);
        } else if ctrl_v {
            self.perform_paste(ctx);
        } else if ctrl_a {
            self.select_all();
        } else if ctrl_shift_n {
            self.trigger_new_folder_modal();
        }
    }

    fn render_menu_bar(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        let has_sel = !self.selected_paths.is_empty() || self.primary_selected.is_some();
        let has_primary = self.primary_selected.is_some();
        let has_clip = self.clipboard.is_some();
        let primary_entry = self.primary_entry().cloned();

        classic_menu_bar(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui
                    .add_enabled(has_primary, egui::Button::new("Open"))
                    .clicked()
                {
                    ui.close_menu();
                    self.open_primary(ctx);
                }
                if ui.button("New Folder... (Ctrl+Shift+N)").clicked() {
                    ui.close_menu();
                    self.trigger_new_folder_modal();
                }
                if ui
                    .add_enabled(has_primary, egui::Button::new("Rename... (F2)"))
                    .clicked()
                {
                    ui.close_menu();
                    if let Some(p) = self.primary_selected.clone() {
                        self.trigger_rename_modal(p);
                    }
                }
                if ui
                    .add_enabled(has_sel, egui::Button::new("Delete... (Del)"))
                    .clicked()
                {
                    ui.close_menu();
                    let targets = self.selected_paths_ordered();
                    self.trigger_delete_modal(targets);
                }
                ui.separator();
                if ui.button("Open Current Folder in OS").clicked() {
                    ui.close_menu();
                    ctx.push_command(ModuleCommand::RevealInFolder(self.current_dir.clone()));
                }
                if ui.button("Deep Search Here...").clicked() {
                    ui.close_menu();
                    self.open_deep_search(self.current_dir.clone(), ctx);
                }
                ui.separator();
                if ui.button("Close").clicked() {
                    ui.close_menu();
                    ctx.push_command(ModuleCommand::RequestClose);
                }
            });

            ui.menu_button("Edit", |ui| {
                if ui
                    .add_enabled(has_sel, egui::Button::new("Cut (Ctrl+X)"))
                    .clicked()
                {
                    ui.close_menu();
                    let paths = self.selected_paths_ordered();
                    self.set_clipboard(ClipboardOp::Cut, paths, ctx);
                }
                if ui
                    .add_enabled(has_sel, egui::Button::new("Copy (Ctrl+C)"))
                    .clicked()
                {
                    ui.close_menu();
                    let paths = self.selected_paths_ordered();
                    self.set_clipboard(ClipboardOp::Copy, paths, ctx);
                }
                if ui
                    .add_enabled(has_clip, egui::Button::new("Paste (Ctrl+V)"))
                    .clicked()
                {
                    ui.close_menu();
                    self.perform_paste(ctx);
                }
                ui.separator();
                if ui.button("Select All (Ctrl+A)").clicked() {
                    ui.close_menu();
                    self.select_all();
                }
                if ui
                    .add_enabled(has_sel, egui::Button::new("Clear Selection"))
                    .clicked()
                {
                    ui.close_menu();
                    self.selected_paths.clear();
                    self.primary_selected = None;
                    self.preview.clear();
                }
                ui.separator();
                if ui
                    .add_enabled(has_primary, egui::Button::new("Copy Full Path"))
                    .clicked()
                {
                    ui.close_menu();
                    if let Some(p) = self.primary_selected.clone() {
                        self.copy_text(&p.to_string_lossy(), "full path", ctx);
                    }
                }
                if ui
                    .add_enabled(has_primary, egui::Button::new("Copy Filename"))
                    .clicked()
                {
                    ui.close_menu();
                    if let Some(ref e) = primary_entry {
                        self.copy_text(&e.name, "filename", ctx);
                    }
                }
            });

            ui.menu_button("View", |ui| {
                if ui
                    .selectable_label(self.view_mode == ViewMode::Details, "Details View")
                    .clicked()
                {
                    ui.close_menu();
                    self.view_mode = ViewMode::Details;
                    self.save_prefs(ctx);
                }
                if ui
                    .selectable_label(self.view_mode == ViewMode::Icons, "Icons View")
                    .clicked()
                {
                    ui.close_menu();
                    self.view_mode = ViewMode::Icons;
                    self.save_prefs(ctx);
                }
                ui.separator();
                if ui
                    .checkbox(&mut self.preview_open, "Preview / Details Pane")
                    .changed()
                {
                    ui.close_menu();
                    self.save_prefs(ctx);
                }
                if ui
                    .checkbox(&mut self.show_hidden, "Show Hidden Files")
                    .changed()
                {
                    ui.close_menu();
                    self.rebuild_visible_indices();
                    self.save_prefs(ctx);
                }
                if ui
                    .checkbox(&mut self.folders_first, "Folders Always First")
                    .changed()
                {
                    ui.close_menu();
                    self.sort_and_rebuild_views();
                    self.save_prefs(ctx);
                }
                ui.separator();
                if ui.button("Refresh (F5)").clicked() {
                    ui.close_menu();
                    self.refresh(ctx);
                }
            });

            ui.menu_button("Tools", |ui| {
                if ui.button("Deep Search Here...").clicked() {
                    ui.close_menu();
                    self.open_deep_search(self.current_dir.clone(), ctx);
                }
                if let Some(ref entry) = primary_entry {
                    if !entry.is_dir {
                        ui.separator();
                        if is_notepad_editable(&entry.ext)
                            && ui.button("Open in OctoKing Notepad").clicked()
                        {
                            ui.close_menu();
                            self.open_in_module("notepad", entry.path.clone(), ctx);
                        }
                        if is_paint_editable(&entry.ext)
                            && ui.button("Open in OctoKing Paint").clicked()
                        {
                            ui.close_menu();
                            self.open_in_module("paint", entry.path.clone(), ctx);
                        }
                        if is_image_viewer_supported(&entry.ext)
                            && ui.button("Open in OctoKing Image Viewer").clicked()
                        {
                            ui.close_menu();
                            self.open_in_module("image-viewer", entry.path.clone(), ctx);
                        }
                        if is_sound_studio_supported(&entry.ext)
                            && ui.button("Open in OctoKing Sound Studio").clicked()
                        {
                            ui.close_menu();
                            self.open_in_module("sound", entry.path.clone(), ctx);
                        }
                        if (is_sound_studio_supported(&entry.ext)
                            || entry.kind == FileKind::Videos
                            || entry.ext.eq_ignore_ascii_case("m3u")
                            || entry.ext.eq_ignore_ascii_case("m3u8"))
                            && ui.button("Open in OctoKing Media Player").clicked()
                        {
                            ui.close_menu();
                            self.open_in_module("player", entry.path.clone(), ctx);
                        }
                        if is_archive_supported(&entry.ext)
                            && ui.button("Open in OctoKing Archive Manager").clicked()
                        {
                            ui.close_menu();
                            self.open_in_module("archive", entry.path.clone(), ctx);
                        }
                    }
                }
            });

            ui.menu_button("Help", |ui| {
                if ui.button("Credits & About OctoKing").clicked() {
                    ui.close_menu();
                    ctx.push_command(ModuleCommand::ShowCredits);
                }
            });
        });
    }

    fn render_toolbars(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        // Row 1: Navigation + Editable Address Bar
        classic_toolbar_strip(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.add_enabled_ui(!self.back_stack.is_empty(), |ui| {
                if classic_button(ui, "< Back")
                    .on_hover_text("Back (Alt+Left)")
                    .clicked()
                {
                    self.go_back(ctx);
                }
            });
            ui.add_enabled_ui(!self.forward_stack.is_empty(), |ui| {
                if classic_button(ui, "Forward >")
                    .on_hover_text("Forward (Alt+Right)")
                    .clicked()
                {
                    self.go_forward(ctx);
                }
            });
            ui.add_enabled_ui(self.current_dir.parent().is_some(), |ui| {
                if classic_button(ui, "^ Up")
                    .on_hover_text("Parent Folder (Backspace)")
                    .clicked()
                {
                    self.go_up(ctx);
                }
            });
            if classic_button(ui, "Refresh")
                .on_hover_text("Reload current folder (F5)")
                .clicked()
            {
                self.refresh(ctx);
            }

            classic_vertical_separator(ui);

            ui.label("Address:");
            let addr_w = (ui.max_rect().right() - ui.cursor().left() - 64.0).max(120.0);
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.address_input).desired_width(addr_w),
            );
            let enter_addr = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if classic_button(ui, "Go").clicked() || enter_addr {
                let target = PathBuf::from(self.address_input.trim());
                self.navigate_to(target, true, ctx);
            }
        });

        // Row 2: Clickable Breadcrumb Bar
        let crumbs = format_breadcrumbs(&self.current_dir);
        let mut jump_to: Option<PathBuf> = None;
        let drag_sources = if self.active_modal.is_none() {
            self.drag_move.as_ref().map(|d| d.sources.clone())
        } else {
            None
        };
        let mut hovered_crumb_drop: Option<PathBuf> = None;
        classic_toolbar_strip(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new("Path:").small());
            let palette = active_palette(ui.ctx());
            for (idx, (label, path)) in crumbs.iter().enumerate() {
                if idx > 0 {
                    ui.label(RichText::new(">").small());
                }
                let is_last = idx + 1 == crumbs.len();
                let btn_text = if is_last {
                    RichText::new(label).small().strong()
                } else {
                    RichText::new(label).small()
                };
                let resp = ui
                    .small_button(btn_text)
                    .on_hover_text(path.to_string_lossy());
                if let Some(ref sources) = drag_sources {
                    if pointer_over_clipped(ui, resp.rect) && can_drop_into(sources, path) {
                        draw_drop_target_highlight(ui.painter(), resp.rect, &palette);
                        hovered_crumb_drop = Some(path.clone());
                    }
                }
                if resp.clicked() && drag_sources.is_none() {
                    jump_to = Some(path.clone());
                }
            }
        });
        if let Some(target) = hovered_crumb_drop {
            self.hovered_drop_target = Some(target);
        }
        if let Some(dir) = jump_to {
            self.navigate_to(dir, true, ctx);
        }

        // Row 3: Live Filter + Deep Search Here + View/Sort/Preview/New Folder/Hidden
        classic_toolbar_strip(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label("Filter:");
            let filter_resp = ui.add(
                egui::TextEdit::singleline(&mut self.filter_text)
                    .desired_width(140.0)
                    .hint_text("Type to filter (or *?)..."),
            );
            if filter_resp.changed() {
                self.rebuild_visible_indices();
            }
            if !self.filter_text.is_empty() && ui.small_button("x").clicked() {
                self.filter_text.clear();
                self.rebuild_visible_indices();
            }

            classic_vertical_separator(ui);

            if classic_button(ui, "Deep Search Here...")
                .on_hover_text("Open OctoKing Search aimed at this folder")
                .clicked()
            {
                self.open_deep_search(self.current_dir.clone(), ctx);
            }

            classic_vertical_separator(ui);

            if classic_toggle_button(ui, "Details", self.view_mode == ViewMode::Details).clicked()
            {
                self.view_mode = ViewMode::Details;
                self.save_prefs(ctx);
            }
            if classic_toggle_button(ui, "Icons", self.view_mode == ViewMode::Icons).clicked() {
                self.view_mode = ViewMode::Icons;
                self.save_prefs(ctx);
            }

            classic_vertical_separator(ui);

            ui.label("Sort:");
            let prev_sort = self.sort_col;
            egui::ComboBox::from_id_salt("explorer_sort_col")
                .selected_text(self.sort_col.toolbar_label())
                .width(86.0)
                .show_ui(ui, |ui| {
                    for &(col, label) in &SortColumn::TOOLBAR_OPTIONS {
                        ui.selectable_value(&mut self.sort_col, col, label);
                    }
                });
            if self.sort_col != prev_sort {
                self.sort_and_rebuild_views();
            }
            let dir_label = if self.sort_asc { "Asc ^" } else { "Desc v" };
            if classic_button(ui, dir_label)
                .on_hover_text("Toggle sort order (Ascending / Descending)")
                .clicked()
            {
                self.sort_asc = !self.sort_asc;
                self.sort_and_rebuild_views();
            }

            classic_vertical_separator(ui);

            if classic_toggle_button(ui, "Preview", self.preview_open)
                .on_hover_text("Toggle bottom Preview / Details pane")
                .clicked()
            {
                self.preview_open = !self.preview_open;
                self.save_prefs(ctx);
            }

            if classic_button(ui, "New Folder").clicked() {
                self.trigger_new_folder_modal();
            }

            if classic_toggle_button(ui, "Show Hidden", self.show_hidden).clicked() {
                self.show_hidden = !self.show_hidden;
                self.rebuild_visible_indices();
                self.save_prefs(ctx);
            }
        });
    }

    fn render_sidebar(&mut self, ui: &mut Ui, ctx: &mut ServiceContext, outer_h: f32) {
        let palette = active_palette(ui.ctx());
        let inner_h = (outer_h - 8.0).max(40.0);
        let inner_w = (self.sidebar_width - 8.0).max(60.0);
        let mut nav_target: Option<PathBuf> = None;
        let drag_sources = if self.active_modal.is_none() {
            self.drag_move.as_ref().map(|d| d.sources.as_slice())
        } else {
            None
        };
        let mut hovered_drop: Option<PathBuf> = None;

        bevel_frame_sunken(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_min_size(egui::vec2(inner_w, inner_h));
                ui.set_max_size(egui::vec2(inner_w, inner_h));

                egui::ScrollArea::vertical()
                    .id_salt("explorer_sidebar_scroll")
                    .auto_shrink([false, false])
                    .max_width(inner_w)
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_min_width((inner_w - 6.0).max(40.0));

                            ui.label(RichText::new("Quick Access").small().strong());
                            for qa in &self.quick_access {
                                let active = self.current_dir == qa.path;
                                let (resp, drop_hover) = sidebar_nav_row(
                                    ui,
                                    &qa.label,
                                    active,
                                    &palette,
                                    true,
                                    Some((&qa.path, drag_sources)),
                                );
                                if drop_hover {
                                    hovered_drop = Some(qa.path.clone());
                                }
                                let resp = if drag_sources.is_none() {
                                    resp.on_hover_text(qa.path.to_string_lossy())
                                } else {
                                    resp
                                };
                                if resp.clicked() && drag_sources.is_none() {
                                    nav_target = Some(qa.path.clone());
                                }
                            }

                            ui.add_space(6.0);
                            ui.label(RichText::new("Drives / Roots").small().strong());
                            for drv in &self.drives {
                                let active = self.current_dir == drv.path;
                                let (resp, drop_hover) = sidebar_nav_row(
                                    ui,
                                    &drv.label,
                                    active,
                                    &palette,
                                    true,
                                    Some((&drv.path, drag_sources)),
                                );
                                if drop_hover {
                                    hovered_drop = Some(drv.path.clone());
                                }
                                if resp.clicked() && drag_sources.is_none() {
                                    nav_target = Some(drv.path.clone());
                                }
                            }

                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(format!(
                                    "Subfolders ({})",
                                    self.subfolder_indices.len()
                                ))
                                .small()
                                .strong(),
                            );
                            if self.subfolder_indices.is_empty() {
                                ui.label(
                                    RichText::new("  (none)")
                                        .small()
                                        .color(palette.text_muted),
                                );
                            } else {
                                for &idx in &self.subfolder_indices {
                                    let entry = &self.all_entries[idx];
                                    let (resp, drop_hover) = sidebar_nav_row(
                                        ui,
                                        &entry.name,
                                        false,
                                        &palette,
                                        true,
                                        Some((&entry.path, drag_sources)),
                                    );
                                    if drop_hover {
                                        hovered_drop = Some(entry.path.clone());
                                    }
                                    let resp = if drag_sources.is_none() {
                                        resp.on_hover_text(&entry.name)
                                    } else {
                                        resp
                                    };
                                    if resp.clicked() && drag_sources.is_none() {
                                        nav_target = Some(entry.path.clone());
                                    }
                                }
                            }
                        });
                    });
            });
        });

        if let Some(target) = hovered_drop {
            self.hovered_drop_target = Some(target);
        }
        if let Some(dir) = nav_target {
            self.navigate_to(dir, true, ctx);
        }
    }

    fn render_details_view(
        &mut self,
        ui: &mut Ui,
        ctx: &mut ServiceContext,
        outer_h: f32,
        outer_w: f32,
    ) {
        let palette = active_palette(ui.ctx());
        let inner_h = (outer_h - 8.0).max(48.0);
        let inner_w = (outer_w - 8.0).max(160.0);
        let mut save_needed = false;

        bevel_frame_sunken(ui, |ui| {
            ui.set_min_size(egui::vec2(inner_w, inner_h));
            ui.set_max_size(egui::vec2(inner_w, inner_h));
            ui.spacing_mut().item_spacing.y = 1.0;

            let cols_total_w: f32 = self.col_widths.iter().sum();
            let strip_w = cols_total_w.max(inner_w);

            let mut clicked_col: Option<SortColumn> = None;
            let mut auto_fit_col: Option<usize> = None;
            let mut dragging_guide_x: Option<f32> = None;

            // Sticky Header Strip
            egui::ScrollArea::horizontal()
                .id_salt("explorer_details_header_hscroll")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .horizontal_scroll_offset(self.table_scroll_x)
                .enable_scrolling(false)
                .auto_shrink([false, true])
                .max_height(22.0)
                .show(ui, |ui| {
                    ui.set_min_width(strip_w);
                    let (hdr_strip_rect, _) =
                        ui.allocate_exact_size(egui::vec2(strip_w, 20.0), Sense::hover());

                    let mut x = hdr_strip_rect.left();
                    for (col_idx, &(col, label)) in SortColumn::ALL.iter().enumerate() {
                        let w = self.col_widths[col_idx];
                        let col_rect = Rect::from_min_size(
                            egui::pos2(x, hdr_strip_rect.top()),
                            egui::vec2(w, 20.0),
                        );

                        let click_left = col_rect.left() + if col_idx == 0 { 0.0 } else { 3.0 };
                        let click_right = (col_rect.right() - 3.0).max(click_left + 4.0);
                        let click_rect = Rect::from_min_max(
                            egui::pos2(click_left, col_rect.top()),
                            egui::pos2(click_right, col_rect.bottom()),
                        );
                        let hdr_resp = ui.interact(
                            click_rect,
                            ui.id().with(("explorer_col_hdr", col_idx)),
                            Sense::click(),
                        );

                        let split_rect = Rect::from_min_max(
                            egui::pos2(col_rect.right() - 3.0, col_rect.top()),
                            egui::pos2(col_rect.right() + 3.0, col_rect.bottom()),
                        );
                        let split_resp = ui.interact(
                            split_rect,
                            ui.id().with(("explorer_col_split", col_idx)),
                            Sense::click_and_drag(),
                        );

                        if ui.is_rect_visible(col_rect) {
                            let pressed = hdr_resp.is_pointer_button_down_on();
                            let bg = if hdr_resp.hovered() && !pressed {
                                palette.panel_bg_alt
                            } else {
                                palette.panel_bg
                            };
                            ui.painter().rect_filled(col_rect, CornerRadius::ZERO, bg);
                            octoking_ui::draw_bevel_rect(
                                ui.painter(),
                                col_rect,
                                !pressed,
                                &palette,
                            );

                            let text = if self.sort_col == col {
                                let arrow = if self.sort_asc { " ^" } else { " v" };
                                format!("{label}{arrow}")
                            } else {
                                label.to_string()
                            };
                            let font = egui::TextStyle::Small.resolve(ui.style());
                            let galley =
                                ui.painter()
                                    .layout_no_wrap(text, font, palette.text_primary);
                            let clipped = ui.painter().with_clip_rect(col_rect.shrink(3.0));
                            let pos = egui::pos2(
                                col_rect.left() + 5.0 + if pressed { 1.0 } else { 0.0 },
                                col_rect.center().y - galley.size().y * 0.5
                                    + if pressed { 1.0 } else { 0.0 },
                            );
                            clipped.galley(pos, galley, palette.text_primary);
                        }

                        if hdr_resp.clicked() {
                            clicked_col = Some(col);
                        }
                        if split_resp.hovered() || split_resp.dragged() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                            ui.painter().line_segment(
                                [
                                    egui::pos2(col_rect.right(), col_rect.top() + 2.0),
                                    egui::pos2(col_rect.right(), col_rect.bottom() - 2.0),
                                ],
                                Stroke::new(2.0_f32, palette.selection_bg),
                            );
                        }
                        if split_resp.dragged() {
                            self.col_widths[col_idx] =
                                resize_col_width(self.col_widths[col_idx], split_resp.drag_delta().x);
                            dragging_guide_x = Some(col_rect.right());
                        }
                        if split_resp.drag_stopped() {
                            save_needed = true;
                        }
                        if split_resp.double_clicked() {
                            auto_fit_col = Some(col_idx);
                            save_needed = true;
                        }

                        x += w;
                    }

                    if x < hdr_strip_rect.right() {
                        let filler = Rect::from_min_max(
                            egui::pos2(x, hdr_strip_rect.top()),
                            egui::pos2(hdr_strip_rect.right(), hdr_strip_rect.bottom()),
                        );
                        if ui.is_rect_visible(filler) {
                            ui.painter().rect_filled(filler, CornerRadius::ZERO, palette.panel_bg);
                            octoking_ui::draw_bevel_rect(ui.painter(), filler, true, &palette);
                        }
                    }
                });

            if let Some(col) = clicked_col {
                if self.sort_col == col {
                    self.sort_asc = !self.sort_asc;
                } else {
                    self.sort_col = col;
                    self.sort_asc = true;
                }
                self.sort_and_rebuild_views();
            }

            let row_height = 20.0;
            let total_rows = self.visible_indices.len();
            let mut lazy_probes = 0usize;
            let mut more_probes_needed = false;
            let mut visible_range = 0..0;
            let mut clicked_row: Option<(usize, egui::Modifiers)> = None;
            let mut double_clicked_row: Option<(PathBuf, bool)> = None;
            let mut right_clicked_row: Option<usize> = None;
            let mut pending_drag_start: Option<(usize, PathBuf, egui::Pos2)> = None;
            let mut hovered_drop: Option<PathBuf> = None;
            let mut visible_item_rects: Vec<(usize, Rect)> = Vec::new();
            let mut pending_action: Option<ContextAction> = None;
            let has_clip = self.clipboard.is_some();
            let cur_dir = self.current_dir.clone();
            let show_hidden = self.show_hidden;
            let drag_sources = if self.active_modal.is_none() {
                self.drag_move.as_ref().map(|d| d.sources.clone())
            } else {
                None
            };
            let suppress_tooltips = self.drag_move.is_some() || self.marquee.is_some();
            let body_avail_h = (inner_h - 22.0).max(32.0);
            let bg_rect = Rect::from_min_size(ui.cursor().min, egui::vec2(inner_w, body_avail_h));
            let bg_resp = ui.interact(
                bg_rect,
                ui.id().with("explorer_details_empty_bg"),
                Sense::click_and_drag(),
            );
            let mut row_interacted = false;

            let scroll_out = egui::ScrollArea::both()
                .id_salt("explorer_details_scroll")
                .drag_to_scroll(false)
                .auto_shrink([false, false])
                .max_height(body_avail_h)
                .show_rows(ui, row_height, total_rows, |ui, row_range| {
                    ui.set_min_width(strip_w);
                    visible_range = row_range.clone();
                    let font = egui::TextStyle::Body.resolve(ui.style());

                    for vis_pos in row_range {
                        let entry_idx = self.visible_indices[vis_pos];

                        // Lazy media probing ONLY for visible rows, capped per frame
                        if let Some(entry) = self.all_entries.get_mut(entry_idx) {
                            if entry.can_probe_media() && !entry.dims_probed {
                                if lazy_probes < MAX_MEDIA_PROBES_PER_FRAME {
                                    entry.dims = media_probe::probe_dimensions_with_ext(
                                        &entry.path,
                                        &entry.ext,
                                    );
                                    entry.dims_probed = true;
                                    lazy_probes += 1;
                                } else {
                                    more_probes_needed = true;
                                }
                            }
                        }

                        let entry = &self.all_entries[entry_idx];
                        let is_selected = self.selected_paths.contains(&entry.path);
                        let is_cut = self
                            .clipboard
                            .as_ref()
                            .map(|c| c.op == ClipboardOp::Cut && c.paths.contains(&entry.path))
                            .unwrap_or(false);

                        let (row_rect, row_resp) = ui.allocate_exact_size(
                            egui::vec2(strip_w, row_height),
                            Sense::click_and_drag(),
                        );
                        visible_item_rects.push((vis_pos, row_rect));

                        let is_drop_hover = entry.is_dir
                            && drag_sources.as_ref().is_some_and(|sources| {
                                pointer_over_clipped(ui, row_rect)
                                    && can_drop_into(sources, &entry.path)
                            });
                        if is_drop_hover {
                            hovered_drop = Some(entry.path.clone());
                        }

                        let mut hovered_tooltip: Option<String> = None;

                        if ui.is_rect_visible(row_rect) {
                            let bg = if is_drop_hover || is_selected {
                                palette.selection_bg
                            } else if vis_pos % 2 == 1 {
                                palette.panel_bg_alt.linear_multiply(0.98)
                            } else {
                                palette.surface_bg
                            };
                            let fg = if is_drop_hover || is_selected {
                                palette.selection_text
                            } else if is_cut || entry.is_hidden {
                                palette.text_muted
                            } else {
                                palette.text_primary
                            };

                            ui.painter().rect_filled(row_rect, CornerRadius::ZERO, bg);
                            if is_drop_hover {
                                draw_drop_target_outline(ui.painter(), row_rect, &palette);
                            }

                            // Small crisp retro badge in Name column
                            let badge_rect = Rect::from_min_size(
                                egui::pos2(row_rect.left() + 4.0, row_rect.top() + 3.0),
                                egui::vec2(14.0, 14.0),
                            );
                            draw_entry_badge(ui.painter(), badge_rect, entry, &palette);

                            let type_str = format_type_cell(entry);
                            let size_str = if entry.is_dir {
                                String::new()
                            } else {
                                format_size(entry.size)
                            };
                            let mod_str = format_timestamp(entry.modified_secs);
                            let media_str = format_media_cell(entry);

                            let cells = [
                                (entry.name.as_str(), false),
                                (type_str.as_str(), false),
                                (entry.kind_label(), false),
                                (size_str.as_str(), true),
                                (mod_str.as_str(), false),
                                (media_str.as_str(), false),
                            ];

                            let hover_pos = row_resp.hover_pos();
                            let mut col_x = row_rect.left();
                            for (col_idx, (text, right_align)) in cells.into_iter().enumerate() {
                                let col_w = self.col_widths[col_idx];
                                let col_left = col_x;
                                let col_right = col_x + col_w;
                                let left_pad = if col_idx == 0 { 22.0 } else { 4.0 };
                                let right_pad = if right_align { 6.0 } else { 4.0 };
                                let cell_rect = Rect::from_min_max(
                                    egui::pos2(col_left + left_pad, row_rect.top()),
                                    egui::pos2(
                                        (col_right - right_pad).max(col_left + left_pad + 8.0),
                                        row_rect.bottom(),
                                    ),
                                );

                                let text_width = draw_clipped_cell_text(
                                    ui,
                                    cell_rect,
                                    text,
                                    font.clone(),
                                    fg,
                                    right_align,
                                );

                                if !suppress_tooltips && text_width > cell_rect.width() + 0.5 {
                                    if let Some(pos) = hover_pos {
                                        if pos.x >= col_left && pos.x < col_right {
                                            hovered_tooltip = Some(if col_idx == 0 {
                                                format!("{}\n{}", entry.name, entry.path.display())
                                            } else {
                                                text.to_string()
                                            });
                                        }
                                    }
                                }

                                col_x = col_right;
                            }
                        }

                        if row_resp.drag_started_by(egui::PointerButton::Primary) {
                            if let Some(pos) =
                                ui.input(|i| i.pointer.press_origin().or(i.pointer.latest_pos()))
                            {
                                pending_drag_start = Some((vis_pos, entry.path.clone(), pos));
                            }
                            row_interacted = true;
                        }
                        if row_resp.clicked() {
                            clicked_row = Some((vis_pos, ui.input(|i| i.modifiers)));
                            row_interacted = true;
                        }
                        if row_resp.double_clicked() {
                            double_clicked_row = Some((entry.path.clone(), entry.is_dir));
                            row_interacted = true;
                        }
                        if row_resp.secondary_clicked() {
                            right_clicked_row = Some(vis_pos);
                            row_interacted = true;
                        }

                        let entry_snap = entry.clone();
                        let sel_paths = if self.selected_paths.contains(&entry_snap.path) {
                            self.selected_paths_ordered()
                        } else {
                            vec![entry_snap.path.clone()]
                        };
                        let row_resp = if let Some(tip) = hovered_tooltip {
                            row_resp.on_hover_text(tip)
                        } else {
                            row_resp
                        };
                        row_resp.context_menu(|ui| {
                            if let Some(act) = render_row_context_menu(
                                ui,
                                &entry_snap,
                                &sel_paths,
                                has_clip,
                                &cur_dir,
                            ) {
                                pending_action = Some(act);
                            }
                        });
                    }
                });

            if let Some(target) = hovered_drop {
                self.hovered_drop_target = Some(target);
            }
            if let Some((vis_pos, path, pos)) = pending_drag_start {
                if self.drag_move.is_none() && self.pending_drag_move.is_none() {
                    self.pending_drag_move = Some(PendingDragMove {
                        start_pos: pos,
                        anchor_vis_pos: vis_pos,
                        anchor_path: path,
                    });
                }
            }

            let suppress_bg_click = self.handle_pane_marquee(
                ui,
                &bg_resp,
                scroll_out.inner_rect,
                &visible_item_rects,
                row_interacted,
                &palette,
            );

            if bg_resp.clicked() && !row_interacted && !suppress_bg_click {
                self.selected_paths.clear();
                self.primary_selected = None;
                self.selection_anchor = None;
            }
            bg_resp.context_menu(|ui| {
                if let Some(act) = render_empty_context_menu(ui, has_clip, &cur_dir, show_hidden) {
                    pending_action = Some(act);
                }
            });

            if let Some(guide_x) = dragging_guide_x {
                let body_rect = scroll_out.inner_rect;
                if guide_x >= body_rect.left() && guide_x <= body_rect.right() {
                    ui.painter().line_segment(
                        [
                            egui::pos2(guide_x, body_rect.top()),
                            egui::pos2(guide_x, body_rect.bottom()),
                        ],
                        Stroke::new(1.0_f32, palette.selection_bg),
                    );
                }
            }

            let new_scroll_x = scroll_out.state.offset.x;
            if (new_scroll_x - self.table_scroll_x).abs() > 0.1 {
                self.table_scroll_x = new_scroll_x;
                ui.ctx().request_repaint();
            }

            if let Some(col_idx) = auto_fit_col {
                self.auto_fit_column(ui, col_idx, &visible_range, &palette);
            }

            if more_probes_needed {
                ui.ctx().request_repaint();
            }

            if let Some((vis_pos, mods)) = clicked_row {
                if self.drag_move.is_none() {
                    self.handle_row_click(vis_pos, mods);
                }
            }
            if let Some(vis_pos) = right_clicked_row {
                if let Some(&ei) = self.visible_indices.get(vis_pos) {
                    let p = &self.all_entries[ei].path;
                    if !self.selected_paths.contains(p) {
                        self.select_single(vis_pos);
                    }
                }
            }
            if let Some((path, is_dir)) = double_clicked_row {
                self.open_path_or_dir(&path, is_dir, ctx);
            }
            if let Some(action) = pending_action {
                self.execute_context_action(action, ctx);
            }
        });

        if save_needed {
            self.save_prefs(ctx);
        }
    }

    fn auto_fit_column(
        &mut self,
        ui: &Ui,
        col_idx: usize,
        visible_range: &std::ops::Range<usize>,
        palette: &RetroPalette,
    ) {
        let (col, label) = SortColumn::ALL[col_idx];
        let hdr_text = if self.sort_col == col {
            let arrow = if self.sort_asc { " ^" } else { " v" };
            format!("{label}{arrow}")
        } else {
            label.to_string()
        };
        let small_font = egui::TextStyle::Small.resolve(ui.style());
        let body_font = egui::TextStyle::Body.resolve(ui.style());
        let hdr_w = ui
            .painter()
            .layout_no_wrap(hdr_text, small_font, palette.text_primary)
            .size()
            .x;

        let sample_range = if visible_range.is_empty() {
            0..self.visible_indices.len().min(200)
        } else {
            visible_range.clone()
        };

        let cell_widths: Vec<f32> = sample_range
            .filter_map(|vp| self.visible_indices.get(vp).copied())
            .filter_map(|ei| self.all_entries.get(ei))
            .map(|entry| {
                let s = match col_idx {
                    0 => entry.name.clone(),
                    1 => format_type_cell(entry),
                    2 => entry.kind_label().to_string(),
                    3 => {
                        if entry.is_dir {
                            String::new()
                        } else {
                            format_size(entry.size)
                        }
                    }
                    4 => format_timestamp(entry.modified_secs),
                    5 => format_media_cell(entry),
                    _ => String::new(),
                };
                let extra = if col_idx == 0 { 20.0 } else { 0.0 };
                ui.painter()
                    .layout_no_wrap(s, body_font.clone(), palette.text_primary)
                    .size()
                    .x
                    + extra
            })
            .collect();

        self.col_widths[col_idx] =
            compute_auto_fit_width(hdr_w, cell_widths, 18.0, AUTO_FIT_CAP);
    }

    fn render_icons_view(
        &mut self,
        ui: &mut Ui,
        ctx: &mut ServiceContext,
        outer_h: f32,
        outer_w: f32,
    ) {
        let palette = active_palette(ui.ctx());
        let inner_h = (outer_h - 8.0).max(48.0);
        let inner_w = (outer_w - 8.0).max(160.0);

        bevel_frame_sunken(ui, |ui| {
            ui.set_min_size(egui::vec2(inner_w, inner_h));
            ui.set_max_size(egui::vec2(inner_w, inner_h));

            let tile_w = 104.0;
            let tile_h = 82.0;
            let gap = 6.0;
            let cols_per_row = ((inner_w - 16.0) / (tile_w + gap)).floor().max(1.0) as usize;
            let num_rows = self.visible_indices.len().div_ceil(cols_per_row);

            let mut clicked_row: Option<(usize, egui::Modifiers)> = None;
            let mut double_clicked_row: Option<(PathBuf, bool)> = None;
            let mut right_clicked_row: Option<usize> = None;
            let mut pending_drag_start: Option<(usize, PathBuf, egui::Pos2)> = None;
            let mut hovered_drop: Option<PathBuf> = None;
            let mut visible_item_rects: Vec<(usize, Rect)> = Vec::new();
            let mut pending_action: Option<ContextAction> = None;
            let has_clip = self.clipboard.is_some();
            let cur_dir = self.current_dir.clone();
            let show_hidden = self.show_hidden;
            let drag_sources = if self.active_modal.is_none() {
                self.drag_move.as_ref().map(|d| d.sources.clone())
            } else {
                None
            };
            let suppress_tooltips = self.drag_move.is_some() || self.marquee.is_some();
            let bg_rect = Rect::from_min_size(ui.cursor().min, egui::vec2(inner_w, inner_h));
            let bg_resp = ui.interact(
                bg_rect,
                ui.id().with("explorer_icons_empty_bg"),
                Sense::click_and_drag(),
            );
            let mut row_interacted = false;

            let scroll_out = egui::ScrollArea::vertical()
                .id_salt("explorer_icons_scroll")
                .drag_to_scroll(false)
                .auto_shrink([false, false])
                .show_rows(ui, tile_h + gap, num_rows, |ui, row_range| {
                    let small_font = egui::TextStyle::Small.resolve(ui.style());

                    for grid_row in row_range {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            let start_pos = grid_row * cols_per_row;
                            let end_pos = (start_pos + cols_per_row).min(self.visible_indices.len());

                            for vis_pos in start_pos..end_pos {
                                let entry_idx = self.visible_indices[vis_pos];
                                let entry = &self.all_entries[entry_idx];
                                let is_selected = self.selected_paths.contains(&entry.path);
                                let is_cut = self
                                    .clipboard
                                    .as_ref()
                                    .map(|c| {
                                        c.op == ClipboardOp::Cut && c.paths.contains(&entry.path)
                                    })
                                    .unwrap_or(false);

                                let (tile_rect, tile_resp) = ui.allocate_exact_size(
                                    egui::vec2(tile_w, tile_h),
                                    Sense::click_and_drag(),
                                );
                                visible_item_rects.push((vis_pos, tile_rect));

                                let is_drop_hover = entry.is_dir
                                    && drag_sources.as_ref().is_some_and(|sources| {
                                        pointer_over_clipped(ui, tile_rect)
                                            && can_drop_into(sources, &entry.path)
                                    });
                                if is_drop_hover {
                                    hovered_drop = Some(entry.path.clone());
                                }

                                if ui.is_rect_visible(tile_rect) {
                                    let bg = if is_drop_hover || is_selected {
                                        palette.selection_bg
                                    } else if tile_resp.hovered() && !suppress_tooltips {
                                        palette.panel_bg_alt
                                    } else {
                                        palette.surface_bg
                                    };
                                    let fg = if is_drop_hover || is_selected {
                                        palette.selection_text
                                    } else if is_cut || entry.is_hidden {
                                        palette.text_muted
                                    } else {
                                        palette.text_primary
                                    };

                                    ui.painter().rect_filled(tile_rect, CornerRadius::ZERO, bg);
                                    if is_drop_hover {
                                        draw_drop_target_outline(ui.painter(), tile_rect, &palette);
                                    } else if is_selected {
                                        ui.painter().rect_stroke(
                                            tile_rect,
                                            CornerRadius::ZERO,
                                            Stroke::new(1.0_f32, palette.bevel_dark),
                                            egui::StrokeKind::Inside,
                                        );
                                    }

                                    let icon_rect = Rect::from_center_size(
                                        egui::pos2(tile_rect.center().x, tile_rect.top() + 24.0),
                                        egui::vec2(32.0, 32.0),
                                    );
                                    draw_entry_badge(ui.painter(), icon_rect, entry, &palette);

                                    // Extension / type tag overlay on tile
                                    let tag = if entry.is_dir {
                                        "DIR".to_string()
                                    } else if !entry.ext.is_empty() {
                                        entry.ext.to_ascii_uppercase().chars().take(5).collect()
                                    } else {
                                        "FILE".to_string()
                                    };
                                    ui.painter().text(
                                        egui::pos2(tile_rect.center().x, tile_rect.top() + 45.0),
                                        egui::Align2::CENTER_CENTER,
                                        tag,
                                        egui::FontId::monospace(9.5),
                                        if is_drop_hover || is_selected {
                                            palette.selection_text
                                        } else {
                                            palette.text_muted
                                        },
                                    );

                                    // Clipped filename centered at bottom
                                    let label_rect = Rect::from_min_max(
                                        egui::pos2(tile_rect.left() + 4.0, tile_rect.top() + 54.0),
                                        egui::pos2(tile_rect.right() - 4.0, tile_rect.bottom() - 3.0),
                                    );
                                    let galley = ui.painter().layout_no_wrap(
                                        entry.name.clone(),
                                        small_font.clone(),
                                        fg,
                                    );
                                    let tx = if galley.size().x < label_rect.width() {
                                        label_rect.center().x - galley.size().x * 0.5
                                    } else {
                                        label_rect.left()
                                    };
                                    let clipped = ui.painter().with_clip_rect(label_rect);
                                    clipped.galley(
                                        egui::pos2(tx, label_rect.top() + 2.0),
                                        galley,
                                        fg,
                                    );
                                }

                                if tile_resp.drag_started_by(egui::PointerButton::Primary) {
                                    if let Some(pos) = ui.input(|i| {
                                        i.pointer.press_origin().or(i.pointer.latest_pos())
                                    }) {
                                        pending_drag_start =
                                            Some((vis_pos, entry.path.clone(), pos));
                                    }
                                    row_interacted = true;
                                }
                                if tile_resp.clicked() {
                                    clicked_row = Some((vis_pos, ui.input(|i| i.modifiers)));
                                    row_interacted = true;
                                }
                                if tile_resp.double_clicked() {
                                    double_clicked_row = Some((entry.path.clone(), entry.is_dir));
                                    row_interacted = true;
                                }
                                if tile_resp.secondary_clicked() {
                                    right_clicked_row = Some(vis_pos);
                                    row_interacted = true;
                                }

                                let entry_snap = entry.clone();
                                let sel_paths = if self.selected_paths.contains(&entry_snap.path) {
                                    self.selected_paths_ordered()
                                } else {
                                    vec![entry_snap.path.clone()]
                                };
                                let tile_resp = if suppress_tooltips {
                                    tile_resp
                                } else {
                                    let tip = if entry_snap.is_dir {
                                        format!("{}\nFolder", entry_snap.name)
                                    } else {
                                        format!(
                                            "{}\n{} | {}",
                                            entry_snap.name,
                                            entry_snap.kind_label(),
                                            format_size(entry_snap.size)
                                        )
                                    };
                                    tile_resp.on_hover_text(tip)
                                };
                                tile_resp.context_menu(|ui| {
                                    if let Some(act) = render_row_context_menu(
                                        ui,
                                        &entry_snap,
                                        &sel_paths,
                                        has_clip,
                                        &cur_dir,
                                    ) {
                                        pending_action = Some(act);
                                    }
                                });
                            }
                        });
                        ui.add_space(gap);
                    }
                });

            if let Some(target) = hovered_drop {
                self.hovered_drop_target = Some(target);
            }
            if let Some((vis_pos, path, pos)) = pending_drag_start {
                if self.drag_move.is_none() && self.pending_drag_move.is_none() {
                    self.pending_drag_move = Some(PendingDragMove {
                        start_pos: pos,
                        anchor_vis_pos: vis_pos,
                        anchor_path: path,
                    });
                }
            }

            let suppress_bg_click = self.handle_pane_marquee(
                ui,
                &bg_resp,
                scroll_out.inner_rect,
                &visible_item_rects,
                row_interacted,
                &palette,
            );

            if bg_resp.clicked() && !row_interacted && !suppress_bg_click {
                self.selected_paths.clear();
                self.primary_selected = None;
                self.selection_anchor = None;
            }
            bg_resp.context_menu(|ui| {
                if let Some(act) = render_empty_context_menu(ui, has_clip, &cur_dir, show_hidden) {
                    pending_action = Some(act);
                }
            });

            if let Some((vis_pos, mods)) = clicked_row {
                if self.drag_move.is_none() {
                    self.handle_row_click(vis_pos, mods);
                }
            }
            if let Some(vis_pos) = right_clicked_row {
                if let Some(&ei) = self.visible_indices.get(vis_pos) {
                    let p = &self.all_entries[ei].path;
                    if !self.selected_paths.contains(p) {
                        self.select_single(vis_pos);
                    }
                }
            }
            if let Some((path, is_dir)) = double_clicked_row {
                self.open_path_or_dir(&path, is_dir, ctx);
            }
            if let Some(action) = pending_action {
                self.execute_context_action(action, ctx);
            }
        });
    }

    fn handle_pane_marquee(
        &mut self,
        ui: &Ui,
        bg_resp: &egui::Response,
        inner_rect: Rect,
        item_rects: &[(usize, Rect)],
        row_interacted: bool,
        palette: &RetroPalette,
    ) -> bool {
        if bg_resp.drag_started_by(egui::PointerButton::Primary)
            && !row_interacted
            && self.pending_drag_move.is_none()
            && self.drag_move.is_none()
            && self.active_modal.is_none()
        {
            if let Some(pos) = ui.input(|i| i.pointer.press_origin().or(i.pointer.latest_pos())) {
                if inner_rect.contains(pos) {
                    let mods = ui.input(|i| i.modifiers);
                    let additive = mods.ctrl || mods.command || mods.shift;
                    self.marquee = Some(MarqueeState {
                        start_pos: pos,
                        current_pos: pos,
                        was_dragged: false,
                        additive,
                        initial_selection: if additive {
                            self.selected_paths.clone()
                        } else {
                            HashSet::new()
                        },
                    });
                }
            }
        }

        let Some(ref mut marquee) = self.marquee else {
            return false;
        };

        let mut suppress_bg_click = marquee.was_dragged;
        let still_down = ui.input(|i| i.pointer.primary_down());

        if still_down {
            if let Some(pos) = ui.input(|i| i.pointer.latest_pos().or(i.pointer.interact_pos())) {
                marquee.current_pos = inner_rect.clamp(pos);
            }
            if marquee.start_pos.distance(marquee.current_pos) > 4.0 {
                marquee.was_dragged = true;
                suppress_bg_click = true;
                let marquee_rect = Rect::from_two_pos(marquee.start_pos, marquee.current_pos);

                let mut next_selected = marquee.initial_selection.clone();
                let mut first_hit_vis_pos: Option<usize> = None;
                let mut last_hit_path: Option<PathBuf> = None;
                for &(vis_pos, item_rect) in item_rects {
                    if marquee_rect.intersects(item_rect) {
                        if let Some(&ei) = self.visible_indices.get(vis_pos) {
                            let path = self.all_entries[ei].path.clone();
                            next_selected.insert(path.clone());
                            if first_hit_vis_pos.is_none() {
                                first_hit_vis_pos = Some(vis_pos);
                            }
                            last_hit_path = Some(path);
                        }
                    }
                }
                self.selected_paths = next_selected;
                if last_hit_path.is_some() {
                    self.primary_selected = last_hit_path;
                    if self.selection_anchor.is_none() {
                        self.selection_anchor = first_hit_vis_pos;
                    }
                } else if !marquee.additive {
                    self.primary_selected = None;
                    self.selection_anchor = None;
                }

                let painter = ui.painter().with_clip_rect(inner_rect);
                let fill = Color32::from_rgba_unmultiplied(
                    palette.selection_bg.r(),
                    palette.selection_bg.g(),
                    palette.selection_bg.b(),
                    45,
                );
                painter.rect_filled(marquee_rect, CornerRadius::ZERO, fill);
                painter.rect_stroke(
                    marquee_rect,
                    CornerRadius::ZERO,
                    Stroke::new(1.0_f32, palette.selection_bg),
                    egui::StrokeKind::Inside,
                );
            }
        } else {
            self.marquee = None;
        }

        suppress_bg_click
    }

    fn render_drag_ghost_badge(&self, ui: &Ui, drag: &ActiveDragMove) {
        let Some(pos) = ui.input(|i| i.pointer.latest_pos().or(i.pointer.interact_pos())) else {
            return;
        };
        let verb = if drag.is_copy { "Copy" } else { "Move" };
        let count = drag.sources.len();
        let text = if let Some(ref target) = self.hovered_drop_target {
            format!("{verb} {count} item(s) -> {}", target_display_name(target))
        } else {
            format!("{verb} {count} item(s)")
        };
        let palette = active_palette(ui.ctx());
        let border_col = if self.hovered_drop_target.is_some() {
            palette.selection_bg
        } else {
            palette.bevel_dark
        };

        egui::Area::new(ui.id().with("explorer_drag_ghost_badge"))
            .order(egui::Order::Tooltip)
            .interactable(false)
            .fixed_pos(pos + egui::vec2(14.0, 16.0))
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(palette.panel_bg)
                    .stroke(Stroke::new(1.5_f32, border_col))
                    .inner_margin(egui::Margin::symmetric(6, 3))
                    .corner_radius(CornerRadius::ZERO)
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(text)
                                .small()
                                .strong()
                                .color(palette.text_primary),
                        );
                    });
            });
    }

    fn render_preview_pane(
        &mut self,
        ui: &mut Ui,
        ctx: &mut ServiceContext,
        outer_h: f32,
        outer_w: f32,
        max_preview_h: f32,
    ) {
        let palette = active_palette(ui.ctx());
        let mut save_needed = false;

        // Adjustable top horizontal splitter
        let (split_rect, split_resp) =
            ui.allocate_exact_size(egui::vec2(outer_w, 6.0), Sense::click_and_drag());
        if ui.is_rect_visible(split_rect) {
            let bg = if split_resp.hovered() || split_resp.dragged() {
                palette.panel_bg_alt
            } else {
                palette.panel_bg
            };
            ui.painter().rect_filled(split_rect, CornerRadius::ZERO, bg);
            let cy = split_rect.center().y;
            ui.painter().line_segment(
                [
                    egui::pos2(split_rect.left(), cy - 1.0),
                    egui::pos2(split_rect.right(), cy - 1.0),
                ],
                Stroke::new(1.0_f32, palette.bevel_light),
            );
            ui.painter().line_segment(
                [
                    egui::pos2(split_rect.left(), cy + 1.0),
                    egui::pos2(split_rect.right(), cy + 1.0),
                ],
                Stroke::new(1.0_f32, palette.bevel_shadow),
            );
            let cx = split_rect.center().x;
            for dx in [-10.0_f32, 0.0, 10.0] {
                ui.painter().rect_filled(
                    Rect::from_center_size(egui::pos2(cx + dx, cy), egui::vec2(3.0, 2.0)),
                    CornerRadius::ZERO,
                    palette.bevel_dark,
                );
            }
        }
        if split_resp.hovered() || split_resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        if split_resp.dragged() {
            self.preview_height = (self.preview_height - split_resp.drag_delta().y)
                .clamp(PREVIEW_MIN_HEIGHT, max_preview_h.max(PREVIEW_MIN_HEIGHT));
        }
        if split_resp.double_clicked() {
            self.preview_height =
                DEFAULT_PREVIEW_HEIGHT.clamp(PREVIEW_MIN_HEIGHT, max_preview_h.max(PREVIEW_MIN_HEIGHT));
            save_needed = true;
        }
        if split_resp.drag_stopped() {
            save_needed = true;
        }

        // Probe active media preview item on demand
        if let Some(ref primary) = self.primary_selected {
            if let Some(entry) = self.all_entries.iter_mut().find(|e| &e.path == primary) {
                if entry.can_probe_media() && !entry.dims_probed {
                    entry.dims = media_probe::probe_dimensions_with_ext(&entry.path, &entry.ext);
                    entry.dims_probed = true;
                }
            }
        }

        self.preview.poll(ui.ctx());
        let primary_snap = self.primary_entry().cloned();
        self.preview.ensure_loaded(primary_snap.as_ref(), ui.ctx());

        let inner_h = (outer_h - 6.0 - 8.0).max(40.0);
        let inner_w = (outer_w - 8.0).max(160.0);

        bevel_frame_sunken(ui, |ui| {
            ui.set_min_size(egui::vec2(inner_w, inner_h));
            ui.set_max_size(egui::vec2(inner_w, inner_h));

            if let Some(ref entry) = primary_snap {
                render_preview_details(ui, entry, &self.preview, palette.text_muted);
            } else {
                ui.label(
                    RichText::new(
                        "Select a file or folder to inspect properties, text snippets, thumbnails, or media info.",
                    )
                    .color(palette.text_muted),
                );
            }
        });

        if save_needed {
            self.save_prefs(ctx);
        }
    }

    fn render_modals(&mut self, ui: &Ui, ctx: &mut ServiceContext) {
        let Some(mut modal) = self.active_modal.take() else {
            return;
        };

        let mut keep_open = true;
        let mut refresh_needed = false;
        let mut select_after: Option<PathBuf> = None;

        let base_id = ui.id();
        match &mut modal {
            ActiveModal::NewFolder {
                name,
                error,
                focus_pending,
            } => {
                egui::Window::new("New Folder")
                    .id(base_id.with("explorer_new_folder_dlg"))
                    .collapsible(false)
                    .resizable(false)
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                    .show(ui.ctx(), |ui| {
                        ui.set_min_width(300.0);
                        ui.label("Enter new folder name:");
                        let resp = ui.add(
                            egui::TextEdit::singleline(name).desired_width(280.0),
                        );
                        if *focus_pending {
                            resp.request_focus();
                            *focus_pending = false;
                        }
                        if let Some(err) = error {
                            ui.label(RichText::new(err.as_str()).color(Color32::from_rgb(180, 20, 20)));
                        }
                        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if classic_button(ui, "Create").clicked() || enter {
                                match create_new_folder(&self.current_dir, name) {
                                    Ok(created) => {
                                        ctx.notify_info(format!("Created folder '{}'", name.trim()));
                                        select_after = Some(created);
                                        refresh_needed = true;
                                        keep_open = false;
                                    }
                                    Err(e) => *error = Some(e),
                                }
                            }
                            if classic_button(ui, "Cancel").clicked() || esc {
                                keep_open = false;
                            }
                        });
                    });
            }
            ActiveModal::Rename {
                target,
                new_name,
                error,
                focus_pending,
            } => {
                egui::Window::new("Rename")
                    .id(base_id.with("explorer_rename_dlg"))
                    .collapsible(false)
                    .resizable(false)
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                    .show(ui.ctx(), |ui| {
                        ui.set_min_width(320.0);
                        ui.label(format!(
                            "Rename '{}':",
                            target.file_name().and_then(|n| n.to_str()).unwrap_or_default()
                        ));
                        let resp = ui.add(
                            egui::TextEdit::singleline(new_name).desired_width(300.0),
                        );
                        if *focus_pending {
                            resp.request_focus();
                            *focus_pending = false;
                        }
                        if let Some(err) = error {
                            ui.label(RichText::new(err.as_str()).color(Color32::from_rgb(180, 20, 20)));
                        }
                        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if classic_button(ui, "Rename").clicked() || enter {
                                match rename_entry(target, new_name) {
                                    Ok(renamed) => {
                                        self.preview.invalidate_path(target);
                                        ctx.notify_info(format!("Renamed to '{}'", new_name.trim()));
                                        select_after = Some(renamed);
                                        refresh_needed = true;
                                        keep_open = false;
                                    }
                                    Err(e) => *error = Some(e),
                                }
                            }
                            if classic_button(ui, "Cancel").clicked() || esc {
                                keep_open = false;
                            }
                        });
                    });
            }
            ActiveModal::DeleteConfirm { targets } => {
                egui::Window::new("Confirm Delete")
                    .id(base_id.with("explorer_delete_dlg"))
                    .collapsible(false)
                    .resizable(false)
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                    .show(ui.ctx(), |ui| {
                        ui.set_min_width(340.0);
                        if targets.len() == 1 {
                            let name = targets[0]
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or_default();
                            ui.label(format!("Permanently delete '{name}'?"));
                        } else {
                            ui.label(format!(
                                "Permanently delete {} selected items?",
                                targets.len()
                            ));
                        }
                        ui.label(
                            RichText::new("This action cannot be undone.")
                                .small()
                                .color(Color32::from_rgb(180, 20, 20)),
                        );
                        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if classic_button(ui, "Delete").clicked() {
                                let mut deleted = 0usize;
                                let mut first_err: Option<String> = None;
                                for p in targets.iter() {
                                    self.preview.invalidate_path(p);
                                    match delete_entry(p) {
                                        Ok(()) => deleted += 1,
                                        Err(e) => {
                                            if first_err.is_none() {
                                                first_err = Some(e);
                                            }
                                        }
                                    }
                                }
                                if let Some(err) = first_err {
                                    ctx.notify_error(err);
                                } else {
                                    ctx.notify_info(format!("Deleted {deleted} item(s)"));
                                }
                                refresh_needed = true;
                                keep_open = false;
                            }
                            if classic_button(ui, "Cancel").clicked() || esc {
                                keep_open = false;
                            }
                        });
                    });
            }
        }

        if keep_open {
            self.active_modal = Some(modal);
        }
        if refresh_needed {
            self.refresh(ctx);
            if select_after.is_some() {
                self.pending_select_path = select_after;
            }
        }
    }

    fn render_status_bar(&self, ui: &mut Ui) {
        let vis_count = self.visible_indices.len();
        let total_count = self.all_entries.len();
        let items_text = if vis_count == total_count {
            format!("{total_count} items")
        } else {
            format!("{vis_count} of {total_count} items")
        };

        let sel_count = self.selected_paths.len();
        let sel_bytes: u64 = self
            .visible_indices
            .iter()
            .map(|&i| &self.all_entries[i])
            .filter(|e| !e.is_dir && self.selected_paths.contains(&e.path))
            .map(|e| e.size)
            .sum();
        let total_bytes: u64 = self
            .visible_indices
            .iter()
            .map(|&i| &self.all_entries[i])
            .filter(|e| !e.is_dir)
            .map(|e| e.size)
            .sum();

        let sel_text = if sel_count > 0 {
            format!("{sel_count} selected | {}", format_size(sel_bytes))
        } else {
            format!("0 selected | {}", format_size(total_bytes))
        };

        let status_mid = if self.load_handle.is_some() {
            "Loading...".to_string()
        } else if let Some(ref clip) = self.clipboard {
            let op_s = if clip.op == ClipboardOp::Cut {
                "Cut"
            } else {
                "Copy"
            };
            format!("{op_s}: {} item(s)", clip.paths.len())
        } else {
            self.status_note.clone()
        };

        let path_text = self.current_dir.to_string_lossy().into_owned();

        classic_status_bar(ui, |ui| {
            classic_status_pane(ui, &items_text, 108.0);
            classic_status_pane(ui, &sel_text, 165.0);
            classic_status_pane(ui, &status_mid, 100.0);
            let rem = (ui.available_width() - 4.0).max(80.0);
            classic_status_pane(ui, &path_text, rem);
        });
    }
}

impl OctoModule for ExplorerModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "explorer",
            name: "OctoKing Explorer",
            description: "Classic dual-pane file explorer with tree navigation and quick preview.",
            category: ModuleCategory::SystemTools,
            icon: IconId::Explorer,
            default_size: [980.0, 660.0],
            supported_extensions: &[],
        }
    }

    fn on_init(&mut self, ctx: &mut ServiceContext) {
        self.ensure_initialized(ctx);
    }

    fn on_open_file(&mut self, path: &Path, ctx: &mut ServiceContext) -> Result<(), String> {
        self.ensure_initialized(ctx);
        if path.is_dir() {
            self.navigate_to(path.to_path_buf(), true, ctx);
            Ok(())
        } else if path.is_file() {
            if let Some(parent) = path.parent() {
                self.navigate_to(parent.to_path_buf(), true, ctx);
                self.pending_select_path = Some(path.to_path_buf());
            }
            Ok(())
        } else {
            Err(format!("Path does not exist: {}", path.display()))
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        self.ensure_initialized(ctx);
        self.poll_loader(ctx);
        self.update_drag_and_marquee_pre_render(ui);
        self.handle_shortcuts(ui, ctx);

        self.render_menu_bar(ui, ctx);
        ui.add_space(2.0);
        self.render_toolbars(ui, ctx);
        ui.add_space(2.0);

        let status_reserve = 34.0;
        let body_avail_h = (ui.available_height() - status_reserve).max(120.0);
        let body_avail_w = ui.available_width().max(320.0);
        let palette = active_palette(ui.ctx());
        let mut save_sidebar = false;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;

            // Left Sidebar
            let max_sb = (body_avail_w - 220.0).clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH);
            self.sidebar_width = self.sidebar_width.clamp(SIDEBAR_MIN_WIDTH, max_sb);
            ui.allocate_ui_with_layout(
                egui::vec2(self.sidebar_width, body_avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    self.render_sidebar(ui, ctx, body_avail_h);
                },
            );

            // Draggable Vertical Splitter
            let (vsplit_rect, vsplit_resp) =
                ui.allocate_exact_size(egui::vec2(6.0, body_avail_h), Sense::click_and_drag());
            if ui.is_rect_visible(vsplit_rect) {
                let bg = if vsplit_resp.hovered() || vsplit_resp.dragged() {
                    palette.panel_bg_alt
                } else {
                    palette.panel_bg
                };
                ui.painter().rect_filled(vsplit_rect, CornerRadius::ZERO, bg);
                let cx = vsplit_rect.center().x;
                ui.painter().line_segment(
                    [
                        egui::pos2(cx - 1.0, vsplit_rect.top()),
                        egui::pos2(cx - 1.0, vsplit_rect.bottom()),
                    ],
                    Stroke::new(1.0_f32, palette.bevel_light),
                );
                ui.painter().line_segment(
                    [
                        egui::pos2(cx + 1.0, vsplit_rect.top()),
                        egui::pos2(cx + 1.0, vsplit_rect.bottom()),
                    ],
                    Stroke::new(1.0_f32, palette.bevel_shadow),
                );
            }
            if vsplit_resp.hovered() || vsplit_resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if vsplit_resp.dragged() {
                self.sidebar_width = (self.sidebar_width + vsplit_resp.drag_delta().x)
                    .clamp(SIDEBAR_MIN_WIDTH, max_sb);
            }
            if vsplit_resp.double_clicked() {
                self.sidebar_width = DEFAULT_SIDEBAR_WIDTH.clamp(SIDEBAR_MIN_WIDTH, max_sb);
                save_sidebar = true;
            }
            if vsplit_resp.drag_stopped() {
                save_sidebar = true;
            }

            // Right Content + Optional Preview
            let right_w = (body_avail_w - self.sidebar_width - 6.0).max(160.0);
            ui.allocate_ui_with_layout(
                egui::vec2(right_w, body_avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if self.preview_open {
                        let splitter_h = 8.0;
                        let min_content_h = 90.0_f32.min(body_avail_h * 0.45);
                        let max_preview_h =
                            (body_avail_h - splitter_h - min_content_h).max(PREVIEW_MIN_HEIGHT);
                        let preview_h = self
                            .preview_height
                            .clamp(PREVIEW_MIN_HEIGHT.min(max_preview_h), max_preview_h);
                        let content_h = (body_avail_h - splitter_h - preview_h).max(min_content_h);

                        match self.view_mode {
                            ViewMode::Details => {
                                self.render_details_view(ui, ctx, content_h, right_w);
                            }
                            ViewMode::Icons => {
                                self.render_icons_view(ui, ctx, content_h, right_w);
                            }
                        }
                        ui.add_space(2.0);
                        self.render_preview_pane(
                            ui,
                            ctx,
                            preview_h + 6.0,
                            right_w,
                            max_preview_h,
                        );
                    } else {
                        match self.view_mode {
                            ViewMode::Details => {
                                self.render_details_view(ui, ctx, body_avail_h, right_w);
                            }
                            ViewMode::Icons => {
                                self.render_icons_view(ui, ctx, body_avail_h, right_w);
                            }
                        }
                    }
                },
            );
        });

        if save_sidebar {
            self.save_prefs(ctx);
        }

        ui.add_space(2.0);
        self.render_status_bar(ui);
        self.render_modals(ui, ctx);

        if let Some(drag) = self.drag_move.take() {
            let released =
                ui.input(|i| i.pointer.primary_released() || !i.pointer.primary_down());
            if released {
                if let Some(target_dir) = self.hovered_drop_target.take() {
                    self.perform_drop_transfer(&drag.sources, drag.is_copy, &target_dir, ctx);
                }
            } else {
                self.render_drag_ghost_badge(ui, &drag);
                self.drag_move = Some(drag);
                ui.ctx().request_repaint();
            }
        }

        if self.pending_drag_move.is_some() || self.marquee.is_some() {
            ui.ctx().request_repaint();
        }
    }

    fn on_shutdown(&mut self) {
        self.stop_loader();
    }
}

fn pointer_over_clipped(ui: &Ui, rect: Rect) -> bool {
    let hit = ui.clip_rect().intersect(rect);
    if !hit.is_positive() {
        return false;
    }
    ui.input(|i| i.pointer.latest_pos().or(i.pointer.interact_pos()))
        .is_some_and(|pos| hit.contains(pos))
}

fn target_display_name(target: &Path) -> String {
    target
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| target.to_string_lossy().into_owned())
}

fn draw_drop_target_outline(painter: &egui::Painter, rect: Rect, palette: &RetroPalette) {
    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(1.5_f32, palette.bevel_light),
        egui::StrokeKind::Inside,
    );
}

fn draw_drop_target_highlight(painter: &egui::Painter, rect: Rect, palette: &RetroPalette) {
    let fill = Color32::from_rgba_unmultiplied(
        palette.selection_bg.r(),
        palette.selection_bg.g(),
        palette.selection_bg.b(),
        70,
    );
    painter.rect_filled(rect, CornerRadius::ZERO, fill);
    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(1.5_f32, palette.selection_bg),
        egui::StrokeKind::Inside,
    );
}

fn sidebar_nav_row(
    ui: &mut Ui,
    label: &str,
    active: bool,
    palette: &RetroPalette,
    is_folder: bool,
    drop_candidate: Option<(&Path, Option<&[PathBuf]>)>,
) -> (egui::Response, bool) {
    let desired = egui::vec2(ui.available_width().max(60.0), 19.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let drop_hover = match drop_candidate {
        Some((target_path, Some(sources))) => {
            pointer_over_clipped(ui, rect) && can_drop_into(sources, target_path)
        }
        _ => false,
    };
    if ui.is_rect_visible(rect) {
        let bg = if drop_hover || active {
            palette.selection_bg
        } else if resp.hovered() && drop_candidate.is_none_or(|(_, s)| s.is_none()) {
            palette.panel_bg_alt
        } else {
            Color32::TRANSPARENT
        };
        let fg = if drop_hover || active {
            palette.selection_text
        } else {
            palette.text_primary
        };
        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, CornerRadius::ZERO, bg);
        }
        if drop_hover {
            draw_drop_target_outline(ui.painter(), rect, palette);
        }

        let icon_rect = Rect::from_min_size(
            egui::pos2(rect.left() + 4.0, rect.top() + 3.0),
            egui::vec2(12.0, 12.0),
        );
        if is_folder {
            draw_mini_folder(ui.painter(), icon_rect, palette);
        }

        let text_rect = Rect::from_min_max(
            egui::pos2(rect.left() + 20.0, rect.top()),
            egui::pos2(rect.right() - 4.0, rect.bottom()),
        );
        let font = egui::TextStyle::Small.resolve(ui.style());
        draw_clipped_cell_text(ui, text_rect, label, font, fg, false);
    }
    (resp, drop_hover)
}

fn draw_mini_folder(painter: &egui::Painter, rect: Rect, palette: &RetroPalette) {
    let tab = Rect::from_min_size(
        rect.min,
        egui::vec2(rect.width() * 0.45, rect.height() * 0.25),
    );
    let body = Rect::from_min_max(
        egui::pos2(rect.left(), rect.top() + rect.height() * 0.22),
        rect.max,
    );
    painter.rect_filled(tab, CornerRadius::ZERO, Color32::from_rgb(230, 190, 60));
    painter.rect_filled(body, CornerRadius::ZERO, Color32::from_rgb(245, 210, 80));
    painter.rect_stroke(
        body,
        CornerRadius::ZERO,
        Stroke::new(1.0_f32, palette.bevel_dark),
        egui::StrokeKind::Inside,
    );
}

fn draw_entry_badge(
    painter: &egui::Painter,
    rect: Rect,
    entry: &ExplorerEntry,
    palette: &RetroPalette,
) {
    if entry.is_dir {
        draw_mini_folder(painter, rect, palette);
        return;
    }

    let fill = match entry.kind {
        FileKind::Images => Color32::from_rgb(70, 160, 215),
        FileKind::Videos => Color32::from_rgb(145, 90, 200),
        FileKind::Audio => Color32::from_rgb(60, 170, 100),
        FileKind::Docs | FileKind::AllDocuments => Color32::from_rgb(245, 245, 245),
        FileKind::Pdfs => Color32::from_rgb(210, 65, 65),
        FileKind::Spreadsheets => Color32::from_rgb(70, 145, 85),
        FileKind::Archives => Color32::from_rgb(215, 165, 55),
        FileKind::Code => Color32::from_rgb(80, 120, 185),
        FileKind::Executables => Color32::from_rgb(130, 135, 145),
        FileKind::All => Color32::from_rgb(220, 220, 220),
    };
    painter.rect_filled(rect, CornerRadius::ZERO, fill);
    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(1.0_f32, palette.bevel_dark),
        egui::StrokeKind::Inside,
    );

    // Inner retro detail line/accent
    let inner = rect.shrink(3.0);
    if inner.width() >= 4.0 && inner.height() >= 4.0 {
        let accent = if entry.kind == FileKind::Docs || entry.kind == FileKind::All {
            palette.bevel_shadow
        } else {
            Color32::WHITE
        };
        painter.line_segment(
            [
                egui::pos2(inner.left(), inner.center().y),
                egui::pos2(inner.right(), inner.center().y),
            ],
            Stroke::new(1.0_f32, accent),
        );
    }
}

fn draw_clipped_cell_text(
    ui: &Ui,
    cell_rect: Rect,
    text: &str,
    font: egui::FontId,
    color: Color32,
    right_align: bool,
) -> f32 {
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, color);
    let text_w = galley.size().x;
    let x = if right_align && text_w < cell_rect.width() {
        cell_rect.right() - text_w
    } else {
        cell_rect.left()
    };
    let y = cell_rect.center().y - galley.size().y * 0.5;
    let clipped = ui.painter().with_clip_rect(cell_rect);
    clipped.galley(egui::pos2(x, y), galley, color);
    text_w
}

fn render_row_context_menu(
    ui: &mut Ui,
    entry: &ExplorerEntry,
    selected_paths: &[PathBuf],
    has_clip: bool,
    current_dir: &Path,
) -> Option<ContextAction> {
    let mut action = None;

    if ui.button("Open").clicked() {
        ui.close_menu();
        action = Some(ContextAction::Open(entry.path.clone(), entry.is_dir));
    }

    if !entry.is_dir {
        if is_notepad_editable(&entry.ext)
            && ui.button("Open in OctoKing Notepad").clicked()
        {
            ui.close_menu();
            action = Some(ContextAction::OpenModule {
                module_id: "notepad",
                path: entry.path.clone(),
            });
        }
        if is_paint_editable(&entry.ext) && ui.button("Open in OctoKing Paint").clicked() {
            ui.close_menu();
            action = Some(ContextAction::OpenModule {
                module_id: "paint",
                path: entry.path.clone(),
            });
        }
        if is_image_viewer_supported(&entry.ext)
            && ui.button("Open in OctoKing Image Viewer").clicked()
        {
            ui.close_menu();
            action = Some(ContextAction::OpenModule {
                module_id: "image-viewer",
                path: entry.path.clone(),
            });
        }
        if is_sound_studio_supported(&entry.ext)
            && ui.button("Open in OctoKing Sound Studio").clicked()
        {
            ui.close_menu();
            action = Some(ContextAction::OpenModule {
                module_id: "sound",
                path: entry.path.clone(),
            });
        }
        if (is_sound_studio_supported(&entry.ext)
            || entry.kind == FileKind::Videos
            || entry.ext.eq_ignore_ascii_case("m3u")
            || entry.ext.eq_ignore_ascii_case("m3u8"))
            && ui.button("Open in OctoKing Media Player").clicked()
        {
            ui.close_menu();
            action = Some(ContextAction::OpenModule {
                module_id: "player",
                path: entry.path.clone(),
            });
        }
        if is_archive_supported(&entry.ext)
            && ui.button("Open in OctoKing Archive Manager").clicked()
        {
            ui.close_menu();
            action = Some(ContextAction::OpenModule {
                module_id: "archive",
                path: entry.path.clone(),
            });
        }
    }

    if ui.button("Open File Location").clicked() {
        ui.close_menu();
        action = Some(ContextAction::Reveal(entry.path.clone()));
    }

    let search_target = if entry.is_dir {
        entry.path.clone()
    } else {
        current_dir.to_path_buf()
    };
    if ui.button("Deep Search Here...").clicked() {
        ui.close_menu();
        action = Some(ContextAction::DeepSearch(search_target));
    }

    ui.separator();

    if ui.button("Cut").clicked() {
        ui.close_menu();
        action = Some(ContextAction::Cut(selected_paths.to_vec()));
    }
    if ui.button("Copy").clicked() {
        ui.close_menu();
        action = Some(ContextAction::Copy(selected_paths.to_vec()));
    }
    if ui
        .add_enabled(has_clip, egui::Button::new("Paste"))
        .clicked()
    {
        ui.close_menu();
        action = Some(ContextAction::Paste);
    }

    ui.separator();

    if ui.button("Rename...").clicked() {
        ui.close_menu();
        action = Some(ContextAction::Rename(entry.path.clone()));
    }
    if ui.button("Delete...").clicked() {
        ui.close_menu();
        action = Some(ContextAction::Delete(selected_paths.to_vec()));
    }

    ui.separator();

    if ui.button("Copy Full Path").clicked() {
        ui.close_menu();
        action = Some(ContextAction::CopyText(
            entry.path.to_string_lossy().into_owned(),
            "full path",
        ));
    }
    if ui.button("Copy Filename").clicked() {
        ui.close_menu();
        action = Some(ContextAction::CopyText(entry.name.clone(), "filename"));
    }

    action
}

fn render_empty_context_menu(
    ui: &mut Ui,
    has_clip: bool,
    current_dir: &Path,
    show_hidden: bool,
) -> Option<ContextAction> {
    let mut action = None;
    if ui
        .add_enabled(has_clip, egui::Button::new("Paste"))
        .clicked()
    {
        ui.close_menu();
        action = Some(ContextAction::Paste);
    }
    if ui.button("New Folder...").clicked() {
        ui.close_menu();
        action = Some(ContextAction::NewFolder);
    }
    if ui.button("Refresh").clicked() {
        ui.close_menu();
        action = Some(ContextAction::Refresh);
    }
    if ui.button("Deep Search Here...").clicked() {
        ui.close_menu();
        action = Some(ContextAction::DeepSearch(current_dir.to_path_buf()));
    }
    ui.separator();
    let hidden_label = if show_hidden {
        "Hide Hidden Files"
    } else {
        "Show Hidden Files"
    };
    if ui.button(hidden_label).clicked() {
        ui.close_menu();
        action = Some(ContextAction::ToggleHidden);
    }
    action
}


