pub mod zip_ops;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use egui::{
    Color32, CornerRadius, Id, Key, Modifiers, Order, Pos2, Rect, RichText, Sense, Stroke, Ui,
    UiBuilder, Vec2,
};
use octoking_core::{
    IconId, ModuleCategory, ModuleCommand, ModuleMeta, OctoModule, ServiceContext,
};
use octoking_ui::{
    active_palette, bevel_frame_sunken, classic_button, classic_menu_bar, classic_separator,
    classic_status_bar, classic_status_pane, classic_toggle_button, classic_toolbar_strip,
    classic_vertical_separator, draw_bevel_rect,
};

use crate::zip_ops::{
    build_zip_from_staging, classify_preview_target, collect_folder_for_staging,
    compression_saved_percent, extract_entries, extract_entry_for_preview, format_bytes,
    format_ratio_cell, inspect_zip, ArchiveEntry, ArchiveSummary, PreviewTarget, StagingItem,
    ZipCompressionLevel,
};

const DEFAULT_COL_WIDTHS: [f32; 5] = [330.0, 105.0, 105.0, 74.0, 140.0];
const COL_WIDTH_MIN: f32 = 52.0;
const COL_WIDTH_MAX: f32 = 1200.0;
const AUTO_FIT_CAP: f32 = 760.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SortColumn {
    Name,
    Uncompressed,
    Compressed,
    Ratio,
    Modified,
}

impl SortColumn {
    const ALL: [(SortColumn, &'static str, bool); 5] = [
        (SortColumn::Name, "Name", false),
        (SortColumn::Uncompressed, "Uncompressed", true),
        (SortColumn::Compressed, "Compressed", true),
        (SortColumn::Ratio, "Ratio", true),
        (SortColumn::Modified, "Modified", false),
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArchiveMode {
    Browse,
    CreateNew,
}

enum RowAction {
    QuickView(usize),
    ExtractSingle(usize),
    CopyName(String),
}

pub struct ArchiveModule {
    mode: ArchiveMode,
    current_zip: Option<PathBuf>,
    entries: Vec<ArchiveEntry>,
    filtered_indices: Vec<usize>,
    summary: ArchiveSummary,
    filter_text: String,

    sort_col: SortColumn,
    sort_asc: bool,
    col_widths: [f32; 5],
    table_scroll_x: f32,

    focused_entry_index: Option<usize>,
    checked_entry_indices: HashSet<usize>,

    // Staging / Create New ZIP state
    staging_items: Vec<StagingItem>,
    staging_selected: HashSet<usize>,
    compression_level: ZipCompressionLevel,

    // Dialog / feedback state
    help_dialog_open: bool,
    help_dialog_pos: Option<Pos2>,
    last_error: Option<String>,
}

impl Default for ArchiveModule {
    fn default() -> Self {
        Self::new()
    }
}

impl ArchiveModule {
    pub fn new() -> Self {
        Self {
            mode: ArchiveMode::Browse,
            current_zip: None,
            entries: Vec::new(),
            filtered_indices: Vec::new(),
            summary: ArchiveSummary::default(),
            filter_text: String::new(),
            sort_col: SortColumn::Name,
            sort_asc: true,
            col_widths: DEFAULT_COL_WIDTHS,
            table_scroll_x: 0.0,
            focused_entry_index: None,
            checked_entry_indices: HashSet::new(),
            staging_items: Vec::new(),
            staging_selected: HashSet::new(),
            compression_level: ZipCompressionLevel::Normal,
            help_dialog_open: false,
            help_dialog_pos: None,
            last_error: None,
        }
    }

    fn open_zip_file(&mut self, path: &Path, ctx: &mut ServiceContext) -> Result<(), String> {
        let (entries, summary) = inspect_zip(path)?;
        self.mode = ArchiveMode::Browse;
        self.current_zip = Some(path.to_path_buf());
        self.entries = entries;
        self.summary = summary;
        self.focused_entry_index = None;
        self.checked_entry_indices.clear();
        self.last_error = None;
        self.rebuild_filtered_sorted();

        ctx.settings.add_recent_file(path.to_path_buf());
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        ctx.push_command(ModuleCommand::SetTitle(format!(
            "{name} - OctoKing Archive Manager"
        )));
        Ok(())
    }

    fn prompt_open_zip(&mut self, ctx: &mut ServiceContext) {
        if let Some(path) = ctx.open_file("Open ZIP Archive", &[("ZIP Archives", &["zip"])]) {
            if let Err(err) = self.open_zip_file(&path, ctx) {
                self.last_error = Some(err.clone());
                ctx.notify_error(err);
            }
        }
    }

    fn rebuild_filtered_sorted(&mut self) {
        let needle = self.filter_text.trim().to_ascii_lowercase();
        let mut indices: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                needle.is_empty() || e.name.to_ascii_lowercase().contains(&needle)
            })
            .map(|(vec_idx, _)| vec_idx)
            .collect();

        let sort_col = self.sort_col;
        let sort_asc = self.sort_asc;
        indices.sort_by(|&a, &b| {
            let ea = &self.entries[a];
            let eb = &self.entries[b];
            let ord = match sort_col {
                SortColumn::Name => ea
                    .name
                    .to_ascii_lowercase()
                    .cmp(&eb.name.to_ascii_lowercase())
                    .then_with(|| ea.name.cmp(&eb.name)),
                SortColumn::Uncompressed => ea.uncompressed_size.cmp(&eb.uncompressed_size),
                SortColumn::Compressed => ea.compressed_size.cmp(&eb.compressed_size),
                SortColumn::Ratio => {
                    let ra = compression_saved_percent(ea.uncompressed_size, ea.compressed_size);
                    let rb = compression_saved_percent(eb.uncompressed_size, eb.compressed_size);
                    ra.partial_cmp(&rb).unwrap_or(std::cmp::Ordering::Equal)
                }
                SortColumn::Modified => ea.modified_sort_key.cmp(&eb.modified_sort_key),
            };
            let ordered = if sort_asc { ord } else { ord.reverse() };
            ordered.then_with(|| ea.index.cmp(&eb.index))
        });

        self.filtered_indices = indices;
    }

    fn target_selected_indices(&self) -> Vec<usize> {
        if !self.checked_entry_indices.is_empty() {
            let mut list: Vec<usize> = self.checked_entry_indices.iter().copied().collect();
            list.sort_unstable();
            list
        } else if let Some(idx) = self.focused_entry_index {
            vec![idx]
        } else {
            Vec::new()
        }
    }

    fn extract_all(&mut self, ctx: &mut ServiceContext) {
        let Some(ref zip_path) = self.current_zip else {
            return;
        };
        let Some(dest_dir) = ctx.pick_folder("Extract All Files To...") else {
            return;
        };
        match extract_entries(zip_path, &dest_dir, None) {
            Ok(report) => {
                ctx.notify_info(format!(
                    "Extracted {} file(s) ({}) to '{}'.",
                    report.files_extracted,
                    format_bytes(report.bytes_extracted),
                    dest_dir.display()
                ));
            }
            Err(err) => {
                ctx.notify_error(err);
            }
        }
    }

    fn extract_selected(&mut self, indices: &[usize], ctx: &mut ServiceContext) {
        let Some(ref zip_path) = self.current_zip else {
            return;
        };
        if indices.is_empty() {
            ctx.notify_warn("Select or check at least one entry to extract.");
            return;
        }
        let Some(dest_dir) = ctx.pick_folder("Extract Selected Entries To...") else {
            return;
        };
        match extract_entries(zip_path, &dest_dir, Some(indices)) {
            Ok(report) => {
                ctx.notify_info(format!(
                    "Extracted {} file(s) ({} folder(s), {}) to '{}'.",
                    report.files_extracted,
                    report.dirs_created,
                    format_bytes(report.bytes_extracted),
                    dest_dir.display()
                ));
            }
            Err(err) => {
                ctx.notify_error(err);
            }
        }
    }

    fn quick_view_entry(&mut self, entry_index: usize, ctx: &mut ServiceContext) {
        let Some(ref zip_path) = self.current_zip else {
            return;
        };
        match extract_entry_for_preview(zip_path, entry_index) {
            Ok(preview_path) => match classify_preview_target(&preview_path) {
                PreviewTarget::ImageViewer => {
                    ctx.push_command(ModuleCommand::OpenModule {
                        module_id: "image-viewer".to_string(),
                        file: Some(preview_path),
                    });
                }
                PreviewTarget::Notepad => {
                    ctx.push_command(ModuleCommand::OpenModule {
                        module_id: "notepad".to_string(),
                        file: Some(preview_path),
                    });
                }
                PreviewTarget::External => {
                    ctx.push_command(ModuleCommand::OpenPathExternal(preview_path));
                }
            },
            Err(err) => {
                ctx.notify_error(err);
            }
        }
    }

    fn add_file_to_staging(&mut self, ctx: &mut ServiceContext) {
        if let Some(path) = ctx.open_file("Add File to New ZIP", &[("All Files", &["*"])]) {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "file".to_string());
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            self.push_staging_item(StagingItem {
                source_path: path,
                archive_path: name,
                size,
            });
        }
    }

