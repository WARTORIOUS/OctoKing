pub mod filter;
pub mod indexer;
pub mod media_probe;
pub mod scanner;

#[cfg(test)]
mod tests;

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::TryRecvError;
use std::time::Instant;

use chrono::{Local, TimeZone};
use egui::{Color32, CornerRadius, Rect, RichText, Sense, Stroke, Ui};
use octoking_core::{
    IconId, ModuleCategory, ModuleCommand, ModuleMeta, OctoModule, ServiceContext,
};
use octoking_ui::{
    active_palette, bevel_frame_sunken, classic_button, classic_menu_bar, classic_status_bar,
    classic_status_pane, classic_toggle_button, classic_toolbar_strip, classic_vertical_separator,
};
use serde::{Deserialize, Serialize};

use crate::filter::{
    is_notepad_editable, is_paint_editable, FileKind, MediaOrientation, ModifiedRange,
    PatternMode, ResolutionTier, SearchQuery, SizeUnit,
};
use crate::indexer::{
    delete_index, index_file_path, load_index, query_index, start_build_index, FolderIndex,
    IndexBuildHandle, IndexMessage,
};
use crate::scanner::{start_scan, ScanHandle, ScanMessage, SearchResultItem};

const DEFAULT_COL_WIDTHS: [f32; 6] = [260.0, 74.0, 155.0, 82.0, 124.0, 320.0];
const COL_WIDTH_MIN: f32 = 48.0;
const COL_WIDTH_MAX: f32 = 1400.0;
const AUTO_FIT_CAP: f32 = 900.0;
const DEFAULT_DETAILS_PANE_HEIGHT: f32 = 148.0;
const DETAILS_PANE_MIN_HEIGHT: f32 = 72.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SortColumn {
    Name,
    Kind,
    Resolution,
    Size,
    Modified,
    Folder,
}

