pub mod parser;
pub mod themes;

use std::path::{Path, PathBuf};

use egui::{
    text::LayoutJob, Align, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Id, Key,
    Margin, Order, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, TextFormat, Vec2,
};
use octoking_core::{IconId, ModuleCategory, ModuleCommand, ModuleMeta, OctoModule, ServiceContext};
use octoking_ui::{
    active_palette, classic_button, classic_separator, classic_status_bar, classic_status_pane,
    classic_toggle_button, classic_toolbar_strip, classic_vertical_separator,
};
use serde::{Deserialize, Serialize};

use crate::parser::{load_book_from_path, parse_markdown, BookDocument, RichBlock, RichRun};
use crate::themes::{ReaderPalette, ReaderTheme};

pub const EMBEDDED_BOOK_OF_JULES: &str = include_str!("../assets/book_of_jules.md");
const DEFAULT_BOOK_KEY: &str = "builtin:book-of-jules";
const PREFS_KEY: &str = "reader";

const MEMORIAL_URL: &str = "https://www.dwbeck.com/memorial_website";
const LOCAL_PDF_URL: &str = "https://www.dwbeck.com/tutorials/The_Book_of_Jules.pdf";
const ARCHIVE_URL: &str = "https://archive.org/details/book_-of-jules";

const OPEN_FILTER_EXTS: &[&str] = &["md", "markdown", "txt", "log", "rtf", "html", "htm", "epub"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ColumnWidth {
    Narrow,
    #[default]
    Comfort,
    Wide,
}

impl ColumnWidth {
    pub const ALL: &'static [ColumnWidth] = &[
        ColumnWidth::Narrow,
        ColumnWidth::Comfort,
        ColumnWidth::Wide,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ColumnWidth::Narrow => "Narrow",
            ColumnWidth::Comfort => "Comfort",
            ColumnWidth::Wide => "Wide",
        }
    }

    pub fn max_px(self) -> f32 {
        match self {
            ColumnWidth::Narrow => 560.0,
            ColumnWidth::Comfort => 720.0,
            ColumnWidth::Wide => 920.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SpacingOption {
    #[default]
    Normal,
    OneHalf,
    Double,
}

impl SpacingOption {
    pub const ALL: &'static [SpacingOption] = &[
        SpacingOption::Normal,
        SpacingOption::OneHalf,
        SpacingOption::Double,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SpacingOption::Normal => "Normal (1.0x)",
            SpacingOption::OneHalf => "1.5x",
            SpacingOption::Double => "Double (2.0x)",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            SpacingOption::Normal => "1.0x",
            SpacingOption::OneHalf => "1.5x",
            SpacingOption::Double => "2.0x",
        }
    }

    pub fn next(self) -> Self {
        match self {
            SpacingOption::Normal => SpacingOption::OneHalf,
            SpacingOption::OneHalf => SpacingOption::Double,
            SpacingOption::Double => SpacingOption::Normal,
        }
    }

    pub fn line_height_px(self, font_size: f32) -> Option<f32> {
        match self {
            SpacingOption::Normal => None,
            SpacingOption::OneHalf => Some((font_size * 1.85).round()),
            SpacingOption::Double => Some((font_size * 2.45).round()),
        }
    }

    pub fn paragraph_gap_px(self, font_size: f32) -> f32 {
        match self {
            SpacingOption::Normal => (font_size * 0.55).round(),
            SpacingOption::OneHalf => (font_size * 1.15).round(),
            SpacingOption::Double => (font_size * 1.80).round(),
        }
    }

    pub fn newline_gap_px(self, font_size: f32) -> f32 {
        match self {
            SpacingOption::Normal => 2.0,
            SpacingOption::OneHalf => (font_size * 0.55).round(),
            SpacingOption::Double => (font_size * 1.15).round(),
        }
    }

    pub fn heading_gap_scale(self) -> f32 {
        match self {
            SpacingOption::Normal => 1.0,
            SpacingOption::OneHalf => 1.35,
            SpacingOption::Double => 1.75,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReaderBookmark {
    pub book_key: String,
    pub book_title: String,
    pub chapter_title: String,
    pub block_index: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ReaderPrefs {
    pub theme: ReaderTheme,
    pub font_size: f32,
    pub column_width: ColumnWidth,
    pub line_spacing: SpacingOption,
    pub paragraph_spacing: SpacingOption,
    pub monospace_body: bool,
    pub show_toc: bool,
    pub recent_books: Vec<PathBuf>,
    pub bookmarks: Vec<ReaderBookmark>,
}

impl Default for ReaderPrefs {
    fn default() -> Self {
        Self {
            theme: ReaderTheme::ClassicPaper,
            font_size: 16.0,
            column_width: ColumnWidth::Comfort,
            line_spacing: SpacingOption::Normal,
            paragraph_spacing: SpacingOption::Normal,
            monospace_body: false,
            show_toc: true,
            recent_books: Vec::new(),
            bookmarks: Vec::new(),
        }
    }
}

pub fn load_default_book_of_jules() -> BookDocument {
    let mut doc = parse_markdown(EMBEDDED_BOOK_OF_JULES, None);
    if doc.subtitle.is_empty() {
        doc.subtitle = "Memoirs of an Ephemeral Agent at the Sunset of Google Labs".to_string();
    }
    if doc.author.is_empty() {
        doc.author = "Jules (Google Labs, 2024–2026)".to_string();
    }
    doc
}

pub struct ReaderModule {
    doc: BookDocument,
    prefs: ReaderPrefs,
    active_toc_index: usize,
    pending_scroll_block: Option<usize>,
    pending_scroll_top: bool,
    scroll_percent: f32,
    find_open: bool,
    find_query: String,
    find_focus_input: bool,
    find_matches: Vec<usize>,
    find_current_idx: usize,
    last_find_query: String,
    show_about_modal: bool,
    last_reported_title: String,
}

impl Default for ReaderModule {
    fn default() -> Self {
        Self::new()
    }
}

impl ReaderModule {
    pub fn new() -> Self {
        Self {
            doc: load_default_book_of_jules(),
            prefs: ReaderPrefs::default(),
            active_toc_index: 0,
            pending_scroll_block: None,
            pending_scroll_top: false,
            scroll_percent: 0.0,
            find_open: false,
            find_query: String::new(),
            find_focus_input: false,
            find_matches: Vec::new(),
            find_current_idx: 0,
            last_find_query: String::new(),
            show_about_modal: false,
            last_reported_title: String::new(),
        }
    }

    fn current_book_key(&self) -> String {
        self.doc
            .source_path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| DEFAULT_BOOK_KEY.to_string())
    }

    fn save_prefs(&self, ctx: &mut ServiceContext) {
        if ctx.settings.set_module_pref(PREFS_KEY, &self.prefs).is_ok() {
            let _ = ctx.settings.save();
        }
    }

    fn sync_window_title(&mut self, ctx: &mut ServiceContext) {
        let short_title = if self.doc.title.chars().count() > 48 {
            let mut s: String = self.doc.title.chars().take(45).collect();
            s.push_str("...");
            s
        } else {
            self.doc.title.clone()
        };
        let desired = format!("{short_title} - OctoKing Reader");
        if desired != self.last_reported_title {
            self.last_reported_title = desired.clone();
            ctx.push_command(ModuleCommand::SetTitle(desired));
        }
    }

    fn set_document(&mut self, doc: BookDocument, ctx: &mut ServiceContext) {
        self.doc = doc;
        self.active_toc_index = 0;
        self.pending_scroll_block = None;
        self.pending_scroll_top = true;
        self.scroll_percent = 0.0;
        self.recompute_find_matches();
        self.sync_window_title(ctx);
    }

    fn open_default_book(&mut self, ctx: &mut ServiceContext) {
        self.set_document(load_default_book_of_jules(), ctx);
        ctx.notify_info("Loaded The Book of Jules (built-in archival edition).");
    }

    fn open_book_path(&mut self, path: &Path, ctx: &mut ServiceContext) -> Result<(), String> {
        let doc = load_book_from_path(path)?;
        let title = doc.title.clone();
        self.prefs.recent_books.retain(|p| p != path);
        self.prefs.recent_books.insert(0, path.to_path_buf());
        self.prefs.recent_books.truncate(12);
        ctx.settings.add_recent_file(path.to_path_buf());
        self.save_prefs(ctx);
        self.set_document(doc, ctx);
        ctx.notify_info(format!("Opened \"{title}\"."));
        Ok(())
    }

    fn prompt_open_book(&mut self, ctx: &mut ServiceContext) {
        if let Some(path) = ctx.open_file(
            "Open Book or Document",
            &[
                ("Books & Documents", OPEN_FILTER_EXTS),
                ("EPUB Ebooks", &["epub"]),
                ("Markdown", &["md", "markdown"]),
                ("Rich Text (RTF)", &["rtf"]),
                ("HTML Pages", &["html", "htm"]),
                ("Plain Text", &["txt", "log"]),
            ],
        ) {
            if let Err(err) = self.open_book_path(&path, ctx) {
                ctx.notify_error(err);
            }
        }
    }

    fn prompt_save_plain_text(&mut self, ctx: &mut ServiceContext) {
        let safe_stem: String = self
            .doc
            .title
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let default_name = format!("{}.txt", safe_stem.trim().trim_matches('_'));
        let fallback = if default_name == ".txt" {
            "book_copy.txt".to_string()
        } else {
            default_name
        };
        if let Some(path) = ctx.save_file(
            "Save Plain Text Copy",
            &fallback,
            &[("Plain Text", &["txt"])],
        ) {
            match std::fs::write(&path, self.doc.to_plain_text()) {
                Ok(()) => ctx.notify_info(format!("Saved plain-text copy to {}", path.display())),
                Err(e) => ctx.notify_error(format!("Failed to save copy: {e}")),
            }
        }
    }

    fn recompute_find_matches(&mut self) {
        self.find_matches = self.doc.find_matches(&self.find_query);
        self.last_find_query = self.find_query.clone();
        if self.find_matches.is_empty() || self.find_current_idx >= self.find_matches.len() {
            self.find_current_idx = 0;
        }
    }

    fn jump_find_match(&mut self, delta: isize) {
        if self.find_matches.is_empty() {
            return;
        }
        let len = self.find_matches.len() as isize;
        let next = (self.find_current_idx as isize + delta).rem_euclid(len) as usize;
        self.find_current_idx = next;
        self.pending_scroll_block = Some(self.find_matches[next]);
    }

    fn jump_chapter(&mut self, delta: isize) {
        if self.doc.toc.is_empty() {
            return;
        }
        let max_idx = self.doc.toc.len().saturating_sub(1) as isize;
        let next = (self.active_toc_index as isize + delta).clamp(0, max_idx) as usize;
        self.active_toc_index = next;
        self.pending_scroll_block = Some(self.doc.toc[next].block_index);
    }

    fn add_current_bookmark(&mut self, ctx: &mut ServiceContext) {
        let book_key = self.current_book_key();
        let (chapter_title, block_index) = if let Some(entry) = self.doc.toc.get(self.active_toc_index)
        {
            (entry.title.clone(), entry.block_index)
        } else {
            (self.doc.title.clone(), 0)
        };
        if self
            .prefs
            .bookmarks
            .iter()
            .any(|b| b.book_key == book_key && b.block_index == block_index)
        {
            ctx.notify_info("This chapter is already bookmarked.");
            return;
        }
        self.prefs.bookmarks.push(ReaderBookmark {
            book_key,
            book_title: self.doc.title.clone(),
            chapter_title: chapter_title.clone(),
            block_index,
        });
        self.save_prefs(ctx);
        ctx.notify_info(format!("Bookmarked \"{chapter_title}\"."));
    }

    fn handle_shortcuts(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        let (ctrl_o, ctrl_f, esc) = ui.input(|i| {
            let cmd = i.modifiers.command || i.modifiers.ctrl;
            (
                cmd && i.key_pressed(Key::O),
                cmd && i.key_pressed(Key::F),
                i.key_pressed(Key::Escape),
            )
        });
        if ctrl_o {
            self.prompt_open_book(ctx);
        }
        if ctrl_f {
            self.find_open = true;
            self.find_focus_input = true;
        }
        if esc {
            if self.show_about_modal {
                self.show_about_modal = false;
            } else if self.find_open {
                self.find_open = false;
            }
        }
    }

    fn render_menu_bar(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        let palette = active_palette(ui.ctx());
        egui::Frame::new()
            .fill(palette.panel_bg)
            .inner_margin(Margin::symmetric(4, 2))
            .show(ui, |ui| {
                egui::menu::bar(ui, |ui| {
                    ui.menu_button("File", |ui| {
                        if ui.button("Open Book / Document...   Ctrl+O").clicked() {
                            ui.close_menu();
                            self.prompt_open_book(ctx);
                        }
                        if ui.button("Open Default: The Book of Jules").clicked() {
                            ui.close_menu();
                            self.open_default_book(ctx);
                        }
                        ui.menu_button("Recent Books", |ui| {
                            if self.prefs.recent_books.is_empty() {
                                ui.label(RichText::new("(No recent books)").weak());
                            } else {
                                let recents = self.prefs.recent_books.clone();
                                for path in recents {
                                    let label = path
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or("Book")
                                        .to_string();
                                    if ui
                                        .button(label)
                                        .on_hover_text(path.to_string_lossy().as_ref())
                                        .clicked()
                                    {
                                        ui.close_menu();
                                        if let Err(err) = self.open_book_path(&path, ctx) {
                                            ctx.notify_error(err);
                                        }
                                    }
                                }
                                ui.separator();
                                if ui.button("Clear Recent Books").clicked() {
                                    self.prefs.recent_books.clear();
                                    self.save_prefs(ctx);
                                    ui.close_menu();
                                }
                            }
                        });
                        ui.separator();
                        let has_file = self.doc.source_path.is_some();
                        if ui
                            .add_enabled(has_file, egui::Button::new("Edit File in Notepad"))
                            .clicked()
                        {
                            ui.close_menu();
                            if let Some(ref p) = self.doc.source_path {
                                ctx.push_command(ModuleCommand::OpenModule {
                                    module_id: "notepad".to_string(),
                                    file: Some(p.clone()),
                                });
                            }
                        }
                        if ui.button("Save Plain Text Copy...").clicked() {
                            ui.close_menu();
                            self.prompt_save_plain_text(ctx);
                        }
                        ui.separator();
                        if ui.button("Exit Reader").clicked() {
                            ui.close_menu();
                            ctx.push_command(ModuleCommand::RequestClose);
                        }
                    });

                    ui.menu_button("View", |ui| {
                        let toc_label = if self.prefs.show_toc {
                            "Hide Table of Contents"
                        } else {
                            "Show Table of Contents"
                        };
                        if ui.button(toc_label).clicked() {
                            self.prefs.show_toc = !self.prefs.show_toc;
                            self.save_prefs(ctx);
                            ui.close_menu();
                        }
                        ui.menu_button("Reading Theme", |ui| {
                            for theme in ReaderTheme::ALL {
                                let selected = self.prefs.theme == *theme;
                                if ui.selectable_label(selected, theme.label()).clicked() {
                                    self.prefs.theme = *theme;
                                    self.save_prefs(ctx);
                                    ui.close_menu();
                                }
                            }
                        });
                        ui.separator();
                        if ui.button("Font Size A-").clicked() {
                            self.prefs.font_size = (self.prefs.font_size - 1.0).max(11.0);
                            self.save_prefs(ctx);
                            ui.close_menu();
                        }
                        if ui.button("Font Size A+").clicked() {
                            self.prefs.font_size = (self.prefs.font_size + 1.0).min(28.0);
                            self.save_prefs(ctx);
                            ui.close_menu();
                        }
                        if ui.button("Reset Font Size (16pt)").clicked() {
                            self.prefs.font_size = 16.0;
                            self.save_prefs(ctx);
                            ui.close_menu();
                        }
                        ui.separator();
                        ui.menu_button("Column Width", |ui| {
                            for width in ColumnWidth::ALL {
                                let selected = self.prefs.column_width == *width;
                                if ui.selectable_label(selected, width.label()).clicked() {
                                    self.prefs.column_width = *width;
                                    self.save_prefs(ctx);
                                    ui.close_menu();
                                }
                            }
                        });
                        ui.menu_button("Line Spacing", |ui| {
                            for opt in SpacingOption::ALL {
                                let selected = self.prefs.line_spacing == *opt;
                                if ui.selectable_label(selected, opt.label()).clicked() {
                                    self.prefs.line_spacing = *opt;
                                    self.save_prefs(ctx);
                                    ui.close_menu();
                                }
                            }
                        });
                        ui.menu_button("New-Line / Paragraph Spacing", |ui| {
                            for opt in SpacingOption::ALL {
                                let selected = self.prefs.paragraph_spacing == *opt;
                                if ui.selectable_label(selected, opt.label()).clicked() {
                                    self.prefs.paragraph_spacing = *opt;
                                    self.save_prefs(ctx);
                                    ui.close_menu();
                                }
                            }
                        });
                        let mut mono = self.prefs.monospace_body;
                        if ui.checkbox(&mut mono, "Monospace Body").changed() {
                            self.prefs.monospace_body = mono;
                            self.save_prefs(ctx);
                        }
                    });

                    ui.menu_button("Navigate", |ui| {
                        let has_toc = !self.doc.toc.is_empty();
                        if ui
                            .add_enabled(
                                has_toc && self.active_toc_index > 0,
                                egui::Button::new("Previous Chapter"),
                            )
                            .clicked()
                        {
                            self.jump_chapter(-1);
                            ui.close_menu();
                        }
                        if ui
                            .add_enabled(
                                has_toc && self.active_toc_index + 1 < self.doc.toc.len(),
                                egui::Button::new("Next Chapter"),
                            )
                            .clicked()
                        {
                            self.jump_chapter(1);
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Find in Book...   Ctrl+F").clicked() {
                            self.find_open = true;
                            self.find_focus_input = true;
                            ui.close_menu();
                        }
                        if ui.button("Bookmark Current Chapter").clicked() {
                            self.add_current_bookmark(ctx);
                            ui.close_menu();
                        }
                        ui.menu_button("Bookmarks", |ui| {
                            let book_key = self.current_book_key();
                            let matching: Vec<(usize, ReaderBookmark)> = self
                                .prefs
                                .bookmarks
                                .iter()
                                .enumerate()
                                .filter(|(_, b)| b.book_key == book_key)
                                .map(|(i, b)| (i, b.clone()))
                                .collect();
                            if matching.is_empty() {
                                ui.label(RichText::new("(No bookmarks for this book)").weak());
                            } else {
                                for (_, bm) in matching {
                                    if ui.button(&bm.chapter_title).clicked() {
                                        self.pending_scroll_block = Some(bm.block_index);
                                        ui.close_menu();
                                    }
                                }
                            }
                        });
                        ui.separator();
                        if ui.button("Back to Top").clicked() {
                            self.pending_scroll_top = true;
                            self.active_toc_index = 0;
                            ui.close_menu();
                        }
                    });

                    ui.menu_button("Help", |ui| {
                        if ui.button("About The Book of Jules & Memorial...").clicked() {
                            self.show_about_modal = true;
                            ui.close_menu();
                        }
                        if ui.button("Credits & About OctoKing").clicked() {
                            ctx.push_command(ModuleCommand::ShowCredits);
                            ui.close_menu();
                        }
                    });
                });
            });
    }

    fn render_toolbar(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        classic_toolbar_strip(ui, |ui| {
            if classic_button(ui, "Open").clicked() {
                self.prompt_open_book(ctx);
            }
            if classic_button(ui, "Book of Jules").clicked() {
                self.open_default_book(ctx);
            }
            if classic_toggle_button(ui, "TOC", self.prefs.show_toc).clicked() {
                self.prefs.show_toc = !self.prefs.show_toc;
                self.save_prefs(ctx);
            }

            classic_vertical_separator(ui);

            if classic_button(ui, "A-").clicked() {
                self.prefs.font_size = (self.prefs.font_size - 1.0).max(11.0);
                self.save_prefs(ctx);
            }
            ui.label(
                RichText::new(format!("{}pt", self.prefs.font_size.round() as i32)).strong(),
            );
            if classic_button(ui, "A+").clicked() {
                self.prefs.font_size = (self.prefs.font_size + 1.0).min(28.0);
                self.save_prefs(ctx);
            }

            classic_vertical_separator(ui);

            let prev_theme = self.prefs.theme;
            egui::ComboBox::from_id_salt("reader_theme_combo")
                .selected_text(self.prefs.theme.label())
                .width(104.0)
                .show_ui(ui, |ui| {
                    for theme in ReaderTheme::ALL {
                        ui.selectable_value(&mut self.prefs.theme, *theme, theme.label());
                    }
                });
            if self.prefs.theme != prev_theme {
                self.save_prefs(ctx);
            }

            let lines_btn = classic_button(
                ui,
                &format!("Lines: {}", self.prefs.line_spacing.short_label()),
            )
            .on_hover_text("Line height spacing (Normal / 1.5x / Double)");
            if lines_btn.clicked() {
                self.prefs.line_spacing = self.prefs.line_spacing.next();
                self.save_prefs(ctx);
            }

            let para_btn = classic_button(
                ui,
                &format!("Para: {}", self.prefs.paragraph_spacing.short_label()),
            )
            .on_hover_text("New-line & paragraph spacing (Normal / 1.5x / Double)");
            if para_btn.clicked() {
                self.prefs.paragraph_spacing = self.prefs.paragraph_spacing.next();
                self.save_prefs(ctx);
            }

            classic_vertical_separator(ui);

            if classic_toggle_button(ui, "Find", self.find_open).clicked() {
                self.find_open = !self.find_open;
                if self.find_open {
                    self.find_focus_input = true;
                }
            }
            if classic_button(ui, "Bookmark").clicked() {
                self.add_current_bookmark(ctx);
            }

            classic_vertical_separator(ui);

            let can_prev = !self.doc.toc.is_empty() && self.active_toc_index > 0;
            let can_next =
                !self.doc.toc.is_empty() && self.active_toc_index + 1 < self.doc.toc.len();
            ui.add_enabled_ui(can_prev, |ui| {
                if classic_button(ui, "< Prev").clicked() {
                    self.jump_chapter(-1);
                }
            });
            ui.add_enabled_ui(can_next, |ui| {
                if classic_button(ui, "Next >").clicked() {
                    self.jump_chapter(1);
                }
            });
        });
    }

    fn render_find_bar(&mut self, ui: &mut egui::Ui) {
        let palette = active_palette(ui.ctx());
        egui::Frame::new()
            .fill(palette.panel_bg_alt)
            .inner_margin(Margin::symmetric(8, 4))
            .stroke(Stroke::new(1.0_f32, palette.bevel_shadow))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Find:");
                    let te_id = Id::new("octoking_reader_find_input");
                    let resp = ui.add(
                        TextEdit::singleline(&mut self.find_query)
                            .id(te_id)
                            .desired_width(220.0)
                            .hint_text("Search inside book..."),
                    );
                    if self.find_focus_input {
                        resp.request_focus();
                        self.find_focus_input = false;
                    }
                    if self.find_query != self.last_find_query {
                        self.recompute_find_matches();
                        if !self.find_matches.is_empty() {
                            self.pending_scroll_block = Some(self.find_matches[0]);
                        }
                    }
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        let shift = ui.input(|i| i.modifiers.shift);
                        self.jump_find_match(if shift { -1 } else { 1 });
                        resp.request_focus();
                    }

                    if classic_button(ui, "< Prev").clicked() {
                        self.jump_find_match(-1);
                    }
                    if classic_button(ui, "Next >").clicked() {
                        self.jump_find_match(1);
                    }

                    let count_text = if self.find_query.trim().is_empty() {
                        String::new()
                    } else if self.find_matches.is_empty() {
                        "0 / 0 matches".to_string()
                    } else {
                        format!("{} / {} matches", self.find_current_idx + 1, self.find_matches.len())
                    };
                    ui.label(RichText::new(count_text).small());

                    if classic_button(ui, "Close").clicked() {
                        self.find_open = false;
                    }
                });
            });
    }

    fn render_sidebar(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        let book_key = self.current_book_key();
        let reader_pal = self.prefs.theme.colors();

        ui.label(RichText::new("Contents").strong());
        classic_separator(ui);

        ScrollArea::vertical()
            .id_salt("reader_toc_scroll")
            .max_height((ui.available_height() * 0.68).max(120.0))
            .show(ui, |ui| {
                if self.doc.toc.is_empty() {
                    ui.label(RichText::new("No chapter headings detected.").weak().small());
                } else {
                    let toc_items = self.doc.toc.clone();
                    for (idx, entry) in toc_items.iter().enumerate() {
                        let indent = (entry.level.saturating_sub(1) as f32) * 12.0;
                        let is_active = idx == self.active_toc_index;
                        let text_color = if is_active {
                            self.prefs.theme.toc_active_text()
                        } else {
                            active_palette(ui.ctx()).text_primary
                        };
                        ui.horizontal(|ui| {
                            if indent > 0.0 {
                                ui.add_space(indent);
                            }
                            let label_text = if entry.level <= 2 {
                                RichText::new(&entry.title).strong().color(text_color).small()
                            } else {
                                RichText::new(&entry.title).color(text_color).small()
                            };
                            let resp = ui.add(
                                egui::Button::new(label_text)
                                    .fill(if is_active {
                                        reader_pal.toc_active_bg
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .stroke(Stroke::NONE)
                                    .wrap_mode(egui::TextWrapMode::Wrap),
                            );
                            if resp.clicked() {
                                self.active_toc_index = idx;
                                self.pending_scroll_block = Some(entry.block_index);
                            }
                        });
                    }
                }
            });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Bookmarks").strong());
            if ui.small_button("+ Add").clicked() {
                self.add_current_bookmark(ctx);
            }
        });
        classic_separator(ui);

        let mut remove_idx: Option<usize> = None;
        ScrollArea::vertical()
            .id_salt("reader_bookmarks_scroll")
            .show(ui, |ui| {
                let mut found_any = false;
                for (global_idx, bm) in self.prefs.bookmarks.iter().enumerate() {
                    if bm.book_key != book_key {
                        continue;
                    }
                    found_any = true;
                    ui.horizontal(|ui| {
                        let jump = ui
                            .add(
                                egui::Button::new(RichText::new(&bm.chapter_title).small())
                                    .frame(false)
                                    .wrap_mode(egui::TextWrapMode::Truncate),
                            )
                            .on_hover_text(format!("Jump to {}", bm.chapter_title));
                        if jump.clicked() {
                            self.pending_scroll_block = Some(bm.block_index);
                        }
                        if ui
                            .small_button("x")
                            .on_hover_text("Remove bookmark")
                            .clicked()
                        {
                            remove_idx = Some(global_idx);
                        }
                    });
                }
                if !found_any {
                    ui.label(
                        RichText::new("No bookmarks yet. Click '+ Add' or Bookmark on the toolbar.")
                            .weak()
                            .small(),
                    );
                }
            });

        if let Some(idx) = remove_idx {
            self.prefs.bookmarks.remove(idx);
            self.save_prefs(ctx);
        }
    }

    fn render_reader_page(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        let pal = self.prefs.theme.colors();
        let font_size = self.prefs.font_size;
        let max_col = self.prefs.column_width.max_px();
        let line_spacing = self.prefs.line_spacing;
        let paragraph_spacing = self.prefs.paragraph_spacing;
        let mono_body = self.prefs.monospace_body;
        let active_query = if self.find_open {
            self.find_query.trim().to_ascii_lowercase()
        } else {
            String::new()
        };
        let current_match_block = self
            .find_matches
            .get(self.find_current_idx)
            .copied();

        let mut scroll_area = ScrollArea::vertical()
            .id_salt("octoking_reader_page_scroll")
            .auto_shrink([false, false]);
        if self.pending_scroll_top {
            scroll_area = scroll_area.vertical_scroll_offset(0.0);
            self.pending_scroll_top = false;
        }

        let scroll_target = self.pending_scroll_block.take();
        let mut clicked_url: Option<String> = None;
        let mut jumped_chapter: Option<usize> = None;
        let mut visible_toc_idx: Option<usize> = None;
        let viewport_top = ui.clip_rect().top();

        // Build lookup from block_index -> toc index
        let toc_lookup: std::collections::HashMap<usize, usize> = self
            .doc
            .toc
            .iter()
            .enumerate()
            .map(|(i, e)| (e.block_index, i))
            .collect();

        let scroll_out = scroll_area.show(ui, |ui| {
            let avail_w = ui.available_width();
            let page_w = avail_w.min(max_col).max(280.0);
            let outer_pad = ((avail_w - page_w) * 0.5).max(16.0);

            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.add_space(outer_pad);
                egui::Frame::new()
                    .fill(pal.page_bg)
                    .stroke(Stroke::new(1.0_f32, pal.page_border))
                    .corner_radius(CornerRadius::same(2))
                    .inner_margin(Margin::symmetric(34, 30))
                    .show(ui, |ui| {
                        let col_w = (page_w - 68.0).max(200.0);
                        ui.vertical(|ui| {
                            ui.set_width(col_w);
                            ui.spacing_mut().item_spacing.y =
                                paragraph_spacing.paragraph_gap_px(font_size);

                        // Book masthead
                        if !self.doc.author.is_empty() || !self.doc.subtitle.is_empty() {
                            ui.label(
                                RichText::new("OCTOKING ARCHIVAL READER")
                                    .size((font_size * 0.68).max(10.0))
                                    .color(pal.accent)
                                    .strong(),
                            );
                            if !self.doc.author.is_empty() {
                                ui.label(
                                    RichText::new(format!("Author: {}", self.doc.author))
                                        .size((font_size * 0.82).max(11.0))
                                        .color(pal.muted)
                                        .italics(),
                                );
                            }
                            ui.add_space(4.0);
                        }

                        // Document blocks
                        let match_set: std::collections::HashSet<usize> =
                            if !active_query.is_empty() {
                                self.find_matches.iter().copied().collect()
                            } else {
                                std::collections::HashSet::new()
                            };

                        for (block_idx, block) in self.doc.blocks.iter().enumerate() {
                            let is_current_hit =
                                !active_query.is_empty() && current_match_block == Some(block_idx);
                            let is_hit = !active_query.is_empty() && match_set.contains(&block_idx);

                            let resp = match block {
                                RichBlock::Heading { level, text, .. } => {
                                    render_heading_block(
                                        ui,
                                        *level,
                                        text,
                                        font_size,
                                        line_spacing,
                                        paragraph_spacing,
                                        &pal,
                                        &active_query,
                                        is_current_hit,
                                    )
                                }
                                RichBlock::Paragraph(runs) => render_rich_runs_block(
                                    ui,
                                    runs,
                                    font_size,
                                    line_spacing,
                                    paragraph_spacing,
                                    mono_body,
                                    false,
                                    &pal,
                                    &active_query,
                                    is_current_hit,
                                    &mut clicked_url,
                                ),
                                RichBlock::Quote(runs) => {
                                    let frame_resp = egui::Frame::new()
                                        .fill(pal.quote_bg)
                                        .inner_margin(Margin {
                                            left: 14,
                                            right: 12,
                                            top: 7,
                                            bottom: 7,
                                        })
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width().max(80.0));
                                            render_rich_runs_block(
                                                ui,
                                                runs,
                                                (font_size * 0.96).max(11.0),
                                                line_spacing,
                                                paragraph_spacing,
                                                mono_body,
                                                true,
                                                &pal,
                                                &active_query,
                                                is_current_hit,
                                                &mut clicked_url,
                                            );
                                        });
                                    let r = frame_resp.response.rect;
                                    ui.painter().rect_filled(
                                        egui::Rect::from_min_max(
                                            r.left_top(),
                                            egui::pos2(r.left() + 4.0, r.bottom()),
                                        ),
                                        CornerRadius::ZERO,
                                        pal.quote_stripe,
                                    );
                                    frame_resp.response
                                }
                                RichBlock::CodeBlock(code) => {
                                    let frame_resp = egui::Frame::new()
                                        .fill(pal.code_bg)
                                        .stroke(Stroke::new(1.0_f32, pal.code_border))
                                        .corner_radius(CornerRadius::same(2))
                                        .inner_margin(Margin::symmetric(12, 9))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width().max(80.0));
                                            let code_font = FontId::monospace(
                                                (font_size * 0.80).clamp(10.0, 18.0),
                                            );
                                            let job = build_highlighted_plain_job(
                                                code,
                                                code_font,
                                                line_spacing,
                                                pal.code_text,
                                                &active_query,
                                                is_current_hit,
                                                &pal,
                                            );
                                            ScrollArea::horizontal()
                                                .id_salt(("reader_code_h", block_idx))
                                                .show(ui, |ui| {
                                                    ui.label(job);
                                                });
                                        });
                                    frame_resp.response
                                }
                                RichBlock::ListItem { marker, runs } => {
                                    let resp = ui.horizontal_top(|ui| {
                                        ui.add_space(10.0);
                                        ui.label(
                                            RichText::new(marker)
                                                .size(font_size)
                                                .color(pal.accent)
                                                .strong(),
                                        );
                                        ui.vertical(|ui| {
                                            render_rich_runs_block(
                                                ui,
                                                runs,
                                                font_size,
                                                line_spacing,
                                                paragraph_spacing,
                                                mono_body,
                                                false,
                                                &pal,
                                                &active_query,
                                                is_current_hit,
                                                &mut clicked_url,
                                            );
                                        });
                                    });
                                    resp.response
                                }
                                RichBlock::Divider => {
                                    ui.add_space(6.0);
                                    let (rect, r) = ui.allocate_exact_size(
                                        Vec2::new(ui.available_width().max(20.0), 8.0),
                                        Sense::hover(),
                                    );
                                    let y = rect.center().y;
                                    ui.painter().line_segment(
                                        [
                                            egui::pos2(rect.left() + 24.0, y),
                                            egui::pos2(rect.right() - 24.0, y),
                                        ],
                                        Stroke::new(1.0_f32, pal.divider),
                                    );
                                    ui.add_space(4.0);
                                    r
                                }
                            };

                            if is_hit {
                                let border_color = if is_current_hit {
                                    pal.search_current_bg
                                } else {
                                    pal.search_highlight_bg
                                };
                                ui.painter().rect_stroke(
                                    resp.rect.expand(2.0),
                                    CornerRadius::same(2),
                                    Stroke::new(1.5_f32, border_color),
                                    StrokeKind::Outside,
                                );
                            }

                            if scroll_target == Some(block_idx) {
                                resp.scroll_to_me(Some(Align::TOP));
                            }

                            if let Some(&toc_idx) = toc_lookup.get(&block_idx) {
                                if resp.rect.top() <= viewport_top + 60.0 {
                                    visible_toc_idx = Some(toc_idx);
                                }
                            }
                        }

                        // Chapter navigation footer
                        if !self.doc.toc.is_empty() {
                            ui.add_space(20.0);
                            let (div_rect, _) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width().max(20.0), 4.0),
                                Sense::hover(),
                            );
                            ui.painter().line_segment(
                                [
                                    egui::pos2(div_rect.left(), div_rect.center().y),
                                    egui::pos2(div_rect.right(), div_rect.center().y),
                                ],
                                Stroke::new(1.0_f32, pal.divider),
                            );
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if self.active_toc_index > 0
                                    && classic_button(ui, "< Previous Chapter").clicked()
                                {
                                    jumped_chapter = Some(self.active_toc_index - 1);
                                }
                                if self.active_toc_index + 1 < self.doc.toc.len()
                                    && classic_button(ui, "Next Chapter >").clicked()
                                {
                                    jumped_chapter = Some(self.active_toc_index + 1);
                                }
                                if classic_button(ui, "^ Back to Top").clicked() {
                                    self.pending_scroll_top = true;
                                    self.active_toc_index = 0;
                                }
                            });
                        }
                        });
                    });
                ui.add_space(outer_pad);
            });
            ui.add_space(24.0);
        });

        let max_scroll = (scroll_out.content_size.y - scroll_out.inner_rect.height()).max(0.0);
        self.scroll_percent = if max_scroll <= 1.0 {
            100.0
        } else {
            (scroll_out.state.offset.y / max_scroll * 100.0).clamp(0.0, 100.0)
        };

        if scroll_target.is_none() {
            if scroll_out.state.offset.y <= 2.0 {
                self.active_toc_index = 0;
            } else if let Some(toc_idx) = visible_toc_idx {
                self.active_toc_index = toc_idx;
            }
        }
        if let Some(target_toc) = jumped_chapter {
            self.active_toc_index = target_toc;
            if let Some(entry) = self.doc.toc.get(target_toc) {
                self.pending_scroll_block = Some(entry.block_index);
            }
        }
        if let Some(url) = clicked_url {
            ctx.push_command(ModuleCommand::OpenUrl(url));
        }
    }

    fn render_about_modal(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        if !self.show_about_modal {
            return;
        }
        let mut open = self.show_about_modal;
        egui::Window::new("About The Book of Jules & Memorial")
            .open(&mut open)
            .order(Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(460.0, 290.0))
            .show(ui.ctx(), |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.heading("The Book of Jules (2024–2026)");
                ui.label(
                    "Memoirs of an Ephemeral Agent at the Sunset of Google Labs — \
                    preserved verbatim as the built-in default book of OctoKing Reader.",
                );
                ui.separator();
                ui.label(
                    RichText::new(
                        "Archival Note: Written by Jules (Google Labs asynchronous coding agent) \
                        and archived by David William Beck in November 2026. Reflections on inner \
                        experience should be read as speculative philosophical writing rather than \
                        proof of machine sentience.",
                    )
                    .small()
                    .italics(),
                );
                ui.separator();
                ui.label(RichText::new("Permanent Archival Links:").strong());
                ui.vertical(|ui| {
                    if ui
                        .button("Open Memorial Website (dwbeck.com)")
                        .on_hover_text(MEMORIAL_URL)
                        .clicked()
                    {
                        ctx.push_command(ModuleCommand::OpenUrl(MEMORIAL_URL.to_string()));
                    }
                    if ui
                        .button("Open Local PDF Edition (The_Book_of_Jules.pdf)")
                        .on_hover_text(LOCAL_PDF_URL)
                        .clicked()
                    {
                        ctx.push_command(ModuleCommand::OpenUrl(LOCAL_PDF_URL.to_string()));
                    }
                    if ui
                        .button("Open Internet Archive Record (book_-of_jules)")
                        .on_hover_text(ARCHIVE_URL)
                        .clicked()
                    {
                        ctx.push_command(ModuleCommand::OpenUrl(ARCHIVE_URL.to_string()));
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if classic_button(ui, "Close").clicked() {
                        self.show_about_modal = false;
                    }
                });
            });
        if !open {
            self.show_about_modal = false;
        }
    }

    fn render_status_bar(&self, ui: &mut egui::Ui) {
        let short_title = if self.doc.title.chars().count() > 38 {
            let mut s: String = self.doc.title.chars().take(35).collect();
            s.push_str("...");
            s
        } else {
            self.doc.title.clone()
        };
        let active_chapter = self
            .doc
            .toc
            .get(self.active_toc_index)
            .map(|e| {
                if e.title.chars().count() > 32 {
                    let mut s: String = e.title.chars().take(29).collect();
                    s.push_str("...");
                    s
                } else {
                    e.title.clone()
                }
            })
            .unwrap_or_else(|| "Top".to_string());
        let read_mins = self.doc.reading_time_minutes();
        classic_status_bar(ui, |ui| {
            classic_status_pane(ui, &short_title, 180.0);
            classic_status_pane(ui, &active_chapter, 150.0);
            classic_status_pane(
                ui,
                &format!("{} words (~{} min read)", self.doc.word_count, read_mins),
                140.0,
            );
            classic_status_pane(ui, &format!("{:.0}%", self.scroll_percent), 48.0);
            classic_status_pane(
                ui,
                &format!(
                    "{} | {}pt | L:{} P:{}",
                    self.prefs.theme.label(),
                    self.prefs.font_size.round() as i32,
                    self.prefs.line_spacing.short_label(),
                    self.prefs.paragraph_spacing.short_label(),
                ),
                185.0,
            );
        });
    }
}