    fn add_folder_to_staging(&mut self, ctx: &mut ServiceContext) {
        if let Some(folder) = ctx.pick_folder("Add Folder Recursively to New ZIP") {
            match collect_folder_for_staging(&folder) {
                Ok(items) => {
                    let count = items.len();
                    for item in items {
                        self.push_staging_item(item);
                    }
                    if count == 0 {
                        ctx.notify_warn("Selected folder contained no files.");
                    } else {
                        ctx.notify_info(format!("Staged {count} file(s) from '{}'.", folder.display()));
                    }
                }
                Err(err) => ctx.notify_error(err),
            }
        }
    }

    fn push_staging_item(&mut self, item: StagingItem) {
        if let Some(existing) = self
            .staging_items
            .iter_mut()
            .find(|i| i.archive_path.eq_ignore_ascii_case(&item.archive_path))
        {
            *existing = item;
        } else {
            self.staging_items.push(item);
        }
    }

    fn remove_selected_staging(&mut self) {
        if self.staging_selected.is_empty() {
            return;
        }
        let mut idx = 0usize;
        self.staging_items.retain(|_| {
            let keep = !self.staging_selected.contains(&idx);
            idx += 1;
            keep
        });
        self.staging_selected.clear();
    }

    fn build_and_save_zip(&mut self, ctx: &mut ServiceContext) {
        if self.staging_items.is_empty() {
            ctx.notify_warn("Add files or folders before building a ZIP archive.");
            return;
        }
        if let Some(out_path) = ctx.save_file(
            "Build & Save ZIP Archive",
            "archive.zip",
            &[("ZIP Archive (*.zip)", &["zip"])],
        ) {
            match build_zip_from_staging(&self.staging_items, &out_path, self.compression_level) {
                Ok(count) => {
                    ctx.notify_info(format!(
                        "Built '{}' with {count} file(s) ({}).",
                        out_path.display(),
                        self.compression_level.short_label()
                    ));
                    let _ = self.open_zip_file(&out_path, ctx);
                }
                Err(err) => ctx.notify_error(err),
            }
        }
    }