impl SortColumn {
    const ALL: [(SortColumn, &'static str); 6] = [
        (SortColumn::Name, "Name"),
        (SortColumn::Kind, "Kind"),
        (SortColumn::Resolution, "Resolution / Style"),
        (SortColumn::Size, "Size"),
        (SortColumn::Modified, "Modified"),
        (SortColumn::Folder, "Folder"),
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct SearchPrefs {
    last_folder: Option<String>,
    include_subfolders: Option<bool>,
    use_saved_index: Option<bool>,
    #[serde(default)]
    col_widths: Option<[f32; 6]>,
    #[serde(default)]
    details_open: Option<bool>,
    #[serde(default)]
    details_pane_height: Option<f32>,
}

struct QuickFolder {
    label: String,
    path: PathBuf,
}

pub struct SearchModule {
    // Search criteria
    pattern: String,
    pattern_mode: PatternMode,
    case_sensitive: bool,
    match_full_path: bool,
    look_in: String,
    include_subfolders: bool,
    extensions_raw: String,
    kind: FileKind,

    // Collapsible property filters
    property_filters_open: bool,
    orientation: MediaOrientation,
    resolution_tier: ResolutionTier,
    min_size_raw: String,
    max_size_raw: String,
    size_unit: SizeUnit,
    modified_range: ModifiedRange,

    // Indexing
    use_saved_index: bool,
    cached_index: Option<FolderIndex>,
    cached_index_key: Option<(String, bool)>,
    index_exists_on_disk: bool,
    index_build_handle: Option<IndexBuildHandle>,
    indexing_scanned: usize,
    indexing_elapsed_ms: u64,

    // Live scanning
    scan_handle: Option<ScanHandle>,
    scanned_files: usize,
    matched_files: usize,
    elapsed_ms: u64,
    last_scan_used_index: bool,
    status_note: String,

    // Results & sorting
    results: Vec<SearchResultItem>,
    selected_index: Option<usize>,
    sort_col: SortColumn,
    sort_asc: bool,
    col_widths: [f32; 6],
    table_scroll_x: f32,

    // Collapsible details pane
    details_open: bool,
    details_pane_height: f32,

    // Cached quick folders & preferences
    quick_folders: Vec<QuickFolder>,
    data_dir: Option<PathBuf>,
    initialized: bool,
}

impl Default for SearchModule {
    fn default() -> Self {
        Self::new()
    }
}

impl SearchModule {
    pub fn new() -> Self {
        let quick_folders = detect_quick_folders();
        let default_look_in = quick_folders
            .first()
            .map(|q| q.path.to_string_lossy().into_owned())
            .unwrap_or_else(|| ".".to_string());

        Self {
            pattern: String::new(),
            pattern_mode: PatternMode::WildcardOrSubstring,
            case_sensitive: false,
            match_full_path: false,
            look_in: default_look_in,
            include_subfolders: true,
            extensions_raw: String::new(),
            kind: FileKind::All,
            property_filters_open: false,
            orientation: MediaOrientation::Any,
            resolution_tier: ResolutionTier::Any,
            min_size_raw: String::new(),
            max_size_raw: String::new(),
            size_unit: SizeUnit::Mb,
            modified_range: ModifiedRange::Any,
            use_saved_index: true,
            cached_index: None,
            cached_index_key: None,
            index_exists_on_disk: false,
            index_build_handle: None,
            indexing_scanned: 0,
            indexing_elapsed_ms: 0,
            scan_handle: None,
            scanned_files: 0,
            matched_files: 0,
            elapsed_ms: 0,
            last_scan_used_index: false,
            status_note: "Ready".to_string(),
            results: Vec::new(),
            selected_index: None,
            sort_col: SortColumn::Name,
            sort_asc: true,
            col_widths: DEFAULT_COL_WIDTHS,
            table_scroll_x: 0.0,
            details_open: false,
            details_pane_height: DEFAULT_DETAILS_PANE_HEIGHT,
            quick_folders,
            data_dir: None,
            initialized: false,
        }
    }

    fn ensure_initialized(&mut self, ctx: &mut ServiceContext) {
        if self.initialized {
            return;
        }
        self.initialized = true;
        self.data_dir = Some(ctx.settings.data_dir().to_path_buf());
        if let Some(prefs) = ctx.settings.get_module_pref::<SearchPrefs>("search") {
            if let Some(folder) = prefs.last_folder {
                if !folder.trim().is_empty() && Path::new(&folder).exists() {
                    self.look_in = folder;
                }
            }
            if let Some(sub) = prefs.include_subfolders {
                self.include_subfolders = sub;
            }
            if let Some(use_idx) = prefs.use_saved_index {
                self.use_saved_index = use_idx;
            }
            if let Some(widths) = prefs.col_widths {
                for (i, w) in widths.iter().enumerate() {
                    self.col_widths[i] = clamp_col_width(*w);
                }
            }
            if let Some(open) = prefs.details_open {
                self.details_open = open;
            }
            if let Some(h) = prefs.details_pane_height {
                if h.is_finite() {
                    self.details_pane_height = h.clamp(DETAILS_PANE_MIN_HEIGHT, 600.0);
                }
            }
        }
        self.refresh_index_presence();
    }

    fn save_prefs(&self, ctx: &mut ServiceContext) {
        let prefs = SearchPrefs {
            last_folder: Some(self.look_in.clone()),
            include_subfolders: Some(self.include_subfolders),
            use_saved_index: Some(self.use_saved_index),
            col_widths: Some(self.col_widths),
            details_open: Some(self.details_open),
            details_pane_height: Some(self.details_pane_height),
        };
        let _ = ctx.settings.set_module_pref("search", &prefs);
        let _ = ctx.settings.save();
    }

    fn refresh_index_presence(&mut self) {
        let key = (self.look_in.trim().to_string(), self.include_subfolders);
        if self.cached_index_key.as_ref() == Some(&key) {
            return;
        }
        self.cached_index_key = Some(key.clone());
        self.cached_index = None;
        self.index_exists_on_disk = if let Some(ref data_dir) = self.data_dir {
            index_file_path(data_dir, Path::new(&key.0), key.1).is_file()
        } else {
            false
        };
    }

    fn build_query(&self) -> SearchQuery {
        let mult = self.size_unit.multiplier();
        let min_size_bytes = parse_size_input(&self.min_size_raw, mult);
        let max_size_bytes = parse_size_input(&self.max_size_raw, mult);

        SearchQuery {
            pattern: self.pattern.trim().to_string(),
            pattern_mode: self.pattern_mode,
            case_sensitive: self.case_sensitive,
            match_full_path: self.match_full_path,
            include_subfolders: self.include_subfolders,
            extensions: SearchQuery::parse_extensions(&self.extensions_raw),
            kind: self.kind,
            orientation: self.orientation,
            resolution_tier: self.resolution_tier,
            min_size_bytes,
            max_size_bytes,
            modified_range: self.modified_range,
            ..Default::default()
        }
    }

    fn start_search(&mut self, ctx: &mut ServiceContext) {
        self.stop_search();
        let root_str = self.look_in.trim().to_string();
        if root_str.is_empty() {
            ctx.notify_warn("Please choose a folder in 'Look in'.");
            return;
        }
        let root = PathBuf::from(&root_str);
        if !root.exists() {
            ctx.notify_error(format!("Folder does not exist: {root_str}"));
            return;
        }

        self.save_prefs(ctx);
        self.results.clear();
        self.selected_index = None;
        self.scanned_files = 0;
        self.matched_files = 0;
        self.elapsed_ms = 0;

        let query = self.build_query();

        // Check saved index if enabled
        if self.use_saved_index {
            let key = (root_str.clone(), self.include_subfolders);
            if self.cached_index.is_none() {
                if let Some(ref data_dir) = self.data_dir {
                    if let Some(idx) = load_index(data_dir, &root, self.include_subfolders) {
                        self.cached_index = Some(idx);
                        self.cached_index_key = Some(key);
                        self.index_exists_on_disk = true;
                    }
                }
            }

            if let Some(ref index) = self.cached_index {
                let t0 = Instant::now();
                let mut found = query_index(index, query);
                self.scanned_files = index.entries.len();
                self.matched_files = found.len();
                self.elapsed_ms = t0.elapsed().as_millis() as u64;
                self.last_scan_used_index = true;
                self.results.append(&mut found);
                self.sort_results();
                self.status_note = format!(
                    "Indexed query: {} entries in {} ms",
                    self.scanned_files, self.elapsed_ms
                );
                return;
            }
        }

        self.last_scan_used_index = false;
        self.status_note = "Searching...".to_string();
        let handle = start_scan(root, query, Some(ctx.egui_ctx.clone()));
        self.scan_handle = Some(handle);
    }

    fn stop_search(&mut self) {
        if let Some(mut handle) = self.scan_handle.take() {
            handle.join();
            self.status_note = "Search stopped".to_string();
        }
    }

    fn start_indexing(&mut self, ctx: &mut ServiceContext) {
        if self.index_build_handle.is_some() {
            return;
        }
        let root_str = self.look_in.trim().to_string();
        let root = PathBuf::from(&root_str);
        if !root.exists() {
            ctx.notify_error(format!("Folder does not exist: {root_str}"));
            return;
        }
        let Some(data_dir) = self.data_dir.clone() else {
            return;
        };

        self.indexing_scanned = 0;
        self.indexing_elapsed_ms = 0;
        self.status_note = "Building folder index...".to_string();
        let handle = start_build_index(
            root,
            self.include_subfolders,
            data_dir,
            Some(ctx.egui_ctx.clone()),
        );
        self.index_build_handle = Some(handle);
    }

    fn stop_indexing(&mut self) {
        if let Some(mut handle) = self.index_build_handle.take() {
            handle.join();
            self.status_note = "Indexing cancelled".to_string();
        }
    }

    fn poll_workers(&mut self, ctx: &mut ServiceContext) {
        if let Some(ref handle) = self.scan_handle {
            let mut finished = false;
            loop {
                match handle.rx.try_recv() {
                    Ok(ScanMessage::Batch(mut batch)) => {
                        self.results.append(&mut batch);
                    }
                    Ok(ScanMessage::Progress {
                        scanned_files,
                        matched_files,
                        elapsed_ms,
                    }) => {
                        self.scanned_files = scanned_files;
                        self.matched_files = matched_files;
                        self.elapsed_ms = elapsed_ms;
                    }
                    Ok(ScanMessage::Done {
                        scanned_files,
                        matched_files,
                        elapsed_ms,
                        cancelled,
                    }) => {
                        self.scanned_files = scanned_files;
                        self.matched_files = matched_files;
                        self.elapsed_ms = elapsed_ms;
                        self.status_note = if cancelled {
                            "Search stopped".to_string()
                        } else {
                            "Search complete".to_string()
                        };
                        finished = true;
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        finished = true;
                        break;
                    }
                }
            }
            if finished {
                self.scan_handle = None;
                self.sort_results();
            }
        }

        if let Some(ref handle) = self.index_build_handle {
            let mut finished = false;
            let mut err_msg: Option<String> = None;
            loop {
                match handle.rx.try_recv() {
                    Ok(IndexMessage::Progress { scanned, elapsed_ms }) => {
                        self.indexing_scanned = scanned;
                        self.indexing_elapsed_ms = elapsed_ms;
                    }
                    Ok(IndexMessage::Done {
                        index,
                        elapsed_ms,
                        cancelled,
                    }) => {
                        if !cancelled {
                            let count = index.entries.len();
                            self.cached_index_key = Some((
                                index.root_path.to_string_lossy().into_owned(),
                                index.include_subfolders,
                            ));
                            self.cached_index = Some(index);
                            self.index_exists_on_disk = true;
                            self.status_note =
                                format!("Index saved ({count} files in {elapsed_ms} ms)");
                            ctx.notify_info(format!(
                                "Search index built: {count} files in {elapsed_ms} ms"
                            ));
                        } else {
                            self.status_note = "Indexing cancelled".to_string();
                        }
                        finished = true;
                        break;
                    }
                    Ok(IndexMessage::Error(e)) => {
                        err_msg = Some(e);
                        finished = true;
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        finished = true;
                        break;
                    }
                }
            }
            if let Some(err) = err_msg {
                self.status_note = "Indexing failed".to_string();
                ctx.notify_error(err);
            }
            if finished {
                self.index_build_handle = None;
            }
        }
    }

    fn sort_results(&mut self) {
        let selected_path = self
            .selected_index
            .and_then(|i| self.results.get(i))
            .map(|item| item.path.clone());

        let asc = self.sort_asc;
        let col = self.sort_col;
        self.results.sort_by(|a, b| {
            let ord = match col {
                SortColumn::Name => a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()),
                SortColumn::Kind => a.kind.short_label().cmp(b.kind.short_label()),
                SortColumn::Resolution => {
                    let da = a.dims.map(|(w, h)| (w as u64) * (h as u64)).unwrap_or(0);
                    let db = b.dims.map(|(w, h)| (w as u64) * (h as u64)).unwrap_or(0);
                    da.cmp(&db)
                }
                SortColumn::Size => a.size.cmp(&b.size),
                SortColumn::Modified => a.modified_secs.cmp(&b.modified_secs),
                SortColumn::Folder => {
                    a.folder.to_ascii_lowercase().cmp(&b.folder.to_ascii_lowercase())
                }
            };
            if asc {
                ord
            } else {
                ord.reverse()
            }
        });

        if let Some(path) = selected_path {
            self.selected_index = self.results.iter().position(|r| r.path == path);
        }
    }

    fn selected_item(&self) -> Option<&SearchResultItem> {
        self.selected_index.and_then(|i| self.results.get(i))
    }

    fn open_path(&self, ctx: &mut ServiceContext, path: &Path) {
        ctx.push_command(ModuleCommand::OpenPathExternal(path.to_path_buf()));
    }

    fn open_selected(&self, ctx: &mut ServiceContext) {
        if let Some(item) = self.selected_item() {
            self.open_path(ctx, &item.path);
        }
    }

    fn edit_item_in_octoking(&self, ctx: &mut ServiceContext, item: &SearchResultItem) {
        if is_notepad_editable(&item.ext) {
            ctx.push_command(ModuleCommand::OpenModule {
                module_id: "notepad".to_string(),
                file: Some(item.path.clone()),
            });
        } else if is_paint_editable(&item.ext) {
            ctx.push_command(ModuleCommand::OpenModule {
                module_id: "paint".to_string(),
                file: Some(item.path.clone()),
            });
        } else {
            ctx.notify_info(
                "OctoKing editors support text/code (Notepad) and images (Paint).",
            );
        }
    }

    fn edit_selected_in_octoking(&self, ctx: &mut ServiceContext) {
        if let Some(item) = self.selected_item() {
            self.edit_item_in_octoking(ctx, item);
        }
    }

    fn reveal_path(&self, ctx: &mut ServiceContext, path: &Path) {
        if path.exists() {
            ctx.push_command(ModuleCommand::RevealInFolder(path.to_path_buf()));
        } else {
            ctx.notify_warn(format!("File not found on disk: {}", path.display()));
        }
    }

    fn reveal_selected(&self, ctx: &mut ServiceContext) {
        if let Some(item) = self.selected_item() {
            self.reveal_path(ctx, &item.path);
        }
    }

    fn copy_text(&self, ctx: &mut ServiceContext, text: &str, description: &str) {
        match ctx.clipboard_set_text(text) {
            Ok(()) => ctx.notify_info(format!("Copied {description} to clipboard")),
            Err(e) => ctx.notify_error(e),
        }
    }

    fn copy_selected_path(&self, ctx: &mut ServiceContext) {
        if let Some(item) = self.selected_item() {
            let text = item.path.to_string_lossy().into_owned();
            self.copy_text(ctx, &text, "file path");
        }
    }

    fn export_csv(&self, ctx: &mut ServiceContext) {
        if self.results.is_empty() {
            ctx.notify_warn("No search results to export.");
            return;
        }
        let Some(dest) = ctx.save_file(
            "Export Search Results",
            "octoking_search_results.csv",
            &[("CSV Files", &["csv"])],
        ) else {
            return;
        };

        let result = (|| -> Result<(), String> {
            let file = File::create(&dest).map_err(|e| e.to_string())?;
            let mut w = BufWriter::new(file);
            writeln!(w, "Name,Kind,Resolution,Style,SizeBytes,Modified,Path")
                .map_err(|e| e.to_string())?;
            for item in &self.results {
                let res_str = item
                    .dims
                    .map(|(w, h)| format!("{w}x{h}"))
                    .unwrap_or_default();
                let style_str = item
                    .dims
                    .map(|(w, h)| MediaOrientation::describe_dims(w, h))
                    .unwrap_or("");
                let mod_str = format_timestamp(item.modified_secs);
                writeln!(
                    w,
                    "{},{},{},{},{},{},{}",
                    csv_escape(&item.name),
                    csv_escape(item.kind.short_label()),
                    csv_escape(&res_str),
                    csv_escape(style_str),
                    item.size,
                    csv_escape(&mod_str),
                    csv_escape(&item.path.to_string_lossy()),
                )
                .map_err(|e| e.to_string())?;
            }
            w.flush().map_err(|e| e.to_string())
        })();

        match result {
            Ok(()) => ctx.notify_info(format!("Exported {} rows to CSV", self.results.len())),
            Err(e) => ctx.notify_error(format!("CSV export failed: {e}")),
        }
    }

    fn render_menu_bar(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        classic_menu_bar(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("Search Now").clicked() {
                    ui.close_menu();
                    self.start_search(ctx);
                }
                if ui
                    .add_enabled(self.scan_handle.is_some(), egui::Button::new("Stop Search"))
                    .clicked()
                {
                    ui.close_menu();
                    self.stop_search();
                }
                ui.separator();
                if ui
                    .add_enabled(!self.results.is_empty(), egui::Button::new("Export CSV..."))
                    .clicked()
                {
                    ui.close_menu();
                    self.export_csv(ctx);
                }
                if ui.button("Clear Results").clicked() {
                    ui.close_menu();
                    self.results.clear();
                    self.selected_index = None;
                    self.scanned_files = 0;
                    self.matched_files = 0;
                    self.elapsed_ms = 0;
                    self.status_note = "Cleared".to_string();
                }
            });

            ui.menu_button("Index", |ui| {
                if ui
                    .add_enabled(
                        self.index_build_handle.is_none(),
                        egui::Button::new("Build / Refresh Index"),
                    )
                    .clicked()
                {
                    ui.close_menu();
                    self.start_indexing(ctx);
                }
                if ui
                    .add_enabled(
                        self.index_exists_on_disk,
                        egui::Button::new("Delete Saved Index for Folder"),
                    )
                    .clicked()
                {
                    ui.close_menu();
                    if let Some(ref data_dir) = self.data_dir {
                        if delete_index(
                            data_dir,
                            Path::new(self.look_in.trim()),
                            self.include_subfolders,
                        ) {
                            self.cached_index = None;
                            self.index_exists_on_disk = false;
                            self.status_note = "Saved index deleted".to_string();
                            ctx.notify_info("Deleted saved index for this folder");
                        }
                    }
                }
            });

            ui.menu_button("Help", |ui| {
                if ui.button("Credits").clicked() {
                    ui.close_menu();
                    ctx.push_command(ModuleCommand::ShowCredits);
                }
            });
        });
    }

    fn render_criteria(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        classic_group_box(ui, "Search Criteria", |ui| {
            // Row 1: Name / Pattern + Mode + Search/Stop
            let mut trigger_search = false;
            ui.horizontal(|ui| {
                ui.label("Name:");
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.pattern)
                        .desired_width((ui.available_width() - 250.0).max(130.0))
                        .hint_text("Substring or * / ? wildcard (Enter to search)"),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    trigger_search = true;
                }

                if self.scan_handle.is_some() {
                    if classic_button(ui, "Stop").clicked() {
                        self.stop_search();
                    }
                } else if classic_button(ui, "Search").clicked() {
                    trigger_search = true;
                }

                egui::ComboBox::from_id_salt("search_pattern_mode")
                    .selected_text(self.pattern_mode.label())
                    .width(108.0)
                    .show_ui(ui, |ui| {
                        for &mode in PatternMode::ALL {
                            ui.selectable_value(&mut self.pattern_mode, mode, mode.label());
                        }
                    });
            });

            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.case_sensitive, "Case-sensitive");
                ui.checkbox(&mut self.match_full_path, "Match full path");

                classic_vertical_separator(ui);

                ui.label("Ext:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.extensions_raw)
                        .desired_width(110.0)
                        .hint_text("mp4, mkv, .pdf"),
                );

                ui.label("Kind:");
                egui::ComboBox::from_id_salt("search_file_kind")
                    .selected_text(self.kind.label())
                    .width(145.0)
                    .show_ui(ui, |ui| {
                        for &k in FileKind::ALL {
                            ui.selectable_value(&mut self.kind, k, k.label());
                        }
                    });
            });

            // Row 2: Look in + Browse + Subfolders
            ui.horizontal(|ui| {
                ui.label("Look in:");
                let path_edit_w = (ui.available_width() - 220.0).max(140.0);
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.look_in).desired_width(path_edit_w),
                );
                if resp.changed() {
                    self.refresh_index_presence();
                }
                if classic_button(ui, "Browse...").clicked() {
                    if let Some(folder) = ctx.pick_folder("Select Folder to Search") {
                        self.look_in = folder.to_string_lossy().into_owned();
                        self.refresh_index_presence();
                    }
                }
                if ui
                    .checkbox(&mut self.include_subfolders, "Include Subfolders")
                    .changed()
                {
                    self.refresh_index_presence();
                }
            });

            // Quick folder buttons
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Quick:").small());
                for qf in &self.quick_folders {
                    if ui
                        .small_button(&qf.label)
                        .on_hover_text(qf.path.to_string_lossy())
                        .clicked()
                    {
                        self.look_in = qf.path.to_string_lossy().into_owned();
                        self.cached_index_key = None;
                    }
                }
            });
            self.refresh_index_presence();

            // Index controls strip
            ui.horizontal_wrapped(|ui| {
                if self.index_build_handle.is_some() {
                    if classic_button(ui, "Cancel Index").clicked() {
                        self.stop_indexing();
                    }
                    ui.label(
                        RichText::new(format!(
                            "Indexing: {} files ({} ms)...",
                            self.indexing_scanned, self.indexing_elapsed_ms
                        ))
                        .small(),
                    );
                } else if classic_button(ui, "Build / Refresh Index").clicked() {
                    self.start_indexing(ctx);
                }

                ui.checkbox(&mut self.use_saved_index, "Use Saved Index if Available");

                let idx_badge = if let Some(ref idx) = self.cached_index {
                    format!("Cached: {} files", idx.entries.len())
                } else if self.index_exists_on_disk {
                    "Saved index available".to_string()
                } else {
                    "No saved index".to_string()
                };
                ui.label(RichText::new(idx_badge).small());
            });

            if trigger_search {
                self.start_search(ctx);
            }
        });

        // Collapsible Property Filters group box
        let props_active = self.orientation != MediaOrientation::Any
            || self.resolution_tier != ResolutionTier::Any
            || !self.min_size_raw.trim().is_empty()
            || !self.max_size_raw.trim().is_empty()
            || self.modified_range != ModifiedRange::Any;

        let header_title = if props_active {
            "Property Filters (Active)"
        } else {
            "Property Filters"
        };

        classic_collapsible_group_box(ui, header_title, &mut self.property_filters_open, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Orientation:");
                egui::ComboBox::from_id_salt("search_orientation")
                    .selected_text(self.orientation.label())
                    .width(185.0)
                    .show_ui(ui, |ui| {
                        for &ori in MediaOrientation::ALL {
                            ui.selectable_value(&mut self.orientation, ori, ori.label());
                        }
                    });

                ui.label("Resolution:");
                egui::ComboBox::from_id_salt("search_res_tier")
                    .selected_text(self.resolution_tier.label())
                    .width(135.0)
                    .show_ui(ui, |ui| {
                        for &tier in ResolutionTier::ALL {
                            ui.selectable_value(&mut self.resolution_tier, tier, tier.label());
                        }
                    });
            });

            ui.horizontal_wrapped(|ui| {
                ui.label("Size Min:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.min_size_raw)
                        .desired_width(60.0)
                        .hint_text("0"),
                );
                ui.label("Max:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.max_size_raw)
                        .desired_width(60.0)
                        .hint_text("Any"),
                );
                egui::ComboBox::from_id_salt("search_size_unit")
                    .selected_text(self.size_unit.label())
                    .width(55.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.size_unit, SizeUnit::Kb, "KB");
                        ui.selectable_value(&mut self.size_unit, SizeUnit::Mb, "MB");
                    });

                classic_vertical_separator(ui);

                ui.label("Modified:");
                egui::ComboBox::from_id_salt("search_modified_range")
                    .selected_text(self.modified_range.label())
                    .width(115.0)
                    .show_ui(ui, |ui| {
                        for &mr in ModifiedRange::ALL {
                            ui.selectable_value(&mut self.modified_range, mr, mr.label());
                        }
                    });

                if props_active && ui.small_button("Reset Filters").clicked() {
                    self.orientation = MediaOrientation::Any;
                    self.resolution_tier = ResolutionTier::Any;
                    self.min_size_raw.clear();
                    self.max_size_raw.clear();
                    self.modified_range = ModifiedRange::Any;
                }
            });
        });
    }

    fn render_action_toolbar(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        let selected = self.selected_item().cloned();
        let has_sel = selected.is_some();
        let can_edit_octoking = selected
            .as_ref()
            .map(|s| is_notepad_editable(&s.ext) || is_paint_editable(&s.ext))
            .unwrap_or(false);

        classic_toolbar_strip(ui, |ui| {
            ui.add_enabled_ui(has_sel, |ui| {
                if classic_button(ui, "Open").clicked() {
                    self.open_selected(ctx);
                }
            });
            ui.add_enabled_ui(can_edit_octoking, |ui| {
                if classic_button(ui, "Edit in OctoKing")
                    .on_hover_text("Open text/code in Notepad or image in Paint")
                    .clicked()
                {
                    self.edit_selected_in_octoking(ctx);
                }
            });
            ui.add_enabled_ui(has_sel, |ui| {
                if classic_button(ui, "Open Location")
                    .on_hover_text("Reveal selected file in its folder")
                    .clicked()
                {
                    self.reveal_selected(ctx);
                }
                if classic_button(ui, "Copy Path").clicked() {
                    self.copy_selected_path(ctx);
                }
            });

            classic_vertical_separator(ui);

            ui.add_enabled_ui(!self.results.is_empty(), |ui| {
                if classic_button(ui, "Export CSV").clicked() {
                    self.export_csv(ctx);
                }
            });

            classic_vertical_separator(ui);

            if classic_toggle_button(ui, "Details", self.details_open)
                .on_hover_text("Toggle the bottom file properties & media details pane")
                .clicked()
            {
                self.details_open = !self.details_open;
                self.save_prefs(ctx);
            }
        });
    }

    fn render_results_table(&mut self, ui: &mut Ui, ctx: &mut ServiceContext, table_outer_h: f32) {
        let palette = active_palette(ui.ctx());
        let inner_h = (table_outer_h - 8.0).max(72.0);
        let mut save_needed = false;

        bevel_frame_sunken(ui, |ui| {
            ui.set_min_height(inner_h);
            ui.set_max_height(inner_h);
            ui.spacing_mut().item_spacing.y = 1.0;
            let viewport_w = ui.available_width().max(240.0);
            let cols_total_w: f32 = self.col_widths.iter().sum();
            let table_w = cols_total_w.max(viewport_w);
            let strip_w = table_w.max(cols_total_w + 4.0);

            let mut clicked_col: Option<SortColumn> = None;
            let mut auto_fit_col: Option<usize> = None;
            let mut dragging_guide_x: Option<f32> = None;

            // Sticky Header Strip synced horizontally with the table body
            egui::ScrollArea::horizontal()
                .id_salt("search_results_header_hscroll")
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
                            ui.id().with(("search_col_hdr", col_idx)),
                            Sense::click(),
                        );

                        let split_rect = Rect::from_min_max(
                            egui::pos2(col_rect.right() - 3.0, col_rect.top()),
                            egui::pos2(col_rect.right() + 3.0, col_rect.bottom()),
                        );
                        let split_resp = ui.interact(
                            split_rect,
                            ui.id().with(("search_col_split", col_idx)),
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
                            octoking_ui::draw_bevel_rect(ui.painter(), col_rect, !pressed, &palette);

                            let text = if self.sort_col == col {
                                let arrow = if self.sort_asc { " ^" } else { " v" };
                                format!("{label}{arrow}")
                            } else {
                                label.to_string()
                            };
                            let font = egui::TextStyle::Small.resolve(ui.style());
                            let galley = ui
                                .painter()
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
                self.sort_results();
            }

            // Virtualized rows inside bi-directional scroll area
            let row_height = 20.0;
            let total_rows = self.results.len();
            let mut open_requested = false;
            let mut lazy_probes_this_frame = 0usize;
            let mut more_probes_needed = false;
            let mut visible_range = 0..0;
            let mut pending_action: Option<RowContextAction> = None;
            let body_avail_h = ui.available_height().max(40.0);

            let scroll_out = egui::ScrollArea::both()
                .id_salt("search_results_scroll")
                .auto_shrink([false, false])
                .max_height(body_avail_h)
                .show_rows(ui, row_height, total_rows, |ui, row_range| {
                    ui.set_min_width(strip_w);
                    visible_range = row_range.clone();
                    let font = egui::TextStyle::Body.resolve(ui.style());

                    for idx in row_range {
                        // Lazy probe visible media rows without slowing down initial scan
                        if let Some(item) = self.results.get_mut(idx) {
                            if item.kind.is_media() && !item.dims_probed {
                                if lazy_probes_this_frame < 8 {
                                    item.dims =
                                        media_probe::probe_dimensions_with_ext(&item.path, &item.ext);
                                    item.dims_probed = true;
                                    lazy_probes_this_frame += 1;
                                } else {
                                    more_probes_needed = true;
                                }
                            }
                        }

                        let item = &self.results[idx];
                        let is_selected = self.selected_index == Some(idx);

                        let (row_rect, row_resp) = ui.allocate_exact_size(
                            egui::vec2(strip_w, row_height),
                            Sense::click(),
                        );

                        let mut hovered_tooltip: Option<String> = None;

                        if ui.is_rect_visible(row_rect) {
                            let bg = if is_selected {
                                palette.selection_bg
                            } else if idx % 2 == 1 {
                                palette.panel_bg_alt.linear_multiply(0.98)
                            } else {
                                palette.surface_bg
                            };
                            let fg = if is_selected {
                                palette.selection_text
                            } else {
                                palette.text_primary
                            };

                            ui.painter().rect_filled(row_rect, CornerRadius::ZERO, bg);

                            let res_label = format_res_cell(item.dims);
                            let size_label = format_size(item.size);
                            let mod_label = format_timestamp(item.modified_secs);

                            let cell_values = [
                                (item.name.as_str(), false),
                                (item.kind.short_label(), false),
                                (res_label.as_str(), false),
                                (size_label.as_str(), true),
                                (mod_label.as_str(), false),
                                (item.folder.as_str(), false),
                            ];

                            let hover_pos = row_resp.hover_pos();
                            let mut col_x = row_rect.left();
                            for (col_idx, (text, right_align)) in cell_values.into_iter().enumerate() {
                                let col_w = self.col_widths[col_idx];
                                let col_left = col_x;
                                let col_right = col_x + col_w;
                                let right_pad = if right_align { 6.0 } else { 4.0 };
                                let cell_rect = Rect::from_min_max(
                                    egui::pos2(col_left + 4.0, row_rect.top()),
                                    egui::pos2((col_right - right_pad).max(col_left + 12.0), row_rect.bottom()),
                                );

                                let text_width = draw_clipped_cell_text(
                                    ui,
                                    cell_rect,
                                    text,
                                    font.clone(),
                                    fg,
                                    right_align,
                                );

                                if text_width > cell_rect.width() + 0.5 {
                                    if let Some(pos) = hover_pos {
                                        if pos.x >= col_left && pos.x < col_right {
                                            hovered_tooltip = Some(match col_idx {
                                                0 => format!("{}\n{}", item.name, item.path.display()),
                                                5 => item.path.to_string_lossy().into_owned(),
                                                _ => text.to_string(),
                                            });
                                        }
                                    }
                                }

                                col_x = col_right;
                            }
                        }

                        if row_resp.clicked() {
                            self.selected_index = Some(idx);
                        }
                        if row_resp.double_clicked() {
                            self.selected_index = Some(idx);
                            open_requested = true;
                        }
                        if row_resp.secondary_clicked() {
                            self.selected_index = Some(idx);
                        }

                        let item_snapshot = item.clone();
                        let row_resp = if let Some(tip) = hovered_tooltip {
                            row_resp.on_hover_text(tip)
                        } else {
                            row_resp
                        };
                        row_resp.context_menu(|ui| {
                            if let Some(act) = render_row_context_menu(ui, &item_snapshot) {
                                pending_action = Some(act);
                            }
                        });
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
                    0..self.results.len().min(200)
                } else {
                    visible_range.clone()
                };

                let cell_widths: Vec<f32> = sample_range
                    .filter_map(|i| self.results.get(i))
                    .map(|item| {
                        let cell_str = cell_text_for_col(item, col_idx);
                        ui.painter()
                            .layout_no_wrap(cell_str, body_font.clone(), palette.text_primary)
                            .size()
                            .x
                    })
                    .collect();

                self.col_widths[col_idx] =
                    compute_auto_fit_width(hdr_w, cell_widths, 18.0, AUTO_FIT_CAP);
            }

            if more_probes_needed {
                ui.ctx().request_repaint();
            }
            if open_requested {
                self.open_selected(ctx);
            }
            if let Some(action) = pending_action {
                match action {
                    RowContextAction::Open(path) => self.open_path(ctx, &path),
                    RowContextAction::OpenOctoKing(item) => self.edit_item_in_octoking(ctx, &item),
                    RowContextAction::OpenLocation(path) => self.reveal_path(ctx, &path),
                    RowContextAction::Copy(text, desc) => self.copy_text(ctx, &text, desc),
                    RowContextAction::ToggleDetails => {
                        self.details_open = !self.details_open;
                        save_needed = true;
                    }
                }
            }
        });

        if save_needed {
            self.save_prefs(ctx);
        }
    }

    fn render_details_pane(
        &mut self,
        ui: &mut Ui,
        ctx: &mut ServiceContext,
        details_outer_h: f32,
        max_details_h: f32,
    ) {
        let palette = active_palette(ui.ctx());
        let mut save_needed = false;

        // Adjustable top horizontal splitter grip
        let splitter_w = ui.available_width().max(120.0);
        let (split_rect, split_resp) =
            ui.allocate_exact_size(egui::vec2(splitter_w, 6.0), Sense::click_and_drag());
        if ui.is_rect_visible(split_rect) {
            let bg = if split_resp.hovered() || split_resp.dragged() {
                palette.panel_bg_alt
            } else {
                palette.panel_bg
            };
            ui.painter().rect_filled(split_rect, CornerRadius::ZERO, bg);
            let cy = split_rect.center().y;
            ui.painter().line_segment(
                [egui::pos2(split_rect.left(), cy - 1.0), egui::pos2(split_rect.right(), cy - 1.0)],
                Stroke::new(1.0_f32, palette.bevel_light),
            );
            ui.painter().line_segment(
                [egui::pos2(split_rect.left(), cy + 1.0), egui::pos2(split_rect.right(), cy + 1.0)],
                Stroke::new(1.0_f32, palette.bevel_shadow),
            );
            // Center grip dots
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
            self.details_pane_height = (self.details_pane_height - split_resp.drag_delta().y)
                .clamp(DETAILS_PANE_MIN_HEIGHT, max_details_h.max(DETAILS_PANE_MIN_HEIGHT));
        }
        if split_resp.double_clicked() {
            self.details_pane_height =
                DEFAULT_DETAILS_PANE_HEIGHT.clamp(DETAILS_PANE_MIN_HEIGHT, max_details_h.max(DETAILS_PANE_MIN_HEIGHT));
            save_needed = true;
        }
        if split_resp.drag_stopped() {
            save_needed = true;
        }

        // Probe selected media item on demand if it hasn't been probed yet
        if let Some(idx) = self.selected_index {
            if let Some(item) = self.results.get_mut(idx) {
                if item.kind.is_media() && !item.dims_probed {
                    item.dims = media_probe::probe_dimensions_with_ext(&item.path, &item.ext);
                    item.dims_probed = true;
                }
            }
        }

        let selected = self.selected_item().cloned();
        let inner_h = (details_outer_h - 8.0).max(48.0);
        let mut copy_path_clicked: Option<String> = None;

        bevel_frame_sunken(ui, |ui| {
            ui.set_min_height(inner_h);
            ui.set_max_height(inner_h);
            egui::ScrollArea::vertical()
                .id_salt("search_details_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let Some(item) = selected else {
                        ui.label(
                            RichText::new(
                                "Select a search result to inspect file properties, exact size, and media details.",
                            )
                            .color(palette.text_muted),
                        );
                        return;
                    };

                    let full_path = item.path.to_string_lossy().into_owned();
                    let kind_text = if item.ext.is_empty() {
                        format!("{} (no extension)", item.kind.label())
                    } else {
                        format!("{} (.{})", item.kind.label(), item.ext)
                    };
                    let size_text = format_size_detailed(item.size);
                    let modified_text = format_timestamp_detailed(item.modified_secs);
                    let media_summary =
                        format_media_detail_summary(item.dims, item.kind, item.dims_probed);

                    egui::Grid::new("search_details_props_grid")
                        .num_columns(2)
                        .spacing([12.0, 4.0])
                        .show(ui, |ui| {
                            ui.label(RichText::new("Name:").strong());
                            ui.label(RichText::new(&item.name).strong());
                            ui.end_row();

                            ui.label(RichText::new("Full Path:").strong());
                            ui.horizontal_wrapped(|ui| {
                                if classic_button(ui, "Copy").clicked() {
                                    copy_path_clicked = Some(full_path.clone());
                                }
                                ui.label(&full_path);
                            });
                            ui.end_row();

                            ui.label(RichText::new("Kind & Ext:").strong());
                            ui.label(kind_text);
                            ui.end_row();

                            ui.label(RichText::new("Size:").strong());
                            ui.label(size_text);
                            ui.end_row();

                            ui.label(RichText::new("Modified:").strong());
                            ui.label(modified_text);
                            ui.end_row();

                            if let Some(summary) = media_summary {
                                ui.label(RichText::new("Media Info:").strong());
                                ui.label(summary);
                                ui.end_row();
                            }
                        });
                });
        });

        if let Some(path_str) = copy_path_clicked {
            self.copy_text(ctx, &path_str, "full path");
        }
        if save_needed {
            self.save_prefs(ctx);
        }
    }

    fn render_status_bar(&self, ui: &mut Ui) {
        classic_status_bar(ui, |ui| {
            let stats = format!(
                "Scanned {} files | Found {} | {} ms",
                self.scanned_files, self.matched_files, self.elapsed_ms
            );
            classic_status_pane(ui, &stats, 230.0);

            let mode = if self.scan_handle.is_some() {
                "Scanning..."
            } else if self.last_scan_used_index {
                "Source: Saved Index"
            } else {
                &self.status_note
            };
            classic_status_pane(ui, mode, 140.0);

            let sel_text = self
                .selected_item()
                .map(|item| item.path.to_string_lossy().into_owned())
                .unwrap_or_default();
            let rem = (ui.available_width() - 4.0).max(80.0);
            classic_status_pane(ui, &sel_text, rem);
        });
    }
}

