pub mod document;

use std::path::Path;

use chrono::Local;
use egui::{
    text::{CCursor, CCursorRange, LayoutJob},
    CornerRadius, FontFamily, FontId, Id, Key, Modifiers, RichText, ScrollArea, Sense, TextEdit,
    Vec2,
};
use octoking_core::{IconId, ModuleCategory, ModuleCommand, ModuleMeta, OctoModule, ServiceContext};
use octoking_ui::{
    active_palette, classic_button, classic_separator, classic_status_bar, classic_status_pane,
    classic_toggle_button, draw_bevel_rect,
};
use serde::{Deserialize, Serialize};

use crate::document::{
    char_to_byte_idx, compute_line_col, count_chars, count_words, find_all_matches,
    find_next_match, line_count, line_start_char_idx, normalize_line_endings,
    replace_all_occurrences, replace_char_range, DocumentTab, LineEnding,
};

const SUPPORTED_EXTENSIONS: &[&str] = &[
    "txt", "md", "rs", "py", "json", "toml", "log", "csv", "ini", "cfg", "html", "css", "js",
    "xml",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PanelTool {
    None,
    Find,
    Replace,
    GoToLine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum FontStyleChoice {
    Monospace,
    Proportional,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct NotepadPrefs {
    word_wrap: bool,
    font_style: FontStyleChoice,
    font_size: f32,
    show_status_bar: bool,
}

impl Default for NotepadPrefs {
    fn default() -> Self {
        Self {
            word_wrap: true,
            font_style: FontStyleChoice::Monospace,
            font_size: 14.0,
            show_status_bar: true,
        }
    }
}

pub struct NotepadModule {
    tabs: Vec<DocumentTab>,
    active_tab: usize,
    next_tab_id: u64,
    next_untitled_num: usize,
    prefs: NotepadPrefs,
    active_tool: PanelTool,
    find_query: String,
    replace_text: String,
    case_sensitive: bool,
    goto_input: String,
    focus_tool_input: bool,
    focus_editor: bool,
    pending_close_tab_id: Option<u64>,
    last_reported_title: String,
}

impl Default for NotepadModule {
    fn default() -> Self {
        Self::new()
    }
}

impl NotepadModule {
    pub fn new() -> Self {
        let initial_tab = DocumentTab::new_untitled(1, 1);
        Self {
            tabs: vec![initial_tab],
            active_tab: 0,
            next_tab_id: 2,
            next_untitled_num: 2,
            prefs: NotepadPrefs::default(),
            active_tool: PanelTool::None,
            find_query: String::new(),
            replace_text: String::new(),
            case_sensitive: false,
            goto_input: String::new(),
            focus_tool_input: false,
            focus_editor: true,
            pending_close_tab_id: None,
            last_reported_title: String::new(),
        }
    }

    fn current_tab(&self) -> &DocumentTab {
        &self.tabs[self.active_tab.min(self.tabs.len() - 1)]
    }

    fn current_tab_mut(&mut self) -> &mut DocumentTab {
        let idx = self.active_tab.min(self.tabs.len() - 1);
        self.active_tab = idx;
        &mut self.tabs[idx]
    }

    fn editor_id(tab_id: u64) -> Id {
        Id::new(("octoking_notepad_editor", tab_id))
    }

    fn save_prefs(&self, ctx: &mut ServiceContext) {
        let _ = ctx.settings.set_module_pref("notepad", &self.prefs);
        let _ = ctx.settings.save();
    }

    fn sync_window_title(&mut self, ctx: &mut ServiceContext) {
        let tab = self.current_tab();
        let dirty_mark = if tab.dirty { "*" } else { "" };
        let title = format!("OctoKing Notepad - {}{}", tab.display_name(), dirty_mark);
        if title != self.last_reported_title {
            self.last_reported_title = title.clone();
            ctx.push_command(ModuleCommand::SetTitle(title));
        }
    }

    fn new_tab(&mut self) {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let num = self.next_untitled_num;
        self.next_untitled_num += 1;
        self.tabs.push(DocumentTab::new_untitled(id, num));
        self.active_tab = self.tabs.len() - 1;
        self.focus_editor = true;
    }

    fn open_path(&mut self, path: &Path, ctx: &mut ServiceContext) -> Result<(), String> {
        if let Some(existing_idx) = self
            .tabs
            .iter()
            .position(|t| t.path.as_deref() == Some(path))
        {
            self.active_tab = existing_idx;
            self.focus_editor = true;
            return Ok(());
        }

        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let tab = DocumentTab::load_from_path(id, path)?;

        if self.tabs.len() == 1 && self.tabs[0].is_empty_initial() {
            self.tabs[0] = tab;
            self.active_tab = 0;
        } else {
            self.tabs.push(tab);
            self.active_tab = self.tabs.len() - 1;
        }

        ctx.settings.add_recent_file(path.to_path_buf());
        let _ = ctx.settings.save();
        self.focus_editor = true;
        Ok(())
    }

    fn open_file_dialog(&mut self, ctx: &mut ServiceContext) {
        if let Some(path) = ctx.open_file(
            "Open Text File",
            &[
                ("Text & Code Files", SUPPORTED_EXTENSIONS),
                ("All Files", &["*"]),
            ],
        ) {
            if let Err(err) = self.open_path(&path, ctx) {
                ctx.notify_error(err);
            }
        }
    }

    fn save_active(&mut self, ctx: &mut ServiceContext) -> bool {
        if let Some(path) = self.current_tab().path.clone() {
            match self.current_tab_mut().save_to_path(&path) {
                Ok(()) => {
                    ctx.settings.add_recent_file(path);
                    let _ = ctx.settings.save();
                    true
                }
                Err(err) => {
                    ctx.notify_error(err);
                    false
                }
            }
        } else {
            self.save_active_as(ctx)
        }
    }

    fn save_active_as(&mut self, ctx: &mut ServiceContext) -> bool {
        let default_name = self
            .current_tab()
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("Untitled.txt")
            .to_string();

        let Some(path) = ctx.save_file(
            "Save File As",
            &default_name,
            &[
                ("Text Documents", &["txt", "md", "log"]),
                ("All Files", &["*"]),
            ],
        ) else {
            return false;
        };

        match self.current_tab_mut().save_to_path(&path) {
            Ok(()) => {
                ctx.settings.add_recent_file(path);
                let _ = ctx.settings.save();
                true
            }
            Err(err) => {
                ctx.notify_error(err);
                false
            }
        }
    }

    fn request_close_tab(&mut self, tab_id: u64) {
        if let Some(idx) = self.tabs.iter().position(|t| t.id == tab_id) {
            if self.tabs[idx].dirty {
                self.active_tab = idx;
                self.pending_close_tab_id = Some(tab_id);
            } else {
                self.force_close_tab(tab_id);
            }
        }
    }

    fn force_close_tab(&mut self, tab_id: u64) {
        if let Some(idx) = self.tabs.iter().position(|t| t.id == tab_id) {
            if self.tabs.len() == 1 {
                let id = self.next_tab_id;
                self.next_tab_id += 1;
                let num = self.next_untitled_num;
                self.next_untitled_num += 1;
                self.tabs[0] = DocumentTab::new_untitled(id, num);
                self.active_tab = 0;
            } else {
                self.tabs.remove(idx);
                if self.active_tab >= self.tabs.len() {
                    self.active_tab = self.tabs.len() - 1;
                } else if idx < self.active_tab {
                    self.active_tab -= 1;
                }
            }
        }
        if self.pending_close_tab_id == Some(tab_id) {
            self.pending_close_tab_id = None;
        }
        self.focus_editor = true;
    }

    fn selection_range(tab: &DocumentTab) -> (usize, usize) {
        let total = tab.text.chars().count();
        let a = tab.last_cursor.0.min(total);
        let b = tab.last_cursor.1.min(total);
        (a.min(b), a.max(b))
    }

    fn do_undo(&mut self) {
        if self.current_tab_mut().undo() {
            self.focus_editor = true;
        }
    }

    fn do_redo(&mut self) {
        if self.current_tab_mut().redo() {
            self.focus_editor = true;
        }
    }

    fn do_copy(&mut self, ctx: &mut ServiceContext) {
        let tab = self.current_tab();
        let (start, end) = Self::selection_range(tab);
        if start == end {
            return;
        }
        let start_b = char_to_byte_idx(&tab.text, start);
        let end_b = char_to_byte_idx(&tab.text, end);
        let selected = tab.text[start_b..end_b].to_string();
        if let Err(err) = ctx.clipboard_set_text(&selected) {
            ctx.notify_warn(err);
        }
    }

    fn do_cut(&mut self, ctx: &mut ServiceContext) {
        let tab = self.current_tab();
        let (start, end) = Self::selection_range(tab);
        if start == end {
            return;
        }
        let start_b = char_to_byte_idx(&tab.text, start);
        let end_b = char_to_byte_idx(&tab.text, end);
        let selected = tab.text[start_b..end_b].to_string();
        if let Err(err) = ctx.clipboard_set_text(&selected) {
            ctx.notify_warn(err);
            return;
        }
        let tab = self.current_tab_mut();
        let prev_text = tab.text.clone();
        let prev_cursor = tab.last_cursor;
        let new_range = replace_char_range(&mut tab.text, (start, end), "");
        tab.apply_text_change(prev_text, prev_cursor);
        tab.pending_cursor = Some((new_range.0, new_range.0));
        self.focus_editor = true;
    }

    fn do_paste(&mut self, ctx: &mut ServiceContext) {
        let Some(clip) = ctx.clipboard_get_text() else {
            return;
        };
        let normalized = normalize_line_endings(&clip);
        let tab = self.current_tab_mut();
        let (start, end) = Self::selection_range(tab);
        let prev_text = tab.text.clone();
        let prev_cursor = tab.last_cursor;
        let new_range = replace_char_range(&mut tab.text, (start, end), &normalized);
        tab.apply_text_change(prev_text, prev_cursor);
        tab.pending_cursor = Some((new_range.1, new_range.1));
        self.focus_editor = true;
    }

    fn do_select_all(&mut self) {
        let tab = self.current_tab_mut();
        let total = tab.text.chars().count();
        tab.pending_cursor = Some((0, total));
        self.focus_editor = true;
    }

    fn insert_time_date(&mut self) {
        let stamp = Local::now().format("%H:%M %Y-%m-%d").to_string();
        let tab = self.current_tab_mut();
        let (start, end) = Self::selection_range(tab);
        let prev_text = tab.text.clone();
        let prev_cursor = tab.last_cursor;
        let new_range = replace_char_range(&mut tab.text, (start, end), &stamp);
        tab.apply_text_change(prev_text, prev_cursor);
        tab.pending_cursor = Some((new_range.1, new_range.1));
        self.focus_editor = true;
    }

    fn find_next(&mut self, forward: bool) {
        let query = self.find_query.clone();
        if query.is_empty() {
            return;
        }
        let case_sensitive = self.case_sensitive;
        let tab = self.current_tab_mut();
        let (sel_start, sel_end) = Self::selection_range(tab);
        let from_char = if forward {
            if sel_start != sel_end {
                sel_end
            } else {
                tab.last_cursor.1
            }
        } else {
            sel_start
        };
        if let Some((start, end)) =
            find_next_match(&tab.text, &query, from_char, case_sensitive, forward)
        {
            tab.pending_cursor = Some((start, end));
            tab.last_cursor = (start, end);
            self.focus_editor = true;
        }
    }

    fn replace_current_or_find(&mut self) {
        let query = self.find_query.clone();
        if query.is_empty() {
            return;
        }
        let replacement = self.replace_text.clone();
        let case_sensitive = self.case_sensitive;
        let tab = self.current_tab_mut();
        let (sel_start, sel_end) = Self::selection_range(tab);

        let selection_matches = if sel_start < sel_end {
            let sb = char_to_byte_idx(&tab.text, sel_start);
            let eb = char_to_byte_idx(&tab.text, sel_end);
            let slice = &tab.text[sb..eb];
            if case_sensitive {
                slice == query
            } else {
                slice.to_lowercase() == query.to_lowercase()
            }
        } else {
            false
        };

        if selection_matches {
            let prev_text = tab.text.clone();
            let prev_cursor = tab.last_cursor;
            let replaced = replace_char_range(&mut tab.text, (sel_start, sel_end), &replacement);
            tab.apply_text_change(prev_text, prev_cursor);
            tab.last_cursor = (replaced.1, replaced.1);
            if let Some(next) =
                find_next_match(&tab.text, &query, replaced.1, case_sensitive, true)
            {
                tab.pending_cursor = Some(next);
                tab.last_cursor = next;
            } else {
                tab.pending_cursor = Some((replaced.1, replaced.1));
            }
            self.focus_editor = true;
        } else {
            self.find_next(true);
        }
    }

    fn replace_all(&mut self, ctx: &mut ServiceContext) {
        let query = self.find_query.clone();
        if query.is_empty() {
            return;
        }
        let replacement = self.replace_text.clone();
        let case_sensitive = self.case_sensitive;
        let tab = self.current_tab_mut();
        let (new_text, count) =
            replace_all_occurrences(&tab.text, &query, &replacement, case_sensitive);
        if count > 0 {
            let prev_text = tab.text.clone();
            let prev_cursor = tab.last_cursor;
            tab.text = new_text;
            tab.apply_text_change(prev_text, prev_cursor);
            tab.pending_cursor = Some((0, 0));
            ctx.notify_info(format!("Replaced {count} occurrence(s)."));
            self.focus_editor = true;
        } else {
            ctx.notify_info("No matches found.");
        }
    }

    fn goto_line(&mut self, line_num: usize) {
        let tab = self.current_tab_mut();
        let max_lines = line_count(&tab.text);
        let clamped = line_num.clamp(1, max_lines);
        let char_idx = line_start_char_idx(&tab.text, clamped);
        tab.pending_cursor = Some((char_idx, char_idx));
        tab.last_cursor = (char_idx, char_idx);
        self.focus_editor = true;
    }

    fn handle_shortcuts(&mut self, ui: &egui::Ui, ctx: &mut ServiceContext) {
        let editor_id = Self::editor_id(self.current_tab().id);
        let has_editor_focus = ui.memory(|m| m.has_focus(editor_id));
        let any_focus_inside = has_editor_focus || !ui.ctx().wants_keyboard_input();

        if !any_focus_inside && self.active_tool == PanelTool::None {
            return;
        }

        // Intercept Undo / Redo before TextEdit sees Ctrl+Z / Ctrl+Y so our snapshot stack is authoritative.
        let mut trigger_undo = false;
        let mut trigger_redo = false;
        let mut trigger_new = false;
        let mut trigger_open = false;
        let mut trigger_save = false;
        let mut trigger_save_as = false;
        let mut trigger_close = false;
        let mut trigger_find = false;
        let mut trigger_replace = false;
        let mut trigger_goto = false;
        let mut trigger_time_date = false;
        let mut trigger_esc = false;

        ui.ctx().input_mut(|i| {
            if i.consume_key(Modifiers::COMMAND, Key::Z) {
                trigger_undo = true;
            }
            if i.consume_key(Modifiers::COMMAND, Key::Y)
                || i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
            {
                trigger_redo = true;
            }
            if i.consume_key(Modifiers::COMMAND, Key::N) {
                trigger_new = true;
            }
            if i.consume_key(Modifiers::COMMAND, Key::O) {
                trigger_open = true;
            }
            if i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::S) {
                trigger_save_as = true;
            } else if i.consume_key(Modifiers::COMMAND, Key::S) {
                trigger_save = true;
            }
            if i.consume_key(Modifiers::COMMAND, Key::W) {
                trigger_close = true;
            }
            if i.consume_key(Modifiers::COMMAND, Key::F) {
                trigger_find = true;
            }
            if i.consume_key(Modifiers::COMMAND, Key::H) {
                trigger_replace = true;
            }
            if i.consume_key(Modifiers::COMMAND, Key::G) {
                trigger_goto = true;
            }
            if i.consume_key(Modifiers::NONE, Key::F5) {
                trigger_time_date = true;
            }
            if self.active_tool != PanelTool::None && i.consume_key(Modifiers::NONE, Key::Escape) {
                trigger_esc = true;
            }
        });

        if trigger_undo {
            self.do_undo();
        }
        if trigger_redo {
            self.do_redo();
        }
        if trigger_new {
            self.new_tab();
        }
        if trigger_open {
            self.open_file_dialog(ctx);
        }
        if trigger_save {
            self.save_active(ctx);
        }
        if trigger_save_as {
            self.save_active_as(ctx);
        }
        if trigger_close {
            let id = self.current_tab().id;
            self.request_close_tab(id);
        }
        if trigger_find {
            self.active_tool = PanelTool::Find;
            self.focus_tool_input = true;
        }
        if trigger_replace {
            self.active_tool = PanelTool::Replace;
            self.focus_tool_input = true;
        }
        if trigger_goto {
            self.active_tool = PanelTool::GoToLine;
            let (line, _) = compute_line_col(&self.current_tab().text, self.current_tab().last_cursor.1);
            self.goto_input = line.to_string();
            self.focus_tool_input = true;
        }
        if trigger_time_date {
            self.insert_time_date();
        }
        if trigger_esc {
            self.active_tool = PanelTool::None;
            self.focus_editor = true;
        }
    }

    fn render_menu_bar(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        octoking_ui::classic_menu_bar(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("New            Ctrl+N").clicked() {
                    self.new_tab();
                    ui.close_menu();
                }
                if ui.button("Open...        Ctrl+O").clicked() {
                    ui.close_menu();
                    self.open_file_dialog(ctx);
                }
                if ui.button("Save           Ctrl+S").clicked() {
                    ui.close_menu();
                    self.save_active(ctx);
                }
                if ui.button("Save As...  Ctrl+Shift+S").clicked() {
                    ui.close_menu();
                    self.save_active_as(ctx);
                }

                let recents = ctx.settings.recent_files.clone();
                ui.menu_button("Recent Files", |ui| {
                    if recents.is_empty() {
                        ui.add_enabled(false, egui::Button::new("(No recent files)"));
                    } else {
                        for path in recents.iter().take(12) {
                            let label = path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .map(|name| format!("{name}  ({})", path.display()))
                                .unwrap_or_else(|| path.display().to_string());
                            if ui.button(label).clicked() {
                                ui.close_menu();
                                if let Err(err) = self.open_path(path, ctx) {
                                    ctx.notify_error(err);
                                }
                            }
                        }
                    }
                });

                classic_separator(ui);
                if ui.button("Close Tab      Ctrl+W").clicked() {
                    let id = self.current_tab().id;
                    self.request_close_tab(id);
                    ui.close_menu();
                }
            });

            ui.menu_button("Edit", |ui| {
                let can_undo = self.current_tab().undo.can_undo();
                let can_redo = self.current_tab().undo.can_redo();
                if ui
                    .add_enabled(can_undo, egui::Button::new("Undo           Ctrl+Z"))
                    .clicked()
                {
                    self.do_undo();
                    ui.close_menu();
                }
                if ui
                    .add_enabled(can_redo, egui::Button::new("Redo           Ctrl+Y"))
                    .clicked()
                {
                    self.do_redo();
                    ui.close_menu();
                }
                classic_separator(ui);
                if ui.button("Cut            Ctrl+X").clicked() {
                    self.do_cut(ctx);
                    ui.close_menu();
                }
                if ui.button("Copy           Ctrl+C").clicked() {
                    self.do_copy(ctx);
                    ui.close_menu();
                }
                if ui.button("Paste          Ctrl+V").clicked() {
                    self.do_paste(ctx);
                    ui.close_menu();
                }
                if ui.button("Select All     Ctrl+A").clicked() {
                    self.do_select_all();
                    ui.close_menu();
                }
                classic_separator(ui);
                if ui.button("Time/Date          F5").clicked() {
                    self.insert_time_date();
                    ui.close_menu();
                }
                classic_separator(ui);
                if ui.button("Find...        Ctrl+F").clicked() {
                    self.active_tool = PanelTool::Find;
                    self.focus_tool_input = true;
                    ui.close_menu();
                }
                if ui.button("Replace...     Ctrl+H").clicked() {
                    self.active_tool = PanelTool::Replace;
                    self.focus_tool_input = true;
                    ui.close_menu();
                }
                if ui.button("Go To Line...  Ctrl+G").clicked() {
                    self.active_tool = PanelTool::GoToLine;
                    let (line, _) =
                        compute_line_col(&self.current_tab().text, self.current_tab().last_cursor.1);
                    self.goto_input = line.to_string();
                    self.focus_tool_input = true;
                    ui.close_menu();
                }
            });

            ui.menu_button("Format", |ui| {
                if ui.checkbox(&mut self.prefs.word_wrap, "Word Wrap").clicked() {
                    self.save_prefs(ctx);
                    ui.close_menu();
                }
                classic_separator(ui);
                ui.menu_button("Font Style", |ui| {
                    if ui
                        .radio_value(
                            &mut self.prefs.font_style,
                            FontStyleChoice::Monospace,
                            "Monospace",
                        )
                        .clicked()
                    {
                        self.save_prefs(ctx);
                        ui.close_menu();
                    }
                    if ui
                        .radio_value(
                            &mut self.prefs.font_style,
                            FontStyleChoice::Proportional,
                            "Classic Proportional",
                        )
                        .clicked()
                    {
                        self.save_prefs(ctx);
                        ui.close_menu();
                    }
                });
                ui.menu_button("Font Size", |ui| {
                    for size in [10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0] {
                        let label = format!("{} pt", size as u32);
                        if ui
                            .radio_value(&mut self.prefs.font_size, size, label)
                            .clicked()
                        {
                            self.save_prefs(ctx);
                            ui.close_menu();
                        }
                    }
                });
                ui.menu_button("Line Endings", |ui| {
                    let mut current = self.current_tab().line_ending;
                    if ui.radio_value(&mut current, LineEnding::Crlf, "Windows (CRLF)").clicked()
                    {
                        let tab = self.current_tab_mut();
                        if tab.line_ending != LineEnding::Crlf {
                            tab.line_ending = LineEnding::Crlf;
                            tab.dirty = true;
                        }
                        ui.close_menu();
                    }
                    if ui.radio_value(&mut current, LineEnding::Lf, "Unix (LF)").clicked() {
                        let tab = self.current_tab_mut();
                        if tab.line_ending != LineEnding::Lf {
                            tab.line_ending = LineEnding::Lf;
                            tab.dirty = true;
                        }
                        ui.close_menu();
                    }
                });
            });

            ui.menu_button("View", |ui| {
                if ui
                    .checkbox(&mut self.prefs.show_status_bar, "Status Bar")
                    .clicked()
                {
                    self.save_prefs(ctx);
                    ui.close_menu();
                }
                if ui.button("Increase Font Size").clicked() {
                    self.prefs.font_size = (self.prefs.font_size + 2.0).min(28.0);
                    self.save_prefs(ctx);
                }
                if ui.button("Decrease Font Size").clicked() {
                    self.prefs.font_size = (self.prefs.font_size - 2.0).max(10.0);
                    self.save_prefs(ctx);
                }
            });

            ui.menu_button("Help", |ui| {
                if ui.button("Credits & About OctoKing").clicked() {
                    ctx.push_command(ModuleCommand::ShowCredits);
                    ui.close_menu();
                }
            });
        });
    }

    fn render_tab_strip(&mut self, ui: &mut egui::Ui) {
        let palette = active_palette(ui.ctx());
        let mut switch_to: Option<usize> = None;
        let mut close_id: Option<u64> = None;
        let mut add_new = false;

        egui::Frame::new()
            .fill(palette.panel_bg)
            .inner_margin(egui::Margin::symmetric(4, 3))
            .show(ui, |ui| {
                ScrollArea::horizontal()
                    .id_salt("notepad_tab_strip_scroll")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            for (idx, tab) in self.tabs.iter().enumerate() {
                                let is_active = idx == self.active_tab;
                                let dirty_prefix = if tab.dirty { "* " } else { "" };
                                let label = format!("{}{}", dirty_prefix, tab.display_name());
                                let font = egui::TextStyle::Small.resolve(ui.style());
                                let galley = ui.painter().layout_no_wrap(
                                    label,
                                    font,
                                    palette.text_primary,
                                );
                                let close_w = 14.0;
                                let tab_w = (galley.size().x + 14.0 + close_w + 6.0).max(76.0);
                                let tab_h = 22.0;
                                let (rect, resp) = ui.allocate_exact_size(
                                    Vec2::new(tab_w, tab_h),
                                    Sense::click(),
                                );

                                let close_rect = egui::Rect::from_min_size(
                                    egui::pos2(rect.right() - close_w - 4.0, rect.center().y - 7.0),
                                    Vec2::splat(14.0),
                                );
                                let close_resp = ui.interact(
                                    close_rect,
                                    Id::new(("tab_close", tab.id)),
                                    Sense::click(),
                                );

                                if ui.is_rect_visible(rect) {
                                    let bg = if is_active {
                                        palette.panel_bg_alt
                                    } else {
                                        palette.panel_bg
                                    };
                                    ui.painter().rect_filled(rect, CornerRadius::ZERO, bg);
                                    draw_bevel_rect(ui.painter(), rect, is_active, &palette);
                                    if is_active {
                                        ui.painter().rect_filled(
                                            egui::Rect::from_min_size(
                                                rect.min + Vec2::new(2.0, 2.0),
                                                Vec2::new(rect.width() - 4.0, 2.0),
                                            ),
                                            CornerRadius::ZERO,
                                            palette.title_active_start,
                                        );
                                    }
                                    let text_pos = egui::pos2(
                                        rect.left() + 7.0,
                                        rect.center().y - galley.size().y * 0.5,
                                    );
                                    ui.painter().galley(text_pos, galley, palette.text_primary);

                                    if close_resp.hovered() {
                                        ui.painter().rect_filled(
                                            close_rect,
                                            CornerRadius::ZERO,
                                            palette.selection_bg,
                                        );
                                    }
                                    let x_color = if close_resp.hovered() {
                                        palette.selection_text
                                    } else {
                                        palette.text_primary
                                    };
                                    let c = close_rect.shrink(3.5);
                                    ui.painter().line_segment(
                                        [c.left_top(), c.right_bottom()],
                                        egui::Stroke::new(1.3_f32, x_color),
                                    );
                                    ui.painter().line_segment(
                                        [c.right_top(), c.left_bottom()],
                                        egui::Stroke::new(1.3_f32, x_color),
                                    );
                                }

                                if close_resp.clicked() {
                                    close_id = Some(tab.id);
                                } else if resp.clicked() || resp.middle_clicked() {
                                    if resp.middle_clicked() {
                                        close_id = Some(tab.id);
                                    } else {
                                        switch_to = Some(idx);
                                    }
                                }
                            }

                            if classic_button(ui, "+ New").clicked() {
                                add_new = true;
                            }
                        });
                    });
            });

        if let Some(idx) = switch_to {
            self.active_tab = idx;
            self.focus_editor = true;
        }
        if let Some(id) = close_id {
            self.request_close_tab(id);
        }
        if add_new {
            self.new_tab();
        }
    }

    fn render_pending_close_banner(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        let Some(tab_id) = self.pending_close_tab_id else {
            return;
        };
        let Some(name) = self
            .tabs
            .iter()
            .find(|t| t.id == tab_id)
            .map(|t| t.display_name())
        else {
            self.pending_close_tab_id = None;
            return;
        };

        let palette = active_palette(ui.ctx());
        egui::Frame::new()
            .fill(palette.panel_bg_alt)
            .inner_margin(egui::Margin::symmetric(6, 4))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("Save changes to '{name}' before closing?"))
                            .strong(),
                    );
                    if classic_button(ui, "Save").clicked() {
                        if self.save_active(ctx) {
                            self.force_close_tab(tab_id);
                        }
                    }
                    if classic_button(ui, "Don't Save").clicked() {
                        self.force_close_tab(tab_id);
                    }
                    if classic_button(ui, "Cancel").clicked() {
                        self.pending_close_tab_id = None;
                    }
                });
            });
    }

    fn render_tool_strip(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        if self.active_tool == PanelTool::None {
            return;
        }

        let palette = active_palette(ui.ctx());
        egui::Frame::new()
            .fill(palette.panel_bg)
            .inner_margin(egui::Margin::symmetric(6, 4))
            .show(ui, |ui| match self.active_tool {
                PanelTool::None => {}
                PanelTool::Find | PanelTool::Replace => {
                    let matches = find_all_matches(
                        &self.current_tab().text,
                        &self.find_query,
                        self.case_sensitive,
                    );
                    let total = matches.len();
                    let cur_sel = Self::selection_range(self.current_tab());
                    let active_match_idx = matches
                        .iter()
                        .position(|&(s, e)| s == cur_sel.0 && e == cur_sel.1);

                    let count_label = if self.find_query.is_empty() {
                        String::new()
                    } else if total == 0 {
                        "0 matches".to_string()
                    } else if let Some(idx) = active_match_idx {
                        format!("{} of {}", idx + 1, total)
                    } else {
                        format!("{total} match(es)")
                    };

                    ui.horizontal(|ui| {
                        ui.label("Find:");
                        let find_resp = ui.add(
                            TextEdit::singleline(&mut self.find_query)
                                .desired_width(170.0)
                                .hint_text("Search text..."),
                        );
                        if self.focus_tool_input {
                            find_resp.request_focus();
                            self.focus_tool_input = false;
                        }
                        if find_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            let shift = ui.input(|i| i.modifiers.shift);
                            self.find_next(!shift);
                        }

                        if classic_button(ui, "Prev").clicked() {
                            self.find_next(false);
                        }
                        if classic_button(ui, "Next").clicked() {
                            self.find_next(true);
                        }
                        if classic_toggle_button(ui, "Aa", self.case_sensitive)
                            .on_hover_text("Match Case")
                            .clicked()
                        {
                            self.case_sensitive = !self.case_sensitive;
                        }
                        if !count_label.is_empty() {
                            ui.label(RichText::new(count_label).small().color(palette.text_muted));
                        }
                        if classic_button(ui, "x").clicked() {
                            self.active_tool = PanelTool::None;
                            self.focus_editor = true;
                        }
                    });

                    if self.active_tool == PanelTool::Replace {
                        ui.horizontal(|ui| {
                            ui.label("Replace:");
                            ui.add(
                                TextEdit::singleline(&mut self.replace_text)
                                    .desired_width(170.0)
                                    .hint_text("Replacement..."),
                            );
                            if classic_button(ui, "Replace").clicked() {
                                self.replace_current_or_find();
                            }
                            if classic_button(ui, "Replace All").clicked() {
                                self.replace_all(ctx);
                            }
                        });
                    }
                }
                PanelTool::GoToLine => {
                    let max_lines = line_count(&self.current_tab().text);
                    ui.horizontal(|ui| {
                        ui.label(format!("Go To Line (1..{max_lines}):"));
                        let goto_resp = ui.add(
                            TextEdit::singleline(&mut self.goto_input).desired_width(72.0),
                        );
                        if self.focus_tool_input {
                            goto_resp.request_focus();
                            self.focus_tool_input = false;
                        }
                        let submit_enter =
                            goto_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        if classic_button(ui, "Go").clicked() || submit_enter {
                            if let Ok(line) = self.goto_input.trim().parse::<usize>() {
                                self.goto_line(line);
                                self.active_tool = PanelTool::None;
                            }
                        }
                        if classic_button(ui, "Cancel").clicked() {
                            self.active_tool = PanelTool::None;
                            self.focus_editor = true;
                        }
                    });
                }
            });
    }

    fn render_editor(&mut self, ui: &mut egui::Ui, editor_height: f32) {
        let palette = active_palette(ui.ctx());
        let font_id = match self.prefs.font_style {
            FontStyleChoice::Monospace => FontId::new(self.prefs.font_size, FontFamily::Monospace),
            FontStyleChoice::Proportional => {
                FontId::new(self.prefs.font_size, FontFamily::Proportional)
            }
        };
        let word_wrap = self.prefs.word_wrap;
        let text_color = palette.text_primary;
        let focus_editor = self.focus_editor;
        self.focus_editor = false;

        let tab = self.current_tab_mut();
        let editor_id = Self::editor_id(tab.id);
        let prev_text = tab.text.clone();
        let prev_cursor = tab.last_cursor;
        let pending_cursor = tab.pending_cursor.take();

        if let Some((start_c, end_c)) = pending_cursor {
            if let Some(mut state) = TextEdit::load_state(ui.ctx(), editor_id) {
                state.cursor.set_char_range(Some(CCursorRange::two(
                    CCursor::new(start_c),
                    CCursor::new(end_c),
                )));
                state.store(ui.ctx(), editor_id);
            }
        }

        let rect_frame = egui::Frame::new()
            .fill(palette.surface_bg)
            .inner_margin(egui::Margin::same(3));

        let inner = rect_frame.show(ui, |ui| {
            ui.set_min_height((editor_height - 6.0).max(40.0));
            ui.set_max_height((editor_height - 6.0).max(40.0));

            let mut layouter = |ui: &egui::Ui, buf: &str, wrap_width: f32| {
                let effective_wrap = if word_wrap { wrap_width } else { f32::INFINITY };
                let job = LayoutJob::simple(
                    buf.to_string(),
                    font_id.clone(),
                    text_color,
                    effective_wrap,
                );
                ui.fonts(|f| f.layout_job(job))
            };

            let scroll = if word_wrap {
                ScrollArea::vertical()
            } else {
                ScrollArea::both()
            };

            let output = scroll
                .id_salt(("notepad_scroll", tab.id))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let edit = TextEdit::multiline(&mut tab.text)
                        .id(editor_id)
                        .frame(false)
                        .desired_width(if word_wrap {
                            ui.available_width()
                        } else {
                            f32::INFINITY
                        })
                        .desired_rows(20)
                        .layouter(&mut layouter);
                    edit.show(ui)
                })
                .inner;

            if focus_editor {
                output.response.request_focus();
            }

            if let Some(range) = output.cursor_range {
                let a = range.secondary.ccursor.index;
                let b = range.primary.ccursor.index;
                tab.last_cursor = (a, b);
            } else if let Some((start_c, end_c)) = pending_cursor {
                tab.last_cursor = (start_c, end_c);
            }

            if output.response.changed() && tab.text != prev_text {
                tab.apply_text_change(prev_text, prev_cursor);
            }
        });

        draw_bevel_rect(ui.painter(), inner.response.rect, false, &palette);
    }

    fn render_status_bar(&self, ui: &mut egui::Ui) {
        if !self.prefs.show_status_bar {
            return;
        }
        let tab = self.current_tab();
        let (line, col) = compute_line_col(&tab.text, tab.last_cursor.1);
        let chars = count_chars(&tab.text);
        let words = count_words(&tab.text);
        let enc = tab.encoding.label();
        let eol = tab.line_ending.label();
        let state = if tab.dirty { "Modified" } else { "Clean" };

        classic_status_bar(ui, |ui| {
            classic_status_pane(ui, &format!("Ln {line}, Col {col}"), 96.0);
            classic_status_pane(ui, &format!("{chars} chars"), 72.0);
            classic_status_pane(ui, &format!("{words} words"), 72.0);
            classic_status_pane(ui, &format!("{enc} ({eol})"), 102.0);
            classic_status_pane(ui, state, 68.0);
        });
    }
}