    fn handle_shortcuts(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        if ui.ctx().wants_keyboard_input() {
            return;
        }
        let mut open_dlg = false;
        let mut new_zip = false;
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::CTRL, Key::O) {
                open_dlg = true;
            }
            if i.consume_key(Modifiers::CTRL, Key::N) {
                new_zip = true;
            }
        });
        if open_dlg {
            self.prompt_open_zip(ctx);
        }
        if new_zip {
            self.mode = ArchiveMode::CreateNew;
        }
    }

    fn render_menu_bar(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        let has_zip = self.current_zip.is_some();
        let has_sel = !self.target_selected_indices().is_empty();

        classic_menu_bar(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("Open ZIP...  (Ctrl+O)").clicked() {
                    ui.close_menu();
                    self.prompt_open_zip(ctx);
                }
                if ui.button("Create New ZIP...  (Ctrl+N)").clicked() {
                    ui.close_menu();
                    self.mode = ArchiveMode::CreateNew;
                }
                classic_separator(ui);
                if ui
                    .add_enabled(has_zip, egui::Button::new("Extract All..."))
                    .clicked()
                {
                    ui.close_menu();
                    self.extract_all(ctx);
                }
                if ui
                    .add_enabled(has_zip && has_sel, egui::Button::new("Extract Selected..."))
                    .clicked()
                {
                    ui.close_menu();
                    let sel = self.target_selected_indices();
                    self.extract_selected(&sel, ctx);
                }
                classic_separator(ui);
                if ui
                    .add_enabled(has_zip, egui::Button::new("Open Location"))
                    .clicked()
                {
                    ui.close_menu();
                    if let Some(path) = self.current_zip.clone() {
                        ctx.push_command(ModuleCommand::RevealInFolder(path));
                    }
                }
                classic_separator(ui);
                if ui.button("Close").clicked() {
                    ui.close_menu();
                    ctx.push_command(ModuleCommand::RequestClose);
                }
            });

            ui.menu_button("Edit", |ui| {
                if self.mode == ArchiveMode::Browse {
                    if ui
                        .add_enabled(!self.filtered_indices.is_empty(), egui::Button::new("Check All Visible"))
                        .clicked()
                    {
                        for &vec_idx in &self.filtered_indices {
                            self.checked_entry_indices.insert(self.entries[vec_idx].index);
                        }
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(!self.checked_entry_indices.is_empty(), egui::Button::new("Clear Checks"))
                        .clicked()
                    {
                        self.checked_entry_indices.clear();
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(self.focused_entry_index.is_some(), egui::Button::new("Copy Entry Name"))
                        .clicked()
                    {
                        if let Some(idx) = self.focused_entry_index {
                            if let Some(entry) = self.entries.iter().find(|e| e.index == idx) {
                                let _ = ctx.clipboard_set_text(&entry.name);
                            }
                        }
                        ui.close_menu();
                    }
                } else {
                    if ui.button("Add File...").clicked() {
                        ui.close_menu();
                        self.add_file_to_staging(ctx);
                    }
                    if ui.button("Add Folder...").clicked() {
                        ui.close_menu();
                        self.add_folder_to_staging(ctx);
                    }
                    if ui
                        .add_enabled(!self.staging_selected.is_empty(), egui::Button::new("Remove Selected"))
                        .clicked()
                    {
                        self.remove_selected_staging();
                        ui.close_menu();
                    }
                }
            });

            ui.menu_button("View", |ui| {
                if ui
                    .selectable_label(self.mode == ArchiveMode::Browse, "Browse Archive")
                    .clicked()
                {
                    self.mode = ArchiveMode::Browse;
                    ui.close_menu();
                }
                if ui
                    .selectable_label(self.mode == ArchiveMode::CreateNew, "Create New ZIP (Staging)")
                    .clicked()
                {
                    self.mode = ArchiveMode::CreateNew;
                    ui.close_menu();
                }
                classic_separator(ui);
                if ui.button("Reset Column Widths").clicked() {
                    self.col_widths = DEFAULT_COL_WIDTHS;
                    ui.close_menu();
                }
            });

            ui.menu_button("Help", |ui| {
                if ui.button("Archive Manager Help...").clicked() {
                    self.help_dialog_open = true;
                    ui.close_menu();
                }
                if ui.button("Credits").clicked() {
                    ui.close_menu();
                    ctx.push_command(ModuleCommand::ShowCredits);
                }
            });
        });
    }

    fn render_toolbar(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        let has_zip = self.current_zip.is_some();
        let selected = self.target_selected_indices();
        let can_quick_view = self
            .focused_entry_index
            .and_then(|idx| self.entries.iter().find(|e| e.index == idx))
            .is_some_and(|e| !e.is_dir);

        classic_toolbar_strip(ui, |ui| {
            if classic_button(ui, "Open ZIP...").clicked() {
                self.prompt_open_zip(ctx);
            }

            if classic_toggle_button(
                ui,
                "Create New ZIP...",
                self.mode == ArchiveMode::CreateNew,
            )
            .on_hover_text("Switch between Browse Archive and New ZIP Staging")
            .clicked()
            {
                self.mode = if self.mode == ArchiveMode::CreateNew {
                    ArchiveMode::Browse
                } else {
                    ArchiveMode::CreateNew
                };
            }

            if self.mode == ArchiveMode::Browse {
                classic_vertical_separator(ui);

                ui.add_enabled_ui(has_zip, |ui| {
                    if classic_button(ui, "Extract All...")
                        .on_hover_text("Extract all entries with safe path validation")
                        .clicked()
                    {
                        self.extract_all(ctx);
                    }
                });
                ui.add_enabled_ui(has_zip && !selected.is_empty(), |ui| {
                    if classic_button(ui, "Extract Selected...")
                        .on_hover_text("Extract checked (or selected) entries")
                        .clicked()
                    {
                        self.extract_selected(&selected, ctx);
                    }
                });
                ui.add_enabled_ui(has_zip && can_quick_view, |ui| {
                    if classic_button(ui, "Quick View")
                        .on_hover_text("Preview selected file in Notepad, Image Viewer, or OS")
                        .clicked()
                    {
                        if let Some(idx) = self.focused_entry_index {
                            self.quick_view_entry(idx, ctx);
                        }
                    }
                });
                ui.add_enabled_ui(has_zip, |ui| {
                    if classic_button(ui, "Open Location")
                        .on_hover_text("Reveal ZIP file in folder")
                        .clicked()
                    {
                        if let Some(path) = self.current_zip.clone() {
                            ctx.push_command(ModuleCommand::RevealInFolder(path));
                        }
                    }
                });

                classic_vertical_separator(ui);

                ui.label("Filter:");
                let filter_resp = ui.add(
                    egui::TextEdit::singleline(&mut self.filter_text)
                        .desired_width(150.0)
                        .hint_text("Filter entries..."),
                );
                if filter_resp.changed() {
                    self.rebuild_filtered_sorted();
                }
                if !self.filter_text.is_empty() && classic_button(ui, "Clear").clicked() {
                    self.filter_text.clear();
                    self.rebuild_filtered_sorted();
                }
            } else {
                classic_vertical_separator(ui);

                if classic_button(ui, "Add File...").clicked() {
                    self.add_file_to_staging(ctx);
                }
                if classic_button(ui, "Add Folder...").clicked() {
                    self.add_folder_to_staging(ctx);
                }
                ui.add_enabled_ui(!self.staging_selected.is_empty(), |ui| {
                    if classic_button(ui, "Remove Selected").clicked() {
                        self.remove_selected_staging();
                    }
                });
                ui.add_enabled_ui(!self.staging_items.is_empty(), |ui| {
                    if classic_button(ui, "Clear").clicked() {
                        self.staging_items.clear();
                        self.staging_selected.clear();
                    }
                });

                classic_vertical_separator(ui);

                ui.label("Compression:");
                egui::ComboBox::from_id_salt("archive_comp_level")
                    .selected_text(self.compression_level.short_label())
                    .show_ui(ui, |ui| {
                        for &lvl in ZipCompressionLevel::ALL {
                            ui.selectable_value(&mut self.compression_level, lvl, lvl.label());
                        }
                    });

                ui.add_enabled_ui(!self.staging_items.is_empty(), |ui| {
                    if classic_button(ui, "Build & Save ZIP...").clicked() {
                        self.build_and_save_zip(ctx);
                    }
                });
            }
        });
    }

    fn render_browse_table(&mut self, ui: &mut Ui, ctx: &mut ServiceContext, table_h: f32) {
        let palette = active_palette(ui.ctx());
        let inner_h = (table_h - 8.0).max(80.0);

        bevel_frame_sunken(ui, |ui| {
            ui.set_min_height(inner_h);
            ui.set_max_height(inner_h);
            ui.spacing_mut().item_spacing.y = 1.0;

            let viewport_w = ui.available_width().max(240.0);
            let cols_total_w: f32 = self.col_widths.iter().sum();
            let strip_w = cols_total_w.max(viewport_w).max(cols_total_w + 4.0);

            let mut clicked_col: Option<SortColumn> = None;
            let mut auto_fit_col: Option<usize> = None;
            let mut dragging_guide_x: Option<f32> = None;

            // Header strip synced horizontally with ScrollArea::both
            egui::ScrollArea::horizontal()
                .id_salt("archive_header_hscroll")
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
                    for (col_idx, &(col, label, _)) in SortColumn::ALL.iter().enumerate() {
                        let w = self.col_widths[col_idx];
                        let col_rect =
                            Rect::from_min_size(Pos2::new(x, hdr_strip_rect.top()), Vec2::new(w, 20.0));

                        let click_left = col_rect.left() + if col_idx == 0 { 0.0 } else { 3.0 };
                        let click_right = (col_rect.right() - 3.0).max(click_left + 4.0);
                        let click_rect = Rect::from_min_max(
                            Pos2::new(click_left, col_rect.top()),
                            Pos2::new(click_right, col_rect.bottom()),
                        );
                        let hdr_resp = ui.interact(
                            click_rect,
                            ui.id().with(("archive_col_hdr", col_idx)),
                            Sense::click(),
                        );

                        let split_rect = Rect::from_min_max(
                            Pos2::new(col_rect.right() - 3.0, col_rect.top()),
                            Pos2::new(col_rect.right() + 3.0, col_rect.bottom()),
                        );
                        let split_resp = ui.interact(
                            split_rect,
                            ui.id().with(("archive_col_split", col_idx)),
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
                            draw_bevel_rect(ui.painter(), col_rect, !pressed, &palette);

                            let text = if self.sort_col == col {
                                let marker = if self.sort_asc { " ^" } else { " v" };
                                format!("{label}{marker}")
                            } else {
                                label.to_string()
                            };
                            let font = egui::TextStyle::Small.resolve(ui.style());
                            let galley =
                                ui.painter().layout_no_wrap(text, font, palette.text_primary);
                            let clipped = ui.painter().with_clip_rect(col_rect.shrink(3.0));
                            let pos = Pos2::new(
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
                                    Pos2::new(col_rect.right(), col_rect.top() + 2.0),
                                    Pos2::new(col_rect.right(), col_rect.bottom() - 2.0),
                                ],
                                Stroke::new(2.0_f32, palette.selection_bg),
                            );
                        }
                        if split_resp.dragged() {
                            self.col_widths[col_idx] = (self.col_widths[col_idx]
                                + split_resp.drag_delta().x)
                                .clamp(COL_WIDTH_MIN, COL_WIDTH_MAX);
                            dragging_guide_x = Some(col_rect.right());
                        }
                        if split_resp.double_clicked() {
                            auto_fit_col = Some(col_idx);
                        }

                        x += w;
                    }

                    if x < hdr_strip_rect.right() {
                        let filler = Rect::from_min_max(
                            Pos2::new(x, hdr_strip_rect.top()),
                            Pos2::new(hdr_strip_rect.right(), hdr_strip_rect.bottom()),
                        );
                        ui.painter()
                            .rect_filled(filler, CornerRadius::ZERO, palette.panel_bg);
                        draw_bevel_rect(ui.painter(), filler, true, &palette);
                    }
                });

            if let Some(col) = clicked_col {
                if self.sort_col == col {
                    self.sort_asc = !self.sort_asc;
                } else {
                    self.sort_col = col;
                    self.sort_asc = true;
                }
                self.rebuild_filtered_sorted();
            }

            if self.current_zip.is_none() {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    let msg = self
                        .last_error
                        .as_deref()
                        .unwrap_or("Open a .zip archive, drop one here, or click 'Create New ZIP...'.");
                    ui.label(RichText::new(msg).color(palette.text_muted));
                });
                return;
            }

            let row_height = 20.0;
            let total_rows = self.filtered_indices.len();
            let body_avail_h = ui.available_height().max(40.0);
            let mut pending_action: Option<RowAction> = None;

            let scroll_out = egui::ScrollArea::both()
                .id_salt("archive_entries_scroll")
                .auto_shrink([false, false])
                .max_height(body_avail_h)
                .show_rows(ui, row_height, total_rows, |ui, row_range| {
                    ui.set_min_width(strip_w);
                    let font = egui::TextStyle::Body.resolve(ui.style());

                    for row_pos in row_range {
                        let vec_idx = self.filtered_indices[row_pos];
                        let entry = &self.entries[vec_idx];
                        let entry_idx = entry.index;
                        let is_focused = self.focused_entry_index == Some(entry_idx);
                        let is_checked = self.checked_entry_indices.contains(&entry_idx);

                        let (row_rect, row_resp) =
                            ui.allocate_exact_size(Vec2::new(strip_w, row_height), Sense::click());

                        // Checkbox rect inside column 0 left side
                        let check_rect = Rect::from_min_size(
                            Pos2::new(row_rect.left() + 5.0, row_rect.center().y - 6.0),
                            Vec2::splat(12.0),
                        );
                        let check_resp = ui.interact(
                            check_rect.expand(2.0),
                            ui.id().with(("archive_row_chk", entry_idx)),
                            Sense::click(),
                        );

                        if ui.is_rect_visible(row_rect) {
                            let bg = if is_focused {
                                palette.selection_bg
                            } else if row_pos % 2 == 1 {
                                palette.panel_bg_alt.linear_multiply(0.98)
                            } else {
                                palette.surface_bg
                            };
                            let fg = if is_focused {
                                palette.selection_text
                            } else {
                                palette.text_primary
                            };

                            ui.painter().rect_filled(row_rect, CornerRadius::ZERO, bg);

                            // Paint Win98 sunken checkbox
                            ui.painter()
                                .rect_filled(check_rect, CornerRadius::ZERO, palette.surface_bg);
                            draw_bevel_rect(ui.painter(), check_rect, false, &palette);
                            if is_checked {
                                let p1 = Pos2::new(check_rect.left() + 2.5, check_rect.center().y);
                                let p2 = Pos2::new(check_rect.center().x - 0.5, check_rect.bottom() - 3.0);
                                let p3 = Pos2::new(check_rect.right() - 2.5, check_rect.top() + 3.0);
                                ui.painter().line_segment(
                                    [p1, p2],
                                    Stroke::new(1.8_f32, palette.text_primary),
                                );
                                ui.painter().line_segment(
                                    [p2, p3],
                                    Stroke::new(1.8_f32, palette.text_primary),
                                );
                            }

                            let uncomp_str = if entry.is_dir {
                                "<DIR>".to_string()
                            } else {
                                format_bytes(entry.uncompressed_size)
                            };
                            let comp_str = if entry.is_dir {
                                "-".to_string()
                            } else {
                                format_bytes(entry.compressed_size)
                            };
                            let ratio_str = format_ratio_cell(
                                entry.uncompressed_size,
                                entry.compressed_size,
                                entry.is_dir,
                            );

                            let cells = [
                                (entry.name.as_str(), false),
                                (uncomp_str.as_str(), true),
                                (comp_str.as_str(), true),
                                (ratio_str.as_str(), true),
                                (entry.modified_display.as_str(), false),
                            ];

                            let mut col_x = row_rect.left();
                            for (col_idx, (text, right_align)) in cells.into_iter().enumerate() {
                                let col_w = self.col_widths[col_idx];
                                let left_pad = if col_idx == 0 { 22.0 } else { 5.0 };
                                let right_pad = if right_align { 6.0 } else { 4.0 };
                                let cell_rect = Rect::from_min_max(
                                    Pos2::new(col_x + left_pad, row_rect.top()),
                                    Pos2::new(
                                        (col_x + col_w - right_pad).max(col_x + left_pad + 8.0),
                                        row_rect.bottom(),
                                    ),
                                );
                                let galley = ui.painter().layout_no_wrap(
                                    text.to_string(),
                                    font.clone(),
                                    fg,
                                );
                                let pos_x = if right_align {
                                    (cell_rect.right() - galley.size().x).max(cell_rect.left())
                                } else {
                                    cell_rect.left()
                                };
                                let pos = Pos2::new(pos_x, cell_rect.center().y - galley.size().y * 0.5);
                                ui.painter()
                                    .with_clip_rect(cell_rect)
                                    .galley(pos, galley, fg);

                                col_x += col_w;
                            }
                        }

                        if check_resp.clicked() {
                            if is_checked {
                                self.checked_entry_indices.remove(&entry_idx);
                            } else {
                                self.checked_entry_indices.insert(entry_idx);
                            }
                            self.focused_entry_index = Some(entry_idx);
                        } else if row_resp.clicked() {
                            self.focused_entry_index = Some(entry_idx);
                        }

                        if row_resp.double_clicked() && !entry.is_dir {
                            self.focused_entry_index = Some(entry_idx);
                            pending_action = Some(RowAction::QuickView(entry_idx));
                        }

                        let entry_name_owned = entry.name.clone();
                        let entry_is_dir = entry.is_dir;
                        let tooltip = format!(
                            "{}\nUncompressed: {} | Compressed: {} | Ratio: {} | Method: {} | CRC32: {:08X}",
                            entry.name,
                            format_bytes(entry.uncompressed_size),
                            format_bytes(entry.compressed_size),
                            format_ratio_cell(entry.uncompressed_size, entry.compressed_size, entry.is_dir),
                            entry.compression_method,
                            entry.crc32
                        );
                        let row_resp = row_resp.on_hover_text(tooltip);

                        row_resp.context_menu(|ui| {
                            self.focused_entry_index = Some(entry_idx);
                            if ui
                                .add_enabled(!entry_is_dir, egui::Button::new("Quick View"))
                                .clicked()
                            {
                                pending_action = Some(RowAction::QuickView(entry_idx));
                                ui.close_menu();
                            }
                            if ui.button("Extract Selected...").clicked() {
                                pending_action = Some(RowAction::ExtractSingle(entry_idx));
                                ui.close_menu();
                            }
                            if ui.button("Copy Entry Name").clicked() {
                                pending_action = Some(RowAction::CopyName(entry_name_owned.clone()));
                                ui.close_menu();
                            }
                        });
                    }
                });

            self.table_scroll_x = scroll_out.state.offset.x;

            if let Some(guide_x) = dragging_guide_x {
                let top = scroll_out.inner_rect.top();
                let bot = scroll_out.inner_rect.bottom();
                ui.painter().line_segment(
                    [Pos2::new(guide_x, top), Pos2::new(guide_x, bot)],
                    Stroke::new(1.0_f32, palette.selection_bg),
                );
            }

            if let Some(col_idx) = auto_fit_col {
                self.auto_fit_column(ui, col_idx);
            }

            if let Some(action) = pending_action {
                match action {
                    RowAction::QuickView(idx) => self.quick_view_entry(idx, ctx),
                    RowAction::ExtractSingle(idx) => {
                        let sel = if self.checked_entry_indices.contains(&idx) {
                            self.target_selected_indices()
                        } else {
                            vec![idx]
                        };
                        self.extract_selected(&sel, ctx);
                    }
                    RowAction::CopyName(name) => match ctx.clipboard_set_text(&name) {
                        Ok(()) => ctx.notify_info(format!("Copied '{name}'")),
                        Err(err) => ctx.notify_error(err),
                    },
                }
            }
        });
    }

    fn auto_fit_column(&mut self, ui: &Ui, col_idx: usize) {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let hdr_font = egui::TextStyle::Small.resolve(ui.style());
        let hdr_text = SortColumn::ALL[col_idx].1;
        let mut max_w = ui
            .painter()
            .layout_no_wrap(format!("{hdr_text} ^"), hdr_font, Color32::BLACK)
            .size()
            .x
            + 16.0;

        for &vec_idx in self.filtered_indices.iter().take(500) {
            let e = &self.entries[vec_idx];
            let cell = match col_idx {
                0 => e.name.clone(),
                1 => {
                    if e.is_dir {
                        "<DIR>".to_string()
                    } else {
                        format_bytes(e.uncompressed_size)
                    }
                }
                2 => {
                    if e.is_dir {
                        "-".to_string()
                    } else {
                        format_bytes(e.compressed_size)
                    }
                }
                3 => format_ratio_cell(e.uncompressed_size, e.compressed_size, e.is_dir),
                _ => e.modified_display.clone(),
            };
            let w = ui
                .painter()
                .layout_no_wrap(cell, font.clone(), Color32::BLACK)
                .size()
                .x
                + if col_idx == 0 { 30.0 } else { 14.0 };
            if w > max_w {
                max_w = w;
            }
        }
        self.col_widths[col_idx] = max_w.clamp(COL_WIDTH_MIN, AUTO_FIT_CAP);
    }

    fn render_staging_view(&mut self, ui: &mut Ui, table_h: f32) {
        let palette = active_palette(ui.ctx());
        let inner_h = (table_h - 8.0).max(80.0);

        bevel_frame_sunken(ui, |ui| {
            ui.set_min_height(inner_h);
            ui.set_max_height(inner_h);

            ui.horizontal(|ui| {
                ui.label(RichText::new("New ZIP Staging Area").strong());
                ui.label(
                    RichText::new(format!(
                        "({} file(s), {} total)",
                        self.staging_items.len(),
                        format_bytes(self.staging_items.iter().map(|i| i.size).sum())
                    ))
                    .small()
                    .color(palette.text_muted),
                );
            });
            classic_separator(ui);

            if self.staging_items.is_empty() {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new(
                            "Click 'Add File...' or 'Add Folder...', choose compression level, then 'Build & Save ZIP...'.",
                        )
                        .color(palette.text_muted),
                    );
                });
                return;
            }

            let row_h = 20.0;
            let total = self.staging_items.len();
            egui::ScrollArea::both()
                .id_salt("archive_staging_scroll")
                .auto_shrink([false, false])
                .max_height(ui.available_height().max(40.0))
                .show_rows(ui, row_h, total, |ui, range| {
                    let w = ui.available_width().max(320.0);
                    for idx in range {
                        let item = &self.staging_items[idx];
                        let selected = self.staging_selected.contains(&idx);
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, row_h), Sense::click());

                        if ui.is_rect_visible(rect) {
                            let bg = if selected {
                                palette.selection_bg
                            } else if idx % 2 == 1 {
                                palette.panel_bg_alt.linear_multiply(0.98)
                            } else {
                                palette.surface_bg
                            };
                            let fg = if selected {
                                palette.selection_text
                            } else {
                                palette.text_primary
                            };
                            ui.painter().rect_filled(rect, CornerRadius::ZERO, bg);

                            let font = egui::TextStyle::Body.resolve(ui.style());
                            let size_label = format_bytes(item.size);
                            ui.painter().text(
                                Pos2::new(rect.left() + 6.0, rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                &item.archive_path,
                                font.clone(),
                                fg,
                            );
                            ui.painter().text(
                                Pos2::new(rect.right() - 8.0, rect.center().y),
                                egui::Align2::RIGHT_CENTER,
                                &size_label,
                                font,
                                fg,
                            );
                        }

                        if resp.clicked() {
                            if selected {
                                self.staging_selected.remove(&idx);
                            } else {
                                self.staging_selected.insert(idx);
                            }
                        }
                        resp.on_hover_text(format!("Source: {}", item.source_path.display()));
                    }
                });
        });
    }

    fn render_status_bar(&self, ui: &mut Ui) {
        classic_status_bar(ui, |ui| {
            if self.mode == ArchiveMode::CreateNew {
                let total_bytes: u64 = self.staging_items.iter().map(|i| i.size).sum();
                classic_status_pane(ui, "Staging Mode", 96.0);
                classic_status_pane(
                    ui,
                    &format!("{} staged file(s)", self.staging_items.len()),
                    115.0,
                );
                classic_status_pane(
                    ui,
                    &format!("Level: {}", self.compression_level.short_label()),
                    110.0,
                );
                let rem = (ui.available_width() - 4.0).max(80.0);
                classic_status_pane(ui, &format!("Total raw: {}", format_bytes(total_bytes)), rem);
                return;
            }

            let files_str = format!("{} files", self.summary.file_count);
            let folders_str = format!("{} folders", self.summary.folder_count);
            let saved = compression_saved_percent(
                self.summary.total_uncompressed,
                self.summary.total_compressed,
            );
            let ratio_summary = if self.current_zip.is_some() {
                format!(
                    "{} -> {} ({:.1}% saved)",
                    format_bytes(self.summary.total_uncompressed),
                    format_bytes(self.summary.total_compressed),
                    saved
                )
            } else {
                "No archive loaded".to_string()
            };

            classic_status_pane(ui, &files_str, 78.0);
            classic_status_pane(ui, &folders_str, 86.0);
            if !self.checked_entry_indices.is_empty() {
                classic_status_pane(
                    ui,
                    &format!("{} checked", self.checked_entry_indices.len()),
                    84.0,
                );
            }
            let rem = (ui.available_width() - 4.0).max(100.0);
            classic_status_pane(ui, &ratio_summary, rem);
        });
    }

    fn render_help_dialog(&mut self, ctx: &egui::Context, base_id: Id) {
        if !self.help_dialog_open {
            return;
        }
        let palette = active_palette(ctx);
        let screen = ctx.screen_rect();
        let size = Vec2::new(360.0_f32.min((screen.width() - 16.0).max(220.0)), 220.0);
        let pos = *self
            .help_dialog_pos
            .get_or_insert_with(|| screen.center() - size * 0.5);
        let mut close = false;

        egui::Area::new(base_id.with("archive_help_dlg"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                let rect = Rect::from_min_size(pos, size);
                ui.set_min_size(size);
                ui.set_max_size(size);
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, palette.panel_bg);

                let title_rect = Rect::from_min_size(
                    rect.min + Vec2::new(3.0, 3.0),
                    Vec2::new(rect.width() - 6.0, 22.0),
                );
                ui.painter()
                    .rect_filled(title_rect, CornerRadius::ZERO, palette.title_active_start);
                ui.painter().text(
                    Pos2::new(title_rect.left() + 6.0, title_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    "OctoKing Archive Manager",
                    egui::TextStyle::Body.resolve(ui.style()),
                    palette.title_active_text,
                );

                let body = Rect::from_min_max(
                    Pos2::new(rect.left() + 10.0, title_rect.bottom() + 8.0),
                    Pos2::new(rect.right() - 10.0, rect.bottom() - 10.0),
                );
                ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
                    ui.label("Browse, safely extract, and build ZIP archives:");
                    ui.add_space(4.0);
                    ui.label("• Click column headers to sort; drag dividers to resize.");
                    ui.label("• Double-click any column divider to auto-fit width.");
                    ui.label("• Double-click or right-click a file for Quick View.");
                    ui.label("• Use Create New ZIP... to stage files & folders.");
                    ui.label("• Strict path traversal (..) protection on extraction.");
                    ui.add_space(10.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                        if classic_button(ui, "OK").clicked() {
                            close = true;
                        }
                    });
                });

                draw_bevel_rect(ui.painter(), rect, true, &palette);
            });

        if close {
            self.help_dialog_open = false;
        }
    }
}