impl OctoModule for SearchModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "search",
            name: "OctoKing Search",
            description: "Fast local file, kind, and media-resolution search with optional folder indexing.",
            category: ModuleCategory::SystemTools,
            icon: IconId::Search,
            default_size: [760.0, 540.0],
            supported_extensions: &[],
        }
    }

    fn on_init(&mut self, ctx: &mut ServiceContext) {
        self.ensure_initialized(ctx);
    }

    fn on_open_file(&mut self, path: &Path, ctx: &mut ServiceContext) -> Result<(), String> {
        self.ensure_initialized(ctx);
        let target_dir = if path.is_dir() {
            Some(path.to_path_buf())
        } else if path.is_file() {
            path.parent().map(Path::to_path_buf)
        } else {
            return Err(format!("Path does not exist: {}", path.display()));
        };

        if let Some(dir) = target_dir {
            self.look_in = dir.to_string_lossy().into_owned();
            self.cached_index = None;
            self.cached_index_key = None;
            self.index_exists_on_disk = false;
            self.last_scan_used_index = false;
            self.status_note = "Ready".to_string();
            self.refresh_index_presence();
        }
        Ok(())
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        self.ensure_initialized(ctx);
        self.poll_workers(ctx);

        self.render_menu_bar(ui, ctx);
        ui.add_space(2.0);
        self.render_criteria(ui, ctx);
        ui.add_space(2.0);
        self.render_action_toolbar(ui, ctx);
        ui.add_space(2.0);

        let status_reserve = 34.0;
        let body_avail = (ui.available_height() - status_reserve).max(96.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if self.details_open {
                let splitter_h = 6.0;
                let min_table_h = 84.0_f32.min(body_avail * 0.45);
                let max_details_h =
                    (body_avail - splitter_h - min_table_h).max(DETAILS_PANE_MIN_HEIGHT);
                let details_h = self
                    .details_pane_height
                    .clamp(DETAILS_PANE_MIN_HEIGHT.min(max_details_h), max_details_h);
                let table_h = (body_avail - splitter_h - details_h).max(min_table_h);

                self.render_results_table(ui, ctx, table_h);
                self.render_details_pane(ui, ctx, details_h, max_details_h);
            } else {
                self.render_results_table(ui, ctx, body_avail);
            }
        });

        ui.add_space(2.0);
        self.render_status_bar(ui);
    }

    fn on_shutdown(&mut self) {
        self.stop_search();
        self.stop_indexing();
    }
}