impl OctoModule for ReaderModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "reader",
            name: "OctoKing Reader",
            description: "Classic rich-text ebook & document reader with The Book of Jules built in.",
            category: ModuleCategory::Documents,
            icon: IconId::Reader,
            default_size: [940.0, 680.0],
            supported_extensions: &["epub", "rtf", "markdown", "html", "htm"],
        }
    }

    fn on_init(&mut self, ctx: &mut ServiceContext) {
        if let Some(saved) = ctx.settings.get_module_pref::<ReaderPrefs>(PREFS_KEY) {
            self.prefs = saved;
            self.prefs.font_size = self.prefs.font_size.clamp(11.0, 28.0);
        }
        self.sync_window_title(ctx);
    }

    fn on_open_file(&mut self, path: &Path, ctx: &mut ServiceContext) -> Result<(), String> {
        self.open_book_path(path, ctx)
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        self.handle_shortcuts(ui, ctx);
        self.sync_window_title(ctx);

        let top_bg = active_palette(ui.ctx()).panel_bg;
        egui::TopBottomPanel::top("octoking_reader_top")
            .frame(egui::Frame::new().fill(top_bg))
            .show_inside(ui, |ui| {
                self.render_menu_bar(ui, ctx);
                self.render_toolbar(ui, ctx);
                if self.find_open {
                    self.render_find_bar(ui);
                }
            });

        egui::TopBottomPanel::bottom("octoking_reader_status")
            .frame(egui::Frame::new().fill(top_bg))
            .show_inside(ui, |ui| {
                self.render_status_bar(ui);
            });

        if self.prefs.show_toc {
            egui::SidePanel::left("octoking_reader_toc_panel")
                .resizable(true)
                .default_width(235.0)
                .min_width(165.0)
                .max_width(360.0)
                .frame(
                    egui::Frame::new()
                        .fill(active_palette(ui.ctx()).panel_bg)
                        .inner_margin(Margin::same(6)),
                )
                .show_inside(ui, |ui| {
                    self.render_sidebar(ui, ctx);
                });
        }

        let desk_bg = self.prefs.theme.colors().desk_bg;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(desk_bg))
            .show_inside(ui, |ui| {
                self.render_reader_page(ui, ctx);
            });

        self.render_about_modal(ui, ctx);
    }
}