impl OctoModule for NotepadModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "notepad",
            name: "OctoKing Notepad",
            description: "Classic fast plain-text editor with tabs, find/replace, and encoding.",
            category: ModuleCategory::Accessories,
            icon: IconId::Notepad,
            default_size: [680.0, 480.0],
            supported_extensions: SUPPORTED_EXTENSIONS,
        }
    }

    fn on_init(&mut self, ctx: &mut ServiceContext) {
        if let Some(saved) = ctx.settings.get_module_pref::<NotepadPrefs>("notepad") {
            self.prefs = saved;
            self.prefs.font_size = self.prefs.font_size.clamp(10.0, 28.0);
        }
        self.sync_window_title(ctx);
    }

    fn on_open_file(&mut self, path: &Path, ctx: &mut ServiceContext) -> Result<(), String> {
        self.open_path(path, ctx)?;
        self.sync_window_title(ctx);
        Ok(())
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        self.handle_shortcuts(ui, ctx);
        self.render_menu_bar(ui, ctx);
        self.render_tab_strip(ui);
        self.render_pending_close_banner(ui, ctx);
        self.render_tool_strip(ui, ctx);

        let status_reserve = if self.prefs.show_status_bar { 28.0 } else { 2.0 };
        let editor_height = (ui.available_height() - status_reserve).max(60.0);
        self.render_editor(ui, editor_height);
        self.render_status_bar(ui);
        self.sync_window_title(ctx);
    }

    fn has_unsaved_changes(&self) -> bool {
        self.tabs.iter().any(|t| t.dirty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{decode_bytes, encode_for_save, TextEncoding};

    #[test]
    fn line_and_col_computation_works() {
        let text = "hello\nworld\nabc";
        assert_eq!(compute_line_col(text, 0), (1, 1));
        assert_eq!(compute_line_col(text, 5), (1, 6));
        assert_eq!(compute_line_col(text, 6), (2, 1));
        assert_eq!(compute_line_col(text, 9), (2, 4));
        assert_eq!(compute_line_col(text, 12), (3, 1));
        assert_eq!(compute_line_col(text, 15), (3, 4));
    }

    #[test]
    fn find_and_replace_respects_case_and_unicode() {
        let text = "Hello hello café HELLO";
        let insensitive = find_all_matches(text, "hello", false);
        assert_eq!(insensitive, vec![(0, 5), (6, 11), (17, 22)]);

        let sensitive = find_all_matches(text, "hello", true);
        assert_eq!(sensitive, vec![(6, 11)]);

        let next = find_next_match(text, "hello", 7, false, true);
        assert_eq!(next, Some((17, 22)));

        let wrapped = find_next_match(text, "hello", 18, false, true);
        assert_eq!(wrapped, Some((0, 5)));

        let (replaced, count) = replace_all_occurrences(text, "hello", "hi", false);
        assert_eq!(count, 3);
        assert_eq!(replaced, "hi hi café hi");
    }

    #[test]
    fn undo_and_redo_snapshots_round_trip() {
        let mut tab = DocumentTab::new_untitled(1, 1);
        let prev = tab.text.clone();
        tab.text = "first".to_string();
        tab.apply_text_change(prev, (0, 0));
        tab.last_cursor = (5, 5);

        let prev2 = tab.text.clone();
        tab.text = "first second".to_string();
        tab.apply_text_change(prev2, (5, 5));
        tab.last_cursor = (12, 12);

        assert!(tab.dirty);
        assert!(tab.undo());
        assert_eq!(tab.text, "first");
        assert!(tab.dirty);

        assert!(tab.undo());
        assert_eq!(tab.text, "");
        assert!(!tab.dirty);

        assert!(tab.redo());
        assert_eq!(tab.text, "first");
        assert!(tab.redo());
        assert_eq!(tab.text, "first second");
        assert!(!tab.redo());
    }

    #[test]
    fn file_save_load_round_trip_preserves_bom_and_crlf() {
        let raw_with_bom = b"\xEF\xBB\xBFLine one\r\nLine two\r\n";
        let (decoded, enc, eol) = decode_bytes(raw_with_bom);
        assert_eq!(enc, TextEncoding::Utf8Bom);
        assert_eq!(eol, LineEnding::Crlf);
        assert_eq!(decoded, "Line one\nLine two\n");

        let dir = std::env::temp_dir().join("octoking_notepad_test_roundtrip");
        let _ = std::fs::create_dir_all(&dir);
        let file_path = dir.join("sample.txt");

        let mut tab = DocumentTab::new_untitled(1, 1);
        tab.text = decoded;
        tab.encoding = enc;
        tab.line_ending = eol;
        tab.save_to_path(&file_path).expect("save succeeds");
        assert!(!tab.dirty);

        let loaded = DocumentTab::load_from_path(2, &file_path).expect("load succeeds");
        assert_eq!(loaded.encoding, TextEncoding::Utf8Bom);
        assert_eq!(loaded.line_ending, LineEnding::Crlf);
        assert_eq!(loaded.text, "Line one\nLine two\n");

        let saved_bytes = encode_for_save(&loaded.text, loaded.encoding, loaded.line_ending);
        assert_eq!(saved_bytes, raw_with_bom);

        let _ = std::fs::remove_file(&file_path);
        let _ = std::fs::remove_dir(&dir);
    }
}