fn detect_quick_folders() -> Vec<QuickFolder> {
    let mut out = Vec::new();
    let mut push_unique = |label: &str, path: Option<PathBuf>| {
        if let Some(p) = path {
            if p.exists() && !out.iter().any(|q: &QuickFolder| q.path == p) {
                out.push(QuickFolder {
                    label: label.to_string(),
                    path: p,
                });
            }
        }
    };

    push_unique("Home", dirs::home_dir());
    push_unique("Desktop", dirs::desktop_dir());
    push_unique("Documents", dirs::document_dir());
    push_unique("Downloads", dirs::download_dir());
    push_unique("Pictures", dirs::picture_dir());
    push_unique("Videos", dirs::video_dir());
    push_unique("Music", dirs::audio_dir());

    if cfg!(windows) {
        for drive in ["C:\\", "D:\\", "E:\\", "F:\\", "G:\\"] {
            let p = PathBuf::from(drive);
            if p.exists() {
                push_unique(drive.trim_end_matches('\\'), Some(p));
            }
        }
    } else {
        push_unique("/", Some(PathBuf::from("/")));
    }

    out
}

fn parse_size_input(raw: &str, multiplier: u64) -> Option<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    trimmed
        .parse::<f64>()
        .ok()
        .filter(|v| *v >= 0.0 && v.is_finite())
        .map(|v| (v * multiplier as f64) as u64)
}

fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

enum RowContextAction {
    Open(PathBuf),
    OpenOctoKing(SearchResultItem),
    OpenLocation(PathBuf),
    Copy(String, &'static str),
    ToggleDetails,
}

fn render_row_context_menu(ui: &mut Ui, item: &SearchResultItem) -> Option<RowContextAction> {
    let mut action = None;

    if ui.button("Open").clicked() {
        ui.close_menu();
        action = Some(RowContextAction::Open(item.path.clone()));
    }

    if is_notepad_editable(&item.ext) {
        if ui.button("Open in OctoKing Notepad").clicked() {
            ui.close_menu();
            action = Some(RowContextAction::OpenOctoKing(item.clone()));
        }
    } else if is_paint_editable(&item.ext) {
        if ui.button("Open in OctoKing Paint").clicked() {
            ui.close_menu();
            action = Some(RowContextAction::OpenOctoKing(item.clone()));
        }
    }

    if ui.button("Open File Location").clicked() {
        ui.close_menu();
        action = Some(RowContextAction::OpenLocation(item.path.clone()));
    }

    ui.separator();

    if ui.button("Copy Full Path").clicked() {
        ui.close_menu();
        action = Some(RowContextAction::Copy(
            item.path.to_string_lossy().into_owned(),
            "full path",
        ));
    }
    if ui.button("Copy Filename").clicked() {
        ui.close_menu();
        action = Some(RowContextAction::Copy(item.name.clone(), "filename"));
    }
    if ui.button("Copy Folder Path").clicked() {
        ui.close_menu();
        action = Some(RowContextAction::Copy(item.folder.clone(), "folder path"));
    }

    ui.separator();

    if ui.button("Toggle Details Pane").clicked() {
        ui.close_menu();
        action = Some(RowContextAction::ToggleDetails);
    }

    action
}

pub(crate) fn clamp_col_width(width: f32) -> f32 {
    if width.is_nan() {
        return COL_WIDTH_MIN;
    }
    width.clamp(COL_WIDTH_MIN, COL_WIDTH_MAX)
}

pub(crate) fn resize_col_width(current: f32, delta_x: f32) -> f32 {
    if !delta_x.is_finite() {
        return clamp_col_width(current);
    }
    clamp_col_width(current + delta_x)
}

pub(crate) fn compute_auto_fit_width(
    header_width: f32,
    cell_widths: impl IntoIterator<Item = f32>,
    padding: f32,
    cap: f32,
) -> f32 {
    let mut widest = if header_width.is_finite() {
        header_width.max(0.0)
    } else {
        0.0
    };
    for w in cell_widths {
        if w.is_finite() && w > widest {
            widest = w;
        }
    }
    let pad = if padding.is_finite() {
        padding.max(0.0)
    } else {
        0.0
    };
    let effective_cap = if cap.is_finite() {
        cap.clamp(COL_WIDTH_MIN, COL_WIDTH_MAX)
    } else {
        COL_WIDTH_MAX
    };
    clamp_col_width((widest + pad).min(effective_cap))
}

pub(crate) fn format_u64_with_commas(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (idx, ch) in s.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

pub(crate) fn format_size_detailed(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let exact = format_u64_with_commas(bytes);
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB ({exact} bytes)", b / GB)
    } else if b >= MB {
        format!("{:.2} MB ({exact} bytes)", b / MB)
    } else if b >= KB {
        format!("{:.2} KB ({exact} bytes)", b / KB)
    } else if bytes == 1 {
        "1 byte".to_string()
    } else {
        format!("{exact} bytes")
    }
}

fn gcd_u32(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a.max(1)
}

fn format_aspect_ratio(w: u32, h: u32) -> String {
    if w == 0 || h == 0 {
        return "Unknown".to_string();
    }
    let g = gcd_u32(w, h);
    let rw = w / g;
    let rh = h / g;
    if rw <= 32 && rh <= 32 {
        return format!("{rw}:{rh}");
    }
    let ratio = w as f64 / h as f64;
    for &(cw, ch) in &[
        (16u32, 9u32),
        (9, 16),
        (4, 3),
        (3, 4),
        (16, 10),
        (10, 16),
        (21, 9),
        (9, 21),
        (3, 2),
        (2, 3),
    ] {
        let target = cw as f64 / ch as f64;
        if (ratio - target).abs() / target <= 0.015 {
            return format!("~{cw}:{ch}");
        }
    }
    format!("{ratio:.2}:1")
}

fn resolution_tier_short_label(w: u32, h: u32) -> &'static str {
    let short_side = w.min(h);
    if short_side >= 2160 {
        "4K UHD"
    } else if short_side >= 1080 {
        "Full HD"
    } else if short_side >= 720 {
        "HD"
    } else {
        "SD"
    }
}