impl OctoModule for ArchiveModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "archive",
            name: "OctoKing Archive Manager",
            description: "Classic ZIP archive browser, extractor, and compressor.",
            category: ModuleCategory::SystemTools,
            icon: IconId::Archive,
            default_size: [820.0, 560.0],
            supported_extensions: &["zip"],
        }
    }

    fn on_open_file(&mut self, path: &Path, ctx: &mut ServiceContext) -> Result<(), String> {
        let res = self.open_zip_file(path, ctx);
        if let Err(ref err) = res {
            self.last_error = Some(err.clone());
            ctx.notify_error(err.clone());
        }
        res
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        self.handle_shortcuts(ui, ctx);
        self.render_menu_bar(ui, ctx);
        self.render_toolbar(ui, ctx);

        let status_h = 26.0;
        let table_h = (ui.available_height() - status_h - 4.0).max(100.0);
        match self.mode {
            ArchiveMode::Browse => self.render_browse_table(ui, ctx, table_h),
            ArchiveMode::CreateNew => self.render_staging_view(ui, table_h),
        }

        self.render_status_bar(ui);
        self.render_help_dialog(ui.ctx(), ui.id());
    }
}

#[cfg(test)]
mod tests {
    use super::zip_ops::*;
    use std::fs::{self, File};
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    fn make_temp_dir(label: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("octoking_zip_test_{label}_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn create_inspect_and_extract_roundtrip() {
        let dir = make_temp_dir("roundtrip");
        let src_dir = dir.join("src");
        let nested_dir = src_dir.join("sub");
        fs::create_dir_all(&nested_dir).unwrap();

        let file_a = src_dir.join("hello.txt");
        let file_b = nested_dir.join("data.json");
        let payload_a = b"Hello OctoKing! Repeated text Repeated text Repeated text.";
        let payload_b = br#"{"ok":true,"count":42}"#;
        fs::write(&file_a, payload_a).unwrap();
        fs::write(&file_b, payload_b).unwrap();

        let staging = vec![
            StagingItem {
                source_path: file_a,
                archive_path: "hello.txt".to_string(),
                size: payload_a.len() as u64,
            },
            StagingItem {
                source_path: file_b,
                archive_path: "sub/data.json".to_string(),
                size: payload_b.len() as u64,
            },
        ];

        let zip_path = dir.join("bundle.zip");
        let count = build_zip_from_staging(&staging, &zip_path, ZipCompressionLevel::Best).unwrap();
        assert_eq!(count, 2);

        let (entries, summary) = inspect_zip(&zip_path).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(summary.file_count, 2);
        assert_eq!(
            summary.total_uncompressed,
            (payload_a.len() + payload_b.len()) as u64
        );

        let out_dir = dir.join("extracted");
        let report = extract_entries(&zip_path, &out_dir, None).unwrap();
        assert_eq!(report.files_extracted, 2);
        assert_eq!(fs::read(out_dir.join("hello.txt")).unwrap(), payload_a);
        assert_eq!(fs::read(out_dir.join("sub/data.json")).unwrap(), payload_b);

        // Selected extraction of entry #1 only
        let out_sel = dir.join("extracted_sel");
        let sel_report = extract_entries(&zip_path, &out_sel, Some(&[1])).unwrap();
        assert_eq!(sel_report.files_extracted, 1);
        assert!(!out_sel.join("hello.txt").exists());
        assert_eq!(fs::read(out_sel.join("sub/data.json")).unwrap(), payload_b);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn zip_slip_path_traversal_is_rejected() {
        assert!(sanitize_archive_rel_path("../evil.txt").is_err());
        assert!(sanitize_archive_rel_path("sub/../../evil.txt").is_err());
        assert!(sanitize_archive_rel_path("/etc/passwd").is_err());
        assert!(sanitize_archive_rel_path(r"\windows\system32\bad.dll").is_err());
        assert!(sanitize_archive_rel_path("C:evil.txt").is_err());
        assert!(sanitize_archive_rel_path("file.txt:ads").is_err());
        assert_eq!(
            sanitize_archive_rel_path("docs/readme.md").unwrap(),
            PathBuf::from("docs").join("readme.md")
        );

        // Also test actual malicious ZIP extraction fails strictly
        let dir = make_temp_dir("zipslip");
        let bad_zip = dir.join("evil.zip");
        {
            let file = File::create(&bad_zip).unwrap();
            let mut zw = ZipWriter::new(file);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            zw.start_file("../escaped.txt", opts).unwrap();
            zw.write_all(b"pwned").unwrap();
            zw.finish().unwrap();
        }

        let extract_dir = dir.join("safe_dest");
        let res = extract_entries(&bad_zip, &extract_dir, None);
        assert!(res.is_err());
        assert!(!dir.join("escaped.txt").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn compression_ratio_and_preview_helpers() {
        assert!((compression_saved_percent(1000, 250) - 75.0).abs() < 1e-6);
        assert!((compression_saved_percent(0, 0) - 0.0).abs() < 1e-6);
        assert_eq!(format_ratio_cell(1000, 250, false), "75.0%");
        assert_eq!(format_ratio_cell(1000, 250, true), "-");

        assert_eq!(sanitize_preview_filename("folder/photo.png").unwrap(), "photo.png");
        assert!(sanitize_preview_filename("../../evil.png").is_err());
        assert_eq!(classify_preview_target(Path::new("pic.webp")), PreviewTarget::ImageViewer);
        assert_eq!(classify_preview_target(Path::new("main.rs")), PreviewTarget::Notepad);
        assert_eq!(classify_preview_target(Path::new("app.exe")), PreviewTarget::External);
    }
}