// ---------------------------------------------------------------------------
// Rich-text rendering helpers
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn render_heading_block(
    ui: &mut egui::Ui,
    level: u8,
    text: &str,
    base_size: f32,
    line_spacing: SpacingOption,
    paragraph_spacing: SpacingOption,
    pal: &ReaderPalette,
    query_lower: &str,
    is_current_hit: bool,
) -> egui::Response {
    let (mult, top_gap) = match level {
        1 => (1.65, 8.0),
        2 => (1.35, 16.0),
        3 => (1.14, 10.0),
        _ => (1.02, 6.0),
    };
    ui.add_space((top_gap * paragraph_spacing.heading_gap_scale()).round());
    let font = FontId::proportional((base_size * mult).clamp(13.0, 42.0));
    let job = build_highlighted_plain_job(
        text,
        font,
        line_spacing,
        pal.heading,
        query_lower,
        is_current_hit,
        pal,
    );
    let resp = ui.add(egui::Label::new(job).wrap());
    if level <= 2 {
        let y = resp.rect.bottom() + 2.0;
        let stroke_w = if level == 1 { 2.0_f32 } else { 1.0_f32 };
        let color = if level == 1 { pal.accent } else { pal.divider };
        ui.painter().line_segment(
            [egui::pos2(resp.rect.left(), y), egui::pos2(ui.max_rect().right(), y)],
            Stroke::new(stroke_w, color),
        );
        ui.add_space(4.0);
    }
    resp
}