pub(crate) fn format_media_detail_summary(
    dims: Option<(u32, u32)>,
    kind: FileKind,
    dims_probed: bool,
) -> Option<String> {
    if let Some((w, h)) = dims {
        if w == 0 || h == 0 {
            return Some("Dimensions unavailable".to_string());
        }
        let aspect = format_aspect_ratio(w, h);
        let orientation = if w > h {
            "Landscape"
        } else if h > w {
            "Vertical / Shorts"
        } else {
            "Square"
        };
        let tier = resolution_tier_short_label(w, h);
        Some(format!("{w} x {h} px  |  {aspect} {orientation}  |  {tier}"))
    } else if kind.is_media() {
        if dims_probed {
            Some("Dimensions unavailable".to_string())
        } else {
            Some("Probing media dimensions...".to_string())
        }
    } else {
        None
    }
}

fn format_res_cell(dims: Option<(u32, u32)>) -> String {
    match dims {
        Some((w, h)) => format!("{w}x{h} ({})", MediaOrientation::describe_dims(w, h)),
        None => String::new(),
    }
}

fn cell_text_for_col(item: &SearchResultItem, col_idx: usize) -> String {
    match col_idx {
        0 => item.name.clone(),
        1 => item.kind.short_label().to_string(),
        2 => format_res_cell(item.dims),
        3 => format_size(item.size),
        4 => format_timestamp(item.modified_secs),
        5 => item.folder.clone(),
        _ => String::new(),
    }
}

fn format_timestamp(secs: Option<u64>) -> String {
    let Some(s) = secs else {
        return String::new();
    };
    Local
        .timestamp_opt(s as i64, 0)
        .single()
        .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

fn format_timestamp_detailed(secs: Option<u64>) -> String {
    let Some(s) = secs else {
        return "Unknown".to_string();
    };
    Local
        .timestamp_opt(s as i64, 0)
        .single()
        .map(|dt| dt.format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_else(|| "Unknown".to_string())
}

fn csv_escape(field: &str) -> String {
    if field.contains(',') || field.contains('"') || field.contains('\n') || field.contains('\r') {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

fn classic_group_box<R>(
    ui: &mut Ui,
    title: &str,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let palette = active_palette(ui.ctx());
    let inner = egui::Frame::new()
        .fill(palette.panel_bg)
        .inner_margin(egui::Margin {
            left: 8,
            right: 8,
            top: 12,
            bottom: 6,
        })
        .outer_margin(egui::Margin {
            left: 0,
            right: 0,
            top: 4,
            bottom: 2,
        })
        .show(ui, add_contents);

    let rect = inner.response.rect;
    let painter = ui.painter();
    let frame_top = rect.top() + 5.0;

    let outer = Rect::from_min_max(
        egui::pos2(rect.left(), frame_top),
        egui::pos2(rect.right(), rect.bottom()),
    );
    painter.rect_stroke(
        outer,
        CornerRadius::ZERO,
        Stroke::new(1.0_f32, palette.bevel_shadow),
        egui::StrokeKind::Inside,
    );
    painter.rect_stroke(
        outer.translate(egui::vec2(1.0, 1.0)).shrink(1.0),
        CornerRadius::ZERO,
        Stroke::new(1.0_f32, palette.bevel_light),
        egui::StrokeKind::Inside,
    );

    let font = egui::TextStyle::Small.resolve(ui.style());
    let galley = painter.layout_no_wrap(title.to_string(), font, palette.text_primary);
    let label_rect = Rect::from_min_size(
        egui::pos2(rect.left() + 8.0, rect.top() - 1.0),
        galley.size() + egui::vec2(6.0, 2.0),
    );
    painter.rect_filled(label_rect, CornerRadius::ZERO, palette.panel_bg);
    painter.galley(
        egui::pos2(label_rect.left() + 3.0, label_rect.top() + 1.0),
        galley,
        palette.text_primary,
    );

    inner
}

fn classic_collapsible_group_box(
    ui: &mut Ui,
    title: &str,
    open: &mut bool,
    add_contents: impl FnOnce(&mut Ui),
) {
    let palette = active_palette(ui.ctx());
    let prefix = if *open { "[-]" } else { "[+]" };
    let header_label = format!("{prefix} {title}");

    let header_resp = ui.horizontal(|ui| {
        let font = egui::TextStyle::Small.resolve(ui.style());
        let galley = ui
            .painter()
            .layout_no_wrap(header_label, font, palette.text_primary);
        let desired = galley.size() + egui::vec2(10.0, 4.0);
        let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
        if ui.is_rect_visible(rect) {
            let bg = if resp.hovered() {
                palette.panel_bg_alt
            } else {
                palette.panel_bg
            };
            ui.painter().rect_filled(rect, CornerRadius::ZERO, bg);
            ui.painter().galley(
                egui::pos2(rect.left() + 4.0, rect.center().y - galley.size().y * 0.5),
                galley,
                palette.text_primary,
            );
        }
        resp
    });

    if header_resp.inner.clicked() {
        *open = !*open;
    }

    if *open {
        classic_group_box(ui, title, add_contents);
    }
}

fn draw_clipped_cell_text(
    ui: &Ui,
    rect: Rect,
    text: &str,
    font: egui::FontId,
    color: Color32,
    right_align: bool,
) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, color);
    let text_width = galley.size().x;
    let clipped = ui.painter().with_clip_rect(rect);
    let x = if right_align {
        (rect.right() - galley.size().x).max(rect.left())
    } else {
        rect.left()
    };
    let y = rect.center().y - galley.size().y * 0.5;
    clipped.galley(egui::pos2(x, y), galley, color);
    text_width
}