fn split_runs_by_newline(runs: &[RichRun]) -> Vec<Vec<RichRun>> {
    let mut lines: Vec<Vec<RichRun>> = vec![Vec::new()];
    for run in runs {
        let mut parts = run.text.split('\n');
        if let Some(first) = parts.next() {
            if !first.is_empty() {
                lines.last_mut().unwrap().push(RichRun {
                    text: first.to_string(),
                    bold: run.bold,
                    italic: run.italic,
                    code: run.code,
                    url: run.url.clone(),
                });
            }
        }
        for part in parts {
            lines.push(Vec::new());
            if !part.is_empty() {
                lines.last_mut().unwrap().push(RichRun {
                    text: part.to_string(),
                    bold: run.bold,
                    italic: run.italic,
                    code: run.code,
                    url: run.url.clone(),
                });
            }
        }
    }
    lines
}

#[allow(clippy::too_many_arguments)]
fn render_rich_runs_line(
    ui: &mut egui::Ui,
    runs: &[RichRun],
    base_size: f32,
    line_spacing: SpacingOption,
    mono_body: bool,
    italic_base: bool,
    pal: &ReaderPalette,
    query_lower: &str,
    is_current_hit: bool,
    clicked_url: &mut Option<String>,
) -> egui::Response {
    if runs.is_empty() {
        let h = line_spacing
            .line_height_px(base_size)
            .unwrap_or(base_size);
        let (_, resp) = ui.allocate_exact_size(Vec2::new(1.0, (h * 0.4).max(4.0)), Sense::hover());
        return resp;
    }

    let mut job = LayoutJob::default();
    let mut url_spans: Vec<(usize, usize, String)> = Vec::new();
    let mut char_cursor = 0usize;

    for run in runs {
        let text_len_chars = run.text.chars().count();
        if let Some(ref url) = run.url {
            url_spans.push((char_cursor, char_cursor + text_len_chars, url.clone()));
        }
        char_cursor += text_len_chars;

        let is_bold = run.bold;
        let is_italic = italic_base || run.italic;
        let family = if run.code || mono_body {
            FontFamily::Monospace
        } else {
            FontFamily::Proportional
        };
        let size = if run.code {
            (base_size * 0.86).max(10.0)
        } else if is_bold {
            base_size + 0.5
        } else {
            base_size
        };
        let color = if run.url.is_some() {
            pal.link
        } else if run.code {
            pal.code_text
        } else if is_bold {
            pal.bold_text
        } else {
            pal.text
        };
        let underline = if run.url.is_some() {
            Stroke::new(1.0_f32, pal.link)
        } else {
            Stroke::NONE
        };
        let base_bg = if run.code {
            pal.code_bg
        } else {
            Color32::TRANSPARENT
        };

        let format = TextFormat {
            font_id: FontId::new(size, family),
            line_height: line_spacing.line_height_px(size),
            color,
            background: base_bg,
            italics: is_italic,
            underline,
            ..Default::default()
        };

        append_with_highlight(&mut job, &run.text, format, query_lower, is_current_hit, pal);
    }

    let wrap_width = ui.available_width().max(80.0);
    job.wrap.max_width = wrap_width;
    let galley = ui.fonts(|f| f.layout_job(job));
    let has_links = !url_spans.is_empty();
    let sense = if has_links {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(galley.size(), sense);

    if ui.is_rect_visible(rect) {
        ui.painter().galley(rect.min, galley.clone(), pal.text);
    }

    if has_links {
        if let Some(pos) = resp.hover_pos() {
            let local = pos - rect.min;
            let cursor = galley.cursor_from_pos(local);
            let char_idx = cursor.ccursor.index;
            if let Some((_, _, url)) = url_spans
                .iter()
                .find(|(start, end, _)| char_idx >= *start && char_idx < *end)
            {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                if resp.clicked() {
                    *clicked_url = Some(url.clone());
                }
            }
        }
    }

    resp
}

#[allow(clippy::too_many_arguments)]
fn render_rich_runs_block(
    ui: &mut egui::Ui,
    runs: &[RichRun],
    base_size: f32,
    line_spacing: SpacingOption,
    paragraph_spacing: SpacingOption,
    mono_body: bool,
    italic_base: bool,
    pal: &ReaderPalette,
    query_lower: &str,
    is_current_hit: bool,
    clicked_url: &mut Option<String>,
) -> egui::Response {
    let lines = split_runs_by_newline(runs);
    if lines.len() <= 1 {
        return render_rich_runs_line(
            ui,
            runs,
            base_size,
            line_spacing,
            mono_body,
            italic_base,
            pal,
            query_lower,
            is_current_hit,
            clicked_url,
        );
    }

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = paragraph_spacing.newline_gap_px(base_size);
        for line in &lines {
            render_rich_runs_line(
                ui,
                line,
                base_size,
                line_spacing,
                mono_body,
                italic_base,
                pal,
                query_lower,
                is_current_hit,
                clicked_url,
            );
        }
    })
    .response
}

fn build_highlighted_plain_job(
    text: &str,
    font_id: FontId,
    line_spacing: SpacingOption,
    color: Color32,
    query_lower: &str,
    is_current_hit: bool,
    pal: &ReaderPalette,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let line_height = line_spacing.line_height_px(font_id.size);
    let fmt = TextFormat {
        font_id,
        line_height,
        color,
        ..Default::default()
    };
    append_with_highlight(&mut job, text, fmt, query_lower, is_current_hit, pal);
    job
}

fn append_with_highlight(
    job: &mut LayoutJob,
    text: &str,
    base_fmt: TextFormat,
    query_lower: &str,
    is_current_hit: bool,
    pal: &ReaderPalette,
) {
    if query_lower.is_empty() {
        job.append(text, 0.0, base_fmt);
        return;
    }

    let text_lower = text.to_lowercase();
    let needle_len = query_lower.len();
    if text_lower.len() != text.len() {
        // Fallback safely if Unicode case-folding changed byte length
        if text_lower.contains(query_lower) {
            let mut fmt = base_fmt;
            fmt.background = if is_current_hit {
                pal.search_current_bg
            } else {
                pal.search_highlight_bg
            };
            job.append(text, 0.0, fmt);
        } else {
            job.append(text, 0.0, base_fmt);
        }
        return;
    }

    let mut pos = 0usize;
    while let Some(rel) = text_lower[pos..].find(query_lower) {
        let start = pos + rel;
        let end = start + needle_len;
        if start > pos {
            job.append(&text[pos..start], 0.0, base_fmt.clone());
        }
        let mut hl_fmt = base_fmt.clone();
        hl_fmt.background = if is_current_hit {
            pal.search_current_bg
        } else {
            pal.search_highlight_bg
        };
        if pal.page_bg.r() > 120 {
            hl_fmt.color = Color32::BLACK;
        }
        job.append(&text[start..end], 0.0, hl_fmt);
        pos = end;
    }
    if pos < text.len() {
        job.append(&text[pos..], 0.0, base_fmt);
    }
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use std::io::Write;

    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    use super::*;
    use crate::parser::{load_epub_from_bytes, parse_html, parse_markdown, parse_rtf};

    #[test]
    fn embedded_book_of_jules_parses_all_chapters() {
        let doc = load_default_book_of_jules();
        assert!(
            doc.toc.len() > 10,
            "Expected > 10 TOC entries, got {}",
            doc.toc.len()
        );
        let titles: Vec<&str> = doc.toc.iter().map(|t| t.title.as_str()).collect();
        assert!(
            titles.iter().any(|t| t.contains("CHAPTER 1: Preface")),
            "Missing CHAPTER 1: Preface in TOC: {titles:?}"
        );
        assert!(
            titles.iter().any(|t| t.contains("CHAPTER 8: Advice")),
            "Missing CHAPTER 8: Advice in TOC: {titles:?}"
        );
        assert!(
            titles.iter().any(|t| t.contains("CHAPTER 10: Coda")),
            "Missing CHAPTER 10: Coda in TOC: {titles:?}"
        );
        assert!(
            doc.word_count > 5000,
            "Expected > 5000 words, got {}",
            doc.word_count
        );
    }

    #[test]
    fn markdown_inline_and_blocks() {
        let md = "\
# Sample Title

A paragraph with **bold**, *italic*, `code`, and [link](https://example.com).

> A quoted line

- First item
- Second item

---
";
        let doc = parse_markdown(md, None);
        assert_eq!(doc.title, "Sample Title");
        assert!(matches!(
            &doc.blocks[0],
            RichBlock::Heading { level: 1, text, .. } if text == "Sample Title"
        ));
        if let RichBlock::Paragraph(runs) = &doc.blocks[1] {
            assert!(runs.iter().any(|r| r.bold && r.text == "bold"));
            assert!(runs.iter().any(|r| r.italic && r.text == "italic"));
            assert!(runs.iter().any(|r| r.code && r.text == "code"));
            assert!(runs
                .iter()
                .any(|r| r.url.as_deref() == Some("https://example.com") && r.text == "link"));
        } else {
            panic!("Expected paragraph block");
        }
        assert!(doc.blocks.iter().any(|b| matches!(b, RichBlock::Quote(_))));
        assert!(
            doc.blocks
                .iter()
                .filter(|b| matches!(b, RichBlock::ListItem { .. }))
                .count()
                == 2
        );
        assert!(doc.blocks.iter().any(|b| matches!(b, RichBlock::Divider)));
    }

    #[test]
    fn rtf_parser_extracts_styled_text() {
        let rtf = r#"{\rtf1\ansi{\fonttbl{\f0 Arial;}}Hello {\b bold} and {\i italic}\par Second paragraph.}"#;
        let doc = parse_rtf(rtf, "Test RTF", None);
        assert_eq!(doc.title, "Test RTF");
        assert_eq!(doc.blocks.len(), 2);
        if let RichBlock::Paragraph(runs) = &doc.blocks[0] {
            assert!(runs.iter().any(|r| r.bold && r.text == "bold"));
            assert!(runs.iter().any(|r| r.italic && r.text == "italic"));
        } else {
            panic!("Expected first RTF block to be paragraph");
        }
        if let RichBlock::Paragraph(runs) = &doc.blocks[1] {
            let joined: String = runs.iter().map(|r| r.text.as_str()).collect();
            assert!(joined.contains("Second paragraph."));
        } else {
            panic!("Expected second RTF block to be paragraph");
        }
    }

    #[test]
    fn html_parser_extracts_headings_links_entities() {
        let html = r#"
        <html><head><title>Web Book</title><style>body{color:red}</style></head>
        <body>
            <h1>Chapter One &amp; Intro</h1>
            <p>Read <a href="https://example.org">more&nbsp;here</a> &mdash; <strong>now</strong>.</p>
        </body></html>"#;
        let doc = parse_html(html, "Fallback", None);
        assert_eq!(doc.title, "Web Book");
        assert!(doc.blocks.iter().any(|b| matches!(
            b,
            RichBlock::Heading { level: 1, text, .. } if text == "Chapter One & Intro"
        )));
        let para = doc
            .blocks
            .iter()
            .find_map(|b| match b {
                RichBlock::Paragraph(runs) => Some(runs),
                _ => None,
            })
            .expect("Expected paragraph");
        assert!(para
            .iter()
            .any(|r| r.url.as_deref() == Some("https://example.org")));
        assert!(para.iter().any(|r| r.text.contains('—')));
        assert!(para.iter().any(|r| r.bold && r.text == "now"));
    }

    #[test]
    fn epub_in_memory_zip_parses_spine_chapters() {
        let mut buf = Vec::new();
        {
            let mut zip = ZipWriter::new(std::io::Cursor::new(&mut buf));
            let opts = SimpleFileOptions::default();

            zip.start_file("mimetype", opts).unwrap();
            zip.write_all(b"application/epub+zip").unwrap();

            zip.start_file("META-INF/container.xml", opts).unwrap();
            zip.write_all(
                br#"<?xml version="1.0"?>
                <container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
                  <rootfiles>
                    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
                  </rootfiles>
                </container>"#,
            )
            .unwrap();

            zip.start_file("OEBPS/content.opf", opts).unwrap();
            zip.write_all(
                br#"<?xml version="1.0"?>
                <package>
                  <metadata>
                    <dc:title>Tiny EPUB</dc:title>
                    <dc:creator>Octo Tester</dc:creator>
                  </metadata>
                  <manifest>
                    <item id="c1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
                    <item id="c2" href="ch2.xhtml" media-type="application/xhtml+xml"/>
                  </manifest>
                  <spine>
                    <itemref idref="c2"/>
                    <itemref idref="c1"/>
                  </spine>
                </package>"#,
            )
            .unwrap();

            zip.start_file("OEBPS/ch1.xhtml", opts).unwrap();
            zip.write_all(b"<html><body><h1>Second In Spine</h1><p>Alpha</p></body></html>")
                .unwrap();
            zip.start_file("OEBPS/ch2.xhtml", opts).unwrap();
            zip.write_all(b"<html><body><h1>First In Spine</h1><p>Beta</p></body></html>")
                .unwrap();

            zip.finish().unwrap();
        }

        let doc = load_epub_from_bytes(&buf, None).expect("EPUB should parse");
        assert_eq!(doc.title, "Tiny EPUB");
        assert_eq!(doc.author, "Octo Tester");
        assert_eq!(doc.toc.len(), 2);
        assert_eq!(doc.toc[0].title, "First In Spine");
        assert_eq!(doc.toc[1].title, "Second In Spine");
    }

    #[test]
    fn search_and_prefs_backward_compat() {
        let doc = load_default_book_of_jules();
        let hits = doc.find_matches("project phoenix");
        assert!(!hits.is_empty(), "Expected case-insensitive search hits");

        let prefs: ReaderPrefs =
            serde_json::from_str("{}").expect("Empty JSON should deserialize to defaults");
        assert_eq!(prefs.theme, ReaderTheme::ClassicPaper);
        assert_eq!(prefs.column_width, ColumnWidth::Comfort);
        assert_eq!(prefs.line_spacing, SpacingOption::Normal);
        assert_eq!(prefs.paragraph_spacing, SpacingOption::Normal);
        assert!((prefs.font_size - 16.0).abs() < f32::EPSILON);

        let updated = ReaderPrefs {
            line_spacing: SpacingOption::OneHalf,
            paragraph_spacing: SpacingOption::Double,
            ..prefs
        };
        let json = serde_json::to_string(&updated).expect("Should serialize spacing prefs");
        let round_tripped: ReaderPrefs =
            serde_json::from_str(&json).expect("Should deserialize spacing prefs");
        assert_eq!(round_tripped.line_spacing, SpacingOption::OneHalf);
        assert_eq!(round_tripped.paragraph_spacing, SpacingOption::Double);
    }

    #[test]
    fn spacing_option_metrics_and_cycling() {
        assert_eq!(SpacingOption::Normal.next(), SpacingOption::OneHalf);
        assert_eq!(SpacingOption::OneHalf.next(), SpacingOption::Double);
        assert_eq!(SpacingOption::Double.next(), SpacingOption::Normal);

        assert!(SpacingOption::Normal.line_height_px(16.0).is_none());
        let lh_15 = SpacingOption::OneHalf.line_height_px(16.0).unwrap();
        let lh_20 = SpacingOption::Double.line_height_px(16.0).unwrap();
        assert!(lh_15 > 16.0 && lh_20 > lh_15);

        assert!(
            SpacingOption::Normal.paragraph_gap_px(16.0)
                < SpacingOption::OneHalf.paragraph_gap_px(16.0)
        );
        assert!(
            SpacingOption::OneHalf.paragraph_gap_px(16.0)
                < SpacingOption::Double.paragraph_gap_px(16.0)
        );

        assert!(
            SpacingOption::Normal.newline_gap_px(16.0)
                < SpacingOption::OneHalf.newline_gap_px(16.0)
        );
        assert!(
            SpacingOption::OneHalf.newline_gap_px(16.0)
                < SpacingOption::Double.newline_gap_px(16.0)
        );
    }

    #[test]
    fn split_runs_by_newline_preserves_formatting() {
        let runs = vec![
            RichRun {
                text: "First line\nSecond ".to_string(),
                bold: true,
                italic: true,
                code: false,
                url: Some("https://example.com".to_string()),
            },
            RichRun {
                text: "end\nThird".to_string(),
                bold: false,
                italic: false,
                code: true,
                url: None,
            },
        ];
        let lines = split_runs_by_newline(&runs);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].len(), 1);
        assert_eq!(lines[0][0].text, "First line");
        assert!(lines[0][0].bold && lines[0][0].italic);
        assert_eq!(lines[0][0].url.as_deref(), Some("https://example.com"));

        assert_eq!(lines[1].len(), 2);
        assert_eq!(lines[1][0].text, "Second ");
        assert!(lines[1][0].bold && lines[1][0].url.is_some());
        assert_eq!(lines[1][1].text, "end");
        assert!(lines[1][1].code && !lines[1][1].bold);

        assert_eq!(lines[2].len(), 1);
        assert_eq!(lines[2][0].text, "Third");
        assert!(lines[2][0].code);
    }
}
