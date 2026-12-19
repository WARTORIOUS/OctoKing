pub mod engine;

use std::time::{Duration, Instant};

use chrono::Local;
use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Id, Key, Order, RichText, Sense,
    Stroke, StrokeKind, TextEdit, Vec2,
};
use octoking_core::{IconId, ModuleCategory, ModuleCommand, ModuleMeta, OctoModule, ServiceContext};
use octoking_ui::{
    active_palette, bevel_frame_sunken, classic_button, classic_button_sized, classic_menu_bar,
    classic_status_bar, classic_status_pane, classic_toggle_button, classic_toolbar_strip,
    classic_vertical_separator, draw_bevel_rect, RetroPalette, ThemePreset,
};

use crate::engine::{
    auto_prune_notes, box_of, compute_all_candidates, compute_conflicts, count_digits, digit_bit,
    find_hint, format_duration, format_puzzle_compact, generate_daily_puzzle, generate_puzzle, idx,
    is_solved, parse_puzzle_text, row_col, validate_custom_puzzle, BoardSnapshot, CustomValidation,
    Difficulty, GameMode, Hint, SudokuPrefs, CELL_COUNT, GRID_SIZE,
};

const PREFS_KEY: &str = "sudoku_prefs";

struct BoardThemeColors {
    cell_bg: Color32,
    cell_peer_bg: Color32,
    cell_same_digit_bg: Color32,
    cell_selected_bg: Color32,
    cell_conflict_bg: Color32,
    cell_hint_bg: Color32,
    grid_thin: Color32,
    grid_thick: Color32,
    given_text: Color32,
    player_text: Color32,
    conflict_text: Color32,
    note_text: Color32,
    note_match_text: Color32,
    pause_curtain_bg: Color32,
    pause_curtain_text: Color32,
    daily_badge_bg: Color32,
    daily_badge_text: Color32,
}

impl BoardThemeColors {
    fn from_palette(palette: &RetroPalette) -> Self {
        match palette.preset {
            ThemePreset::RetroDark => Self {
                cell_bg: Color32::from_rgb(0x1E, 0x22, 0x2A),
                cell_peer_bg: Color32::from_rgb(0x28, 0x30, 0x3E),
                cell_same_digit_bg: Color32::from_rgb(0x2E, 0x42, 0x5C),
                cell_selected_bg: Color32::from_rgb(0x26, 0x54, 0x8A),
                cell_conflict_bg: Color32::from_rgb(0x5E, 0x24, 0x28),
                cell_hint_bg: Color32::from_rgb(0x4E, 0x46, 0x1E),
                grid_thin: Color32::from_rgb(0x48, 0x50, 0x5E),
                grid_thick: Color32::from_rgb(0xB8, 0xC2, 0xD0),
                given_text: Color32::from_rgb(0xF0, 0xF2, 0xF6),
                player_text: Color32::from_rgb(0x6E, 0xB5, 0xFF),
                conflict_text: Color32::from_rgb(0xFF, 0x70, 0x70),
                note_text: Color32::from_rgb(0x9A, 0xA4, 0xB2),
                note_match_text: Color32::from_rgb(0xFF, 0xDC, 0x6E),
                pause_curtain_bg: Color32::from_rgb(0x25, 0x2A, 0x34),
                pause_curtain_text: Color32::from_rgb(0xEC, 0xEE, 0xF2),
                daily_badge_bg: Color32::from_rgb(0x1E, 0x4E, 0x8C),
                daily_badge_text: Color32::from_rgb(0xFF, 0xE8, 0x90),
            },
            ThemePreset::ClassicTeal | ThemePreset::ClassicSlate => Self {
                cell_bg: Color32::WHITE,
                cell_peer_bg: Color32::from_rgb(0xEA, 0xF0, 0xF8),
                cell_same_digit_bg: Color32::from_rgb(0xC6, 0xDA, 0xF4),
                cell_selected_bg: Color32::from_rgb(0xFF, 0xF2, 0xB2),
                cell_conflict_bg: Color32::from_rgb(0xFF, 0xD0, 0xD0),
                cell_hint_bg: Color32::from_rgb(0xC8, 0xF0, 0xC8),
                grid_thin: Color32::from_rgb(0xA4, 0xAC, 0xB8),
                grid_thick: Color32::from_rgb(0x00, 0x00, 0x00),
                given_text: Color32::from_rgb(0x00, 0x00, 0x00),
                player_text: Color32::from_rgb(0x00, 0x26, 0x99),
                conflict_text: Color32::from_rgb(0xC8, 0x00, 0x00),
                note_text: Color32::from_rgb(0x50, 0x58, 0x66),
                note_match_text: Color32::from_rgb(0x00, 0x26, 0x99),
                pause_curtain_bg: Color32::from_rgb(0xD4, 0xD0, 0xC8),
                pause_curtain_text: Color32::from_rgb(0x00, 0x00, 0x80),
                daily_badge_bg: Color32::from_rgb(0x00, 0x00, 0x80),
                daily_badge_text: Color32::from_rgb(0xFF, 0xE8, 0x7A),
            },
        }
    }
}

#[derive(Debug, Clone)]
struct VictorySummary {
    mode_label: String,
    elapsed_secs: u32,
    mistakes: u32,
    hints_used: u32,
    new_best: bool,
    streak: u32,
}

#[derive(Debug, Clone)]
enum CustomWarning {
    MultipleSolutions([u8; CELL_COUNT]),
}

pub struct SudokuModule {
    initialized: bool,
    prefs: SudokuPrefs,

    mode: GameMode,
    givens: [bool; CELL_COUNT],
    board: [u8; CELL_COUNT],
    solution: Option<[u8; CELL_COUNT]>,
    notes: [u16; CELL_COUNT],

    selected: Option<(usize, usize)>,
    notes_mode: bool,
    paused: bool,
    won: bool,
    custom_editing: bool,

    mistakes: u32,
    hints_used: u32,
    active_hint: Option<Hint>,
    status_message: String,

    elapsed_before_run: Duration,
    run_started_at: Option<Instant>,
    seed_counter: u64,

    undo_stack: Vec<BoardSnapshot>,
    redo_stack: Vec<BoardSnapshot>,

    // Modals
    show_victory: bool,
    victory_summary: Option<VictorySummary>,
    show_stats: bool,
    confirm_reset_stats: bool,
    show_paste_modal: bool,
    paste_buffer: String,
    paste_error: Option<String>,
    custom_warning: Option<CustomWarning>,
    custom_pending_grid: Option<[u8; CELL_COUNT]>,
}

impl Default for SudokuModule {
    fn default() -> Self {
        Self::new()
    }
}

impl SudokuModule {
    pub fn new() -> Self {
        let now_seed = chrono::Utc::now().timestamp_nanos_opt().unwrap_or(1) as u64;
        Self {
            initialized: false,
            prefs: SudokuPrefs::default(),
            mode: GameMode::Standard(Difficulty::Medium),
            givens: [false; CELL_COUNT],
            board: [0; CELL_COUNT],
            solution: None,
            notes: [0; CELL_COUNT],
            selected: Some((4, 4)),
            notes_mode: false,
            paused: false,
            won: false,
            custom_editing: false,
            mistakes: 0,
            hints_used: 0,
            active_hint: None,
            status_message: "Select a cell and press 1-9 to play.".to_string(),
            elapsed_before_run: Duration::ZERO,
            run_started_at: None,
            seed_counter: now_seed ^ 0x4F63_746F_5375_646F,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            show_victory: false,
            victory_summary: None,
            show_stats: false,
            confirm_reset_stats: false,
            show_paste_modal: false,
            paste_buffer: String::new(),
            paste_error: None,
            custom_warning: None,
            custom_pending_grid: None,
        }
    }

    fn next_seed(&mut self) -> u64 {
        self.seed_counter = self.seed_counter.wrapping_add(0x9E37_79B9_7F4A_7C15);
        self.seed_counter
    }

    fn save_prefs(&self, ctx: &mut ServiceContext) {
        let _ = ctx.settings.set_module_pref(PREFS_KEY, &self.prefs);
        let _ = ctx.settings.save();
    }

    fn ensure_initialized(&mut self, ctx: &mut ServiceContext) {
        if self.initialized {
            return;
        }
        self.initialized = true;
        if let Some(loaded) = ctx.settings.get_module_pref::<SudokuPrefs>(PREFS_KEY) {
            self.prefs = loaded;
        }
        let diff = self.prefs.last_difficulty;
        self.start_standard_game(diff, None);
    }

    fn start_standard_game(&mut self, difficulty: Difficulty, seed_override: Option<u64>) {
        let seed = seed_override.unwrap_or_else(|| self.next_seed());
        let gen = generate_puzzle(difficulty, seed);
        self.load_puzzle(
            GameMode::Standard(difficulty),
            gen.puzzle,
            Some(gen.solution),
            format!(
                "New {} puzzle ({} clues). Good luck!",
                difficulty.label(),
                gen.clue_count
            ),
        );
        self.prefs.last_difficulty = difficulty;
    }

    fn start_daily_game(&mut self) {
        let today = Local::now().date_naive();
        let gen = generate_daily_puzzle(today);
        let already = self.prefs.last_daily_solved.as_deref()
            == Some(today.format("%Y-%m-%d").to_string().as_str());
        let msg = if already {
            format!(
                "Daily Puzzle {} ({}, {} clues) - already solved today!",
                today.format("%Y-%m-%d"),
                gen.difficulty.label(),
                gen.clue_count
            )
        } else {
            format!(
                "Daily Puzzle {} ({}, {} clues). Good luck!",
                today.format("%Y-%m-%d"),
                gen.difficulty.label(),
                gen.clue_count
            )
        };
        self.load_puzzle(
            GameMode::Daily {
                date: today,
                difficulty: gen.difficulty,
            },
            gen.puzzle,
            Some(gen.solution),
            msg,
        );
    }

    fn load_puzzle(
        &mut self,
        mode: GameMode,
        puzzle: [u8; CELL_COUNT],
        solution: Option<[u8; CELL_COUNT]>,
        message: String,
    ) {
        self.mode = mode;
        self.board = puzzle;
        self.givens = puzzle.map(|v| v != 0);
        self.solution = solution;
        self.notes = [0; CELL_COUNT];
        self.notes_mode = false;
        self.paused = false;
        self.won = false;
        self.custom_editing = false;
        self.mistakes = 0;
        self.hints_used = 0;
        self.active_hint = None;
        self.status_message = message;
        self.elapsed_before_run = Duration::ZERO;
        self.run_started_at = Some(Instant::now());
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.show_victory = false;
        self.victory_summary = None;
        self.custom_warning = None;
        self.custom_pending_grid = None;

        // Select first empty cell if available.
        self.selected = (0..CELL_COUNT)
            .find(|&i| self.board[i] == 0)
            .map(row_col)
            .or(Some((4, 4)));
    }

    fn enter_custom_mode(&mut self) {
        self.pause_timer();
        self.custom_editing = true;
        self.paused = false;
        self.won = false;
        self.active_hint = None;
        self.show_victory = false;
        self.custom_warning = None;
        self.custom_pending_grid = None;
        self.board = [0; CELL_COUNT];
        self.givens = [false; CELL_COUNT];
        self.solution = None;
        self.notes = [0; CELL_COUNT];
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.selected = Some((0, 0));
        self.status_message =
            "Custom Entry: type clues 1-9 or click Paste, then Validate & Play.".to_string();
    }

    fn restart_current_puzzle(&mut self) {
        if self.custom_editing {
            self.board = [0; CELL_COUNT];
            self.notes = [0; CELL_COUNT];
            self.undo_stack.clear();
            self.redo_stack.clear();
            self.status_message = "Cleared custom grid.".to_string();
            return;
        }
        let mut initial = [0u8; CELL_COUNT];
        for (i, cell) in initial.iter_mut().enumerate() {
            if self.givens[i] {
                *cell = self.board[i];
            }
        }
        self.load_puzzle(
            self.mode,
            initial,
            self.solution,
            "Restarted current puzzle.".to_string(),
        );
    }

    fn current_elapsed(&self) -> Duration {
        match self.run_started_at {
            Some(started) => self.elapsed_before_run + started.elapsed(),
            None => self.elapsed_before_run,
        }
    }

    fn pause_timer(&mut self) {
        if let Some(started) = self.run_started_at.take() {
            self.elapsed_before_run += started.elapsed();
        }
    }

    fn resume_timer(&mut self) {
        if !self.paused && !self.won && !self.custom_editing && self.run_started_at.is_none() {
            self.run_started_at = Some(Instant::now());
        }
    }

    fn toggle_pause(&mut self) {
        if self.won || self.custom_editing {
            return;
        }
        if self.paused {
            self.paused = false;
            self.resume_timer();
            self.status_message = "Resumed.".to_string();
        } else {
            self.paused = true;
            self.pause_timer();
            self.status_message = "Game paused. Press P or click board to resume.".to_string();
        }
    }

    fn snapshot(&self) -> BoardSnapshot {
        BoardSnapshot {
            board: self.board,
            notes: self.notes,
        }
    }

    fn push_undo(&mut self) {
        let snap = self.snapshot();
        if self.undo_stack.last() != Some(&snap) {
            self.undo_stack.push(snap);
            self.redo_stack.clear();
        }
    }

    pub fn undo(&mut self) -> bool {
        if self.paused || self.won {
            return false;
        }
        if let Some(prev) = self.undo_stack.pop() {
            let cur = self.snapshot();
            self.redo_stack.push(cur);
            self.board = prev.board;
            self.notes = prev.notes;
            self.active_hint = None;
            self.status_message = "Undid last move.".to_string();
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if self.paused || self.won {
            return false;
        }
        if let Some(next) = self.redo_stack.pop() {
            let cur = self.snapshot();
            self.undo_stack.push(cur);
            self.board = next.board;
            self.notes = next.notes;
            self.active_hint = None;
            self.status_message = "Redid move.".to_string();
            true
        } else {
            false
        }
    }

    pub fn place_digit(&mut self, digit: u8, as_note: bool, ctx: Option<&mut ServiceContext>) {
        if self.paused || self.won || !(1..=9).contains(&digit) {
            return;
        }
        let Some((r, c)) = self.selected else {
            return;
        };
        let i = idx(r, c);

        if self.custom_editing {
            self.push_undo();
            self.board[i] = digit;
            self.notes[i] = 0;
            self.status_message = format!("Custom clue R{}C{} = {}.", r + 1, c + 1, digit);
            return;
        }

        if self.givens[i] {
            self.status_message = "Cannot modify a given clue.".to_string();
            return;
        }

        if as_note {
            if self.board[i] != 0 {
                self.status_message = "Clear the cell before adding pencil notes.".to_string();
                return;
            }
            self.push_undo();
            self.notes[i] ^= digit_bit(digit);
            self.active_hint = None;
            return;
        }

        if self.board[i] == digit {
            // Clicking same digit again leaves it unchanged (or users press Erase).
            return;
        }

        self.push_undo();
        self.board[i] = digit;
        self.notes[i] = 0;
        self.active_hint = None;

        if self.prefs.auto_prune_notes {
            auto_prune_notes(&mut self.notes, r, c, digit);
        }

        // Count mistake if it conflicts with current board OR disagrees with known solution.
        let conflicts = compute_conflicts(&self.board);
        let wrong_vs_sol = self
            .solution
            .is_some_and(|sol| sol[i] != digit);
        if conflicts[i] || wrong_vs_sol {
            self.mistakes = self.mistakes.saturating_add(1);
            if conflicts[i] {
                self.status_message = format!("Conflict: {} already exists in row, col, or box.", digit);
            } else if self.prefs.highlight_mistakes_vs_solution {
                self.status_message = format!("R{}C{} = {} does not match the solution.", r + 1, c + 1, digit);
            } else {
                self.status_message = format!("Placed {} at R{}C{}.", digit, r + 1, c + 1);
            }
        } else {
            self.status_message = format!("Placed {} at R{}C{}.", digit, r + 1, c + 1);
        }

        if is_solved(&self.board) {
            self.handle_victory(ctx);
        }
    }

    pub fn erase_selected(&mut self) {
        if self.paused || self.won {
            return;
        }
        let Some((r, c)) = self.selected else {
            return;
        };
        let i = idx(r, c);
        if !self.custom_editing && self.givens[i] {
            return;
        }
        if self.board[i] == 0 && self.notes[i] == 0 {
            return;
        }
        self.push_undo();
        self.board[i] = 0;
        self.notes[i] = 0;
        self.active_hint = None;
        self.status_message = format!("Cleared R{}C{}.", r + 1, c + 1);
    }

    pub fn auto_fill_notes(&mut self) {
        if self.paused || self.won || self.custom_editing {
            return;
        }
        let cands = compute_all_candidates(&self.board);
        if cands == self.notes {
            self.status_message = "Pencil notes are already up to date.".to_string();
            return;
        }
        self.push_undo();
        self.notes = cands;
        self.status_message = "Auto-filled pencil notes for all empty cells.".to_string();
    }

    fn clear_all_notes(&mut self) {
        if self.paused || self.won || self.custom_editing {
            return;
        }
        if self.notes.iter().all(|&n| n == 0) {
            return;
        }
        self.push_undo();
        self.notes = [0; CELL_COUNT];
        self.status_message = "Cleared all pencil notes.".to_string();
    }

    fn trigger_hint(&mut self, ctx: &mut ServiceContext) {
        if self.paused || self.won || self.custom_editing {
            return;
        }

        // Second press on the exact same active hint applies it cleanly!
        if let Some(hint) = self.active_hint.clone() {
            let i = idx(hint.row, hint.col);
            if self.board[i] != hint.digit && !self.givens[i] {
                self.selected = Some((hint.row, hint.col));
                self.push_undo();
                self.board[i] = hint.digit;
                self.notes[i] = 0;
                if self.prefs.auto_prune_notes {
                    auto_prune_notes(&mut self.notes, hint.row, hint.col, hint.digit);
                }
                self.active_hint = None;
                self.status_message = format!(
                    "Applied hint: R{}C{} = {}.",
                    hint.row + 1,
                    hint.col + 1,
                    hint.digit
                );
                if is_solved(&self.board) {
                    self.handle_victory(Some(ctx));
                }
                return;
            }
        }

        match find_hint(&self.board, self.solution.as_ref(), self.selected) {
            Some(hint) => {
                self.selected = Some((hint.row, hint.col));
                self.hints_used = self.hints_used.saturating_add(1);
                self.status_message = format!("{} (press H again to apply)", hint.message);
                self.active_hint = Some(hint);
            }
            None => {
                self.status_message = "No hint available for the current board.".to_string();
            }
        }
    }

    fn handle_victory(&mut self, ctx: Option<&mut ServiceContext>) {
        self.pause_timer();
        self.won = true;
        self.active_hint = None;
        let secs = self.current_elapsed().as_secs() as u32;
        let new_best = self.prefs.record_win(self.mode, secs, self.hints_used);
        if let Some(service_ctx) = ctx {
            self.save_prefs(service_ctx);
        }
        self.victory_summary = Some(VictorySummary {
            mode_label: self.mode.status_label(),
            elapsed_secs: secs,
            mistakes: self.mistakes,
            hints_used: self.hints_used,
            new_best,
            streak: self.prefs.current_streak,
        });
        self.show_victory = true;
        self.status_message = format!(
            "Puzzle solved in {}! Mistakes: {}, Hints: {}.",
            format_duration(secs),
            self.mistakes,
            self.hints_used
        );
    }

    fn validate_and_play_custom(&mut self) {
        let grid = self.board;
        match validate_custom_puzzle(&grid) {
            CustomValidation::Unique(sol) => {
                let clues = grid.iter().filter(|&&v| v != 0).count();
                self.load_puzzle(
                    GameMode::Custom,
                    grid,
                    Some(sol),
                    format!("Custom puzzle verified unique ({} clues). Play!", clues),
                );
            }
            CustomValidation::MultipleSolutions(sol) => {
                self.custom_pending_grid = Some(grid);
                self.custom_warning = Some(CustomWarning::MultipleSolutions(sol));
                self.status_message =
                    "Warning: puzzle has multiple solutions. Choose Play Anyway or add clues."
                        .to_string();
            }
            CustomValidation::Unsolvable => {
                self.status_message =
                    "Custom puzzle has NO valid solution. Please check your clues.".to_string();
            }
            CustomValidation::HasConflicts => {
                self.status_message =
                    "Custom puzzle has duplicate conflicting clues (marked in red).".to_string();
            }
            CustomValidation::TooFewClues(_) => {
                self.status_message = "Enter at least one clue before validating.".to_string();
            }
        }
    }

    fn handle_keyboard(&mut self, ui: &egui::Ui, ctx: &mut ServiceContext) {
        let any_modal = self.show_victory || self.show_stats || self.show_paste_modal || self.custom_warning.is_some();
        if ui.ctx().wants_keyboard_input() || any_modal {
            return;
        }

        let input = ui.ctx().input(|i| {
            let mods = i.modifiers;
            let mut actions = Vec::new();

            if i.key_pressed(Key::F2) {
                actions.push(KeyAction::NewGame);
            }
            if i.key_pressed(Key::P) && !mods.ctrl && !mods.alt {
                actions.push(KeyAction::Pause);
            }
            if i.key_pressed(Key::N) && !mods.ctrl && !mods.alt {
                actions.push(KeyAction::ToggleNotes);
            }
            if i.key_pressed(Key::H) && !mods.ctrl && !mods.alt {
                actions.push(KeyAction::Hint);
            }
            if mods.command && i.key_pressed(Key::Z) {
                if mods.shift {
                    actions.push(KeyAction::Redo);
                } else {
                    actions.push(KeyAction::Undo);
                }
            }
            if mods.command && i.key_pressed(Key::Y) {
                actions.push(KeyAction::Redo);
            }

            if i.key_pressed(Key::ArrowUp) || (!mods.ctrl && i.key_pressed(Key::W)) {
                actions.push(KeyAction::Move(-1, 0));
            }
            if i.key_pressed(Key::ArrowDown) || (!mods.ctrl && i.key_pressed(Key::S)) {
                actions.push(KeyAction::Move(1, 0));
            }
            if i.key_pressed(Key::ArrowLeft) || (!mods.ctrl && i.key_pressed(Key::A)) {
                actions.push(KeyAction::Move(0, -1));
            }
            if i.key_pressed(Key::ArrowRight) || (!mods.ctrl && i.key_pressed(Key::D)) {
                actions.push(KeyAction::Move(0, 1));
            }

            if i.key_pressed(Key::Backspace)
                || i.key_pressed(Key::Delete)
                || i.key_pressed(Key::Num0)
            {
                actions.push(KeyAction::Erase);
            }

            let num_keys = [
                (Key::Num1, 1u8),
                (Key::Num2, 2),
                (Key::Num3, 3),
                (Key::Num4, 4),
                (Key::Num5, 5),
                (Key::Num6, 6),
                (Key::Num7, 7),
                (Key::Num8, 8),
                (Key::Num9, 9),
            ];
            if !mods.ctrl && !mods.alt {
                for (key, d) in num_keys {
                    if i.key_pressed(key) {
                        actions.push(KeyAction::Digit(d, mods.shift));
                    }
                }
            }
            actions
        });

        for action in input {
            match action {
                KeyAction::NewGame => {
                    let diff = self.mode.difficulty_opt().unwrap_or(self.prefs.last_difficulty);
                    self.start_standard_game(diff, None);
                    self.save_prefs(ctx);
                }
                KeyAction::Pause => self.toggle_pause(),
                KeyAction::ToggleNotes => {
                    if !self.custom_editing {
                        self.notes_mode = !self.notes_mode;
                        self.status_message = if self.notes_mode {
                            "Notes mode ON (press 1-9 to toggle pencil marks).".to_string()
                        } else {
                            "Notes mode OFF.".to_string()
                        };
                    }
                }
                KeyAction::Hint => self.trigger_hint(ctx),
                KeyAction::Undo => {
                    self.undo();
                }
                KeyAction::Redo => {
                    self.redo();
                }
                KeyAction::Move(dr, dc) => {
                    let (r, c) = self.selected.unwrap_or((4, 4));
                    let nr = ((r as isize + dr).rem_euclid(GRID_SIZE as isize)) as usize;
                    let nc = ((c as isize + dc).rem_euclid(GRID_SIZE as isize)) as usize;
                    self.selected = Some((nr, nc));
                }
                KeyAction::Erase => self.erase_selected(),
                KeyAction::Digit(d, shift) => {
                    let as_note = !self.custom_editing && (self.notes_mode ^ shift);
                    self.place_digit(d, as_note, Some(ctx));
                }
            }
        }
    }

    fn render_menu_bar(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        classic_menu_bar(ui, |ui| {
            ui.menu_button("Game", |ui| {
                for &diff in &Difficulty::ALL {
                    if ui.button(format!("New {} Game", diff.label())).clicked() {
                        self.start_standard_game(diff, None);
                        self.save_prefs(ctx);
                        ui.close_menu();
                    }
                }
                ui.separator();
                if ui.button("Daily Puzzle").clicked() {
                    self.start_daily_game();
                    ui.close_menu();
                }
                if ui.button("Custom Puzzle...").clicked() {
                    self.enter_custom_mode();
                    ui.close_menu();
                }
                if ui.button("Restart Puzzle").clicked() {
                    self.restart_current_puzzle();
                    ui.close_menu();
                }
                ui.separator();
                let pause_label = if self.paused { "Resume\tP" } else { "Pause\tP" };
                if ui.button(pause_label).clicked() {
                    self.toggle_pause();
                    ui.close_menu();
                }
                if ui.button("Statistics...").clicked() {
                    self.show_stats = true;
                    self.confirm_reset_stats = false;
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Copy Puzzle String").clicked() {
                    let compact = format_puzzle_compact(&self.board);
                    match ctx.clipboard_set_text(&compact) {
                        Ok(()) => {
                            self.status_message =
                                "Copied 81-char puzzle string to clipboard.".to_string();
                        }
                        Err(err) => ctx.notify_warn(err),
                    }
                    ui.close_menu();
                }
            });

            ui.menu_button("Edit", |ui| {
                if ui
                    .add_enabled(!self.undo_stack.is_empty(), egui::Button::new("Undo\tCtrl+Z"))
                    .clicked()
                {
                    self.undo();
                    ui.close_menu();
                }
                if ui
                    .add_enabled(!self.redo_stack.is_empty(), egui::Button::new("Redo\tCtrl+Y"))
                    .clicked()
                {
                    self.redo();
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Smart Hint\tH").clicked() {
                    self.trigger_hint(ctx);
                    ui.close_menu();
                }
                if ui.button("Auto-Fill Notes").clicked() {
                    self.auto_fill_notes();
                    ui.close_menu();
                }
                if ui.button("Clear All Notes").clicked() {
                    self.clear_all_notes();
                    ui.close_menu();
                }
                if ui.button("Erase Cell\tDel").clicked() {
                    self.erase_selected();
                    ui.close_menu();
                }
            });

            ui.menu_button("Options", |ui| {
                let mut changed = false;
                changed |= ui
                    .checkbox(&mut self.prefs.auto_prune_notes, "Auto-Prune Pencil Notes")
                    .changed();
                changed |= ui
                    .checkbox(&mut self.prefs.highlight_peers, "Highlight Row / Col / Box")
                    .changed();
                changed |= ui
                    .checkbox(&mut self.prefs.highlight_same_digit, "Highlight Same Digits")
                    .changed();
                changed |= ui
                    .checkbox(&mut self.prefs.highlight_conflicts, "Highlight Duplicate Conflicts")
                    .changed();
                changed |= ui
                    .checkbox(
                        &mut self.prefs.highlight_mistakes_vs_solution,
                        "Highlight Mistakes vs Solution",
                    )
                    .changed();
                if changed {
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

    fn render_toolbar(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        let palette = active_palette(ui.ctx());
        let colors = BoardThemeColors::from_palette(&palette);

        classic_toolbar_strip(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if classic_button(ui, "New (F2)").clicked() {
                let diff = self.mode.difficulty_opt().unwrap_or(self.prefs.last_difficulty);
                self.start_standard_game(diff, None);
                self.save_prefs(ctx);
            }
            if classic_button(ui, "Daily").clicked() {
                self.start_daily_game();
            }
            if classic_button(ui, "Custom").clicked() {
                self.enter_custom_mode();
            }
            classic_vertical_separator(ui);
            let pause_label = if self.paused { "Resume" } else { "Pause" };
            if classic_toggle_button(ui, pause_label, self.paused).clicked() {
                self.toggle_pause();
            }
            if classic_button(ui, "Stats").clicked() {
                self.show_stats = true;
                self.confirm_reset_stats = false;
            }

            if let GameMode::Daily { date, difficulty } = self.mode {
                if !self.custom_editing {
                    classic_vertical_separator(ui);
                    let solved_today = self.prefs.last_daily_solved.as_deref()
                        == Some(date.format("%Y-%m-%d").to_string().as_str());
                    let badge = if solved_today {
                        format!(
                            "DAILY {} ({}) [SOLVED]",
                            date.format("%Y-%m-%d"),
                            difficulty.label()
                        )
                    } else {
                        format!("DAILY {} ({})", date.format("%Y-%m-%d"), difficulty.label())
                    };
                    egui::Frame::new()
                        .fill(colors.daily_badge_bg)
                        .inner_margin(egui::Margin::symmetric(6, 2))
                        .corner_radius(CornerRadius::ZERO)
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(badge)
                                    .color(colors.daily_badge_text)
                                    .strong()
                                    .size(11.0),
                            );
                        });
                }
            }
        });
    }

    fn render_custom_bar(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        if !self.custom_editing {
            return;
        }
        let palette = active_palette(ui.ctx());
        egui::Frame::new()
            .fill(palette.panel_bg_alt)
            .inner_margin(egui::Margin::symmetric(6, 4))
            .corner_radius(CornerRadius::ZERO)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("Custom Entry:")
                            .strong()
                            .color(palette.text_primary),
                    );
                    if classic_button(ui, "Paste...").clicked() {
                        self.paste_buffer = ctx.clipboard_get_text().unwrap_or_default();
                        self.paste_error = None;
                        self.show_paste_modal = true;
                    }
                    if classic_button(ui, "Clear").clicked() {
                        self.board = [0; CELL_COUNT];
                        self.notes = [0; CELL_COUNT];
                        self.status_message = "Cleared custom grid.".to_string();
                    }
                    if classic_button(ui, "Validate & Play").clicked() {
                        self.validate_and_play_custom();
                    }
                    if classic_button(ui, "Cancel").clicked() {
                        let diff = self.prefs.last_difficulty;
                        self.start_standard_game(diff, None);
                    }
                });
            });
    }

    fn render_board(&mut self, ui: &mut egui::Ui, board_side: f32) {
        let palette = active_palette(ui.ctx());
        let colors = BoardThemeColors::from_palette(&palette);
        let conflicts = compute_conflicts(&self.board);

        let selected_digit = self.selected.and_then(|(sr, sc)| {
            let v = self.board[idx(sr, sc)];
            if v != 0 {
                Some(v)
            } else {
                None
            }
        });

        let hint_cell = self.active_hint.as_ref().map(|h| (h.row, h.col));

        ui.vertical_centered(|ui| {
            bevel_frame_sunken(ui, |ui| {
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::splat(board_side), Sense::click());
                let painter = ui.painter_at(rect);
                let cell = board_side / GRID_SIZE as f32;

                if self.paused {
                    painter.rect_filled(rect, CornerRadius::ZERO, colors.pause_curtain_bg);
                    // Draw subtle classic grid lines behind the curtain.
                    for k in 0..=GRID_SIZE {
                        let offset = k as f32 * cell;
                        let is_thick = k % 3 == 0;
                        let stroke = Stroke::new(
                            if is_thick { 2.0_f32 } else { 1.0_f32 },
                            palette.bevel_shadow.gamma_multiply(0.45),
                        );
                        painter.line_segment(
                            [
                                egui::pos2(rect.left() + offset, rect.top()),
                                egui::pos2(rect.left() + offset, rect.bottom()),
                            ],
                            stroke,
                        );
                        painter.line_segment(
                            [
                                egui::pos2(rect.left(), rect.top() + offset),
                                egui::pos2(rect.right(), rect.top() + offset),
                            ],
                            stroke,
                        );
                    }
                    // Centered retro plaque
                    let plaque = egui::Rect::from_center_size(rect.center(), Vec2::new(220.0, 74.0));
                    painter.rect_filled(plaque, CornerRadius::ZERO, palette.panel_bg);
                    draw_bevel_rect(&painter, plaque, true, &palette);
                    painter.text(
                        plaque.center() - Vec2::new(0.0, 10.0),
                        Align2::CENTER_CENTER,
                        "PAUSED",
                        FontId::new(24.0, FontFamily::Proportional),
                        colors.pause_curtain_text,
                    );
                    painter.text(
                        plaque.center() + Vec2::new(0.0, 16.0),
                        Align2::CENTER_CENTER,
                        "Click board or press P to resume",
                        FontId::new(11.5, FontFamily::Proportional),
                        palette.text_muted,
                    );
                    if response.clicked() {
                        self.toggle_pause();
                    }
                    return;
                }

                // Handle cell click
                if response.clicked() {
                    if let Some(pos) = response.interact_pointer_pos() {
                        let col = (((pos.x - rect.left()) / cell).floor() as isize)
                            .clamp(0, (GRID_SIZE - 1) as isize)
                            as usize;
                        let row = (((pos.y - rect.top()) / cell).floor() as isize)
                            .clamp(0, (GRID_SIZE - 1) as isize)
                            as usize;
                        self.selected = Some((row, col));
                    }
                }

                let digit_font = FontId::new((cell * 0.60).clamp(12.0, 34.0), FontFamily::Proportional);
                let note_font = FontId::new((cell * 0.24).clamp(7.0, 12.0), FontFamily::Monospace);

                // Cell backgrounds and digits / notes
                for r in 0..GRID_SIZE {
                    for c in 0..GRID_SIZE {
                        let i = idx(r, c);
                        let cell_rect = egui::Rect::from_min_size(
                            egui::pos2(rect.left() + c as f32 * cell, rect.top() + r as f32 * cell),
                            Vec2::splat(cell),
                        );

                        let is_selected = self.selected == Some((r, c));
                        let is_peer = self.prefs.highlight_peers
                            && self.selected.is_some_and(|(sr, sc)| {
                                sr == r || sc == c || box_of(sr, sc) == box_of(r, c)
                            });
                        let is_same_digit = self.prefs.highlight_same_digit
                            && selected_digit.is_some_and(|sd| self.board[i] == sd);
                        let is_hint = hint_cell == Some((r, c));
                        let has_dup_conflict = self.prefs.highlight_conflicts && conflicts[i];
                        let wrong_vs_sol = self.prefs.highlight_mistakes_vs_solution
                            && !self.custom_editing
                            && !self.givens[i]
                            && self.board[i] != 0
                            && self.solution.is_some_and(|sol| sol[i] != self.board[i]);
                        let is_bad = has_dup_conflict || wrong_vs_sol;

                        let bg = if is_bad {
                            colors.cell_conflict_bg
                        } else if is_selected {
                            colors.cell_selected_bg
                        } else if is_hint {
                            colors.cell_hint_bg
                        } else if is_same_digit {
                            colors.cell_same_digit_bg
                        } else if is_peer {
                            colors.cell_peer_bg
                        } else {
                            colors.cell_bg
                        };

                        painter.rect_filled(cell_rect, CornerRadius::ZERO, bg);

                        let val = self.board[i];
                        if val != 0 {
                            let is_given = self.givens[i] || self.custom_editing;
                            let fg = if is_bad {
                                colors.conflict_text
                            } else if is_given {
                                colors.given_text
                            } else {
                                colors.player_text
                            };
                            let text = val.to_string();
                            let center = cell_rect.center() + Vec2::new(0.0, 0.5);
                            painter.text(center, Align2::CENTER_CENTER, &text, digit_font.clone(), fg);
                            // Crisp faux-bold stroke for given clues so they pop unmistakably.
                            if is_given {
                                painter.text(
                                    center + Vec2::new(0.65, 0.0),
                                    Align2::CENTER_CENTER,
                                    &text,
                                    digit_font.clone(),
                                    fg,
                                );
                            }
                        } else if self.notes[i] != 0 {
                            let sub = cell / 3.0;
                            for d in 1u8..=9 {
                                if (self.notes[i] & digit_bit(d)) != 0 {
                                    let nr = ((d - 1) / 3) as f32;
                                    let nc = ((d - 1) % 3) as f32;
                                    let pos = egui::pos2(
                                        cell_rect.left() + (nc + 0.5) * sub,
                                        cell_rect.top() + (nr + 0.5) * sub,
                                    );
                                    let nfg = if self.prefs.highlight_same_digit
                                        && selected_digit == Some(d)
                                    {
                                        colors.note_match_text
                                    } else {
                                        colors.note_text
                                    };
                                    painter.text(
                                        pos,
                                        Align2::CENTER_CENTER,
                                        d.to_string(),
                                        note_font.clone(),
                                        nfg,
                                    );
                                }
                            }
                        }
                    }
                }

                // Thin 1px cell lines
                let thin = Stroke::new(1.0_f32, colors.grid_thin);
                for k in 1..GRID_SIZE {
                    if k % 3 == 0 {
                        continue;
                    }
                    let offset = k as f32 * cell;
                    painter.line_segment(
                        [
                            egui::pos2(rect.left() + offset, rect.top()),
                            egui::pos2(rect.left() + offset, rect.bottom()),
                        ],
                        thin,
                    );
                    painter.line_segment(
                        [
                            egui::pos2(rect.left(), rect.top() + offset),
                            egui::pos2(rect.right(), rect.top() + offset),
                        ],
                        thin,
                    );
                }

                // Bold 2.5px 3x3 box dividers
                let thick = Stroke::new(2.5_f32, colors.grid_thick);
                for k in (3..GRID_SIZE).step_by(3) {
                    let offset = k as f32 * cell;
                    painter.line_segment(
                        [
                            egui::pos2(rect.left() + offset, rect.top()),
                            egui::pos2(rect.left() + offset, rect.bottom()),
                        ],
                        thick,
                    );
                    painter.line_segment(
                        [
                            egui::pos2(rect.left(), rect.top() + offset),
                            egui::pos2(rect.right(), rect.top() + offset),
                        ],
                        thick,
                    );
                }
                painter.rect_stroke(rect, CornerRadius::ZERO, thick, StrokeKind::Inside);

                // Crisp focus outline on the selected cell
                if let Some((sr, sc)) = self.selected {
                    let sel_rect = egui::Rect::from_min_size(
                        egui::pos2(rect.left() + sc as f32 * cell, rect.top() + sr as f32 * cell),
                        Vec2::splat(cell),
                    )
                    .shrink(1.0);
                    painter.rect_stroke(
                        sel_rect,
                        CornerRadius::ZERO,
                        Stroke::new(2.0_f32, palette.selection_bg),
                        StrokeKind::Inside,
                    );
                }

                // Crisp hint target outline
                if let Some((hr, hc)) = hint_cell {
                    let hint_rect = egui::Rect::from_min_size(
                        egui::pos2(rect.left() + hc as f32 * cell, rect.top() + hr as f32 * cell),
                        Vec2::splat(cell),
                    )
                    .shrink(2.5);
                    painter.rect_stroke(
                        hint_rect,
                        CornerRadius::ZERO,
                        Stroke::new(2.0_f32, Color32::from_rgb(0x18, 0x80, 0x38)),
                        StrokeKind::Inside,
                    );
                }
            });
        });
    }

    fn render_controls(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext, board_side: f32) {
        let palette = active_palette(ui.ctx());
        let counts = count_digits(&self.board);

        ui.vertical_centered(|ui| {
            // Row 1: Action buttons (Erase, Notes, Undo, Redo, Hint, Auto Notes)
            ui.allocate_ui(Vec2::new(board_side, 28.0), |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if classic_button(ui, "Erase").clicked() {
                        self.erase_selected();
                    }
                    if classic_toggle_button(ui, "Notes (N)", self.notes_mode).clicked()
                        && !self.custom_editing
                    {
                        self.notes_mode = !self.notes_mode;
                        self.status_message = if self.notes_mode {
                            "Notes mode ON.".to_string()
                        } else {
                            "Notes mode OFF.".to_string()
                        };
                    }
                    let undo_btn = ui
                        .add_enabled_ui(!self.undo_stack.is_empty(), |ui| {
                            classic_button(ui, "Undo")
                        })
                        .inner;
                    if undo_btn.clicked() {
                        self.undo();
                    }
                    let redo_btn = ui
                        .add_enabled_ui(!self.redo_stack.is_empty(), |ui| {
                            classic_button(ui, "Redo")
                        })
                        .inner;
                    if redo_btn.clicked() {
                        self.redo();
                    }
                    if classic_button(ui, "Hint (H)").clicked() {
                        self.trigger_hint(ctx);
                    }
                    if classic_button(ui, "Auto Notes").clicked() {
                        self.auto_fill_notes();
                    }
                });
            });

            ui.add_space(4.0);

            // Row 2: Clickable 1-9 Number Pad showing remaining counts (dims completed 9/9)
            let gap = 4.0;
            let btn_w = ((board_side - gap * 8.0) / 9.0).max(26.0);
            let btn_h = 42.0;

            ui.allocate_ui(Vec2::new(board_side, btn_h), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for d in 1u8..=9 {
                        let placed = counts[d as usize];
                        let remaining = 9usize.saturating_sub(placed);
                        let completed = remaining == 0 && !self.custom_editing;

                        let (rect, resp) = ui.allocate_exact_size(
                            Vec2::new(btn_w, btn_h),
                            if completed {
                                Sense::hover()
                            } else {
                                Sense::click()
                            },
                        );

                        if ui.is_rect_visible(rect) {
                            let pressed = !completed && resp.is_pointer_button_down_on();
                            let bg = if completed {
                                palette.panel_bg
                            } else if resp.hovered() && !pressed {
                                palette.panel_bg_alt
                            } else {
                                palette.panel_bg
                            };
                            ui.painter().rect_filled(rect, CornerRadius::ZERO, bg);
                            draw_bevel_rect(ui.painter(), rect, !pressed, &palette);

                            let offset = if pressed {
                                Vec2::new(1.0, 1.0)
                            } else {
                                Vec2::ZERO
                            };
                            let digit_color = if completed {
                                palette.text_muted.gamma_multiply(0.55)
                            } else {
                                palette.text_primary
                            };
                            let sub_color = if completed {
                                palette.text_muted.gamma_multiply(0.45)
                            } else {
                                palette.text_muted
                            };

                            ui.painter().text(
                                rect.center() - Vec2::new(0.0, 6.0) + offset,
                                Align2::CENTER_CENTER,
                                d.to_string(),
                                FontId::new(18.0, FontFamily::Proportional),
                                digit_color,
                            );
                            let sub_label = if completed {
                                "9/9".to_string()
                            } else {
                                format!("{} left", remaining)
                            };
                            ui.painter().text(
                                rect.center() + Vec2::new(0.0, 12.0) + offset,
                                Align2::CENTER_CENTER,
                                sub_label,
                                FontId::new(9.5, FontFamily::Proportional),
                                sub_color,
                            );
                        }

                        if !completed && resp.clicked() {
                            self.place_digit(d, !self.custom_editing && self.notes_mode, Some(ctx));
                        }
                    }
                });
            });
        });
    }

    fn render_status_bar(&self, ui: &mut egui::Ui) {
        let elapsed = self.current_elapsed().as_secs() as u32;
        let left = self.board.iter().filter(|&&v| v == 0).count();
        let mode_text = if self.custom_editing {
            "Custom Entry".to_string()
        } else {
            self.mode.status_label()
        };

        classic_status_bar(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            classic_status_pane(ui, &mode_text, 78.0);
            classic_status_pane(ui, &format!("Time: {}", format_duration(elapsed)), 76.0);
            classic_status_pane(ui, &format!("Mistakes: {}", self.mistakes), 74.0);
            classic_status_pane(ui, &format!("Left: {}", left), 54.0);
            let avail = ui.available_width().max(80.0);
            classic_status_pane(ui, &self.status_message, avail);
        });
    }

    fn render_modals(&mut self, egui_ctx: &egui::Context, ctx: &mut ServiceContext) {
        if self.show_victory {
            if let Some(summary) = self.victory_summary.clone() {
                let mut open = self.show_victory;
                let mut action_new = false;
                let mut action_daily = false;
                let mut action_stats = false;

                egui::Window::new("OctoKing Sudoku - Victory!")
                    .open(&mut open)
                    .order(Order::Foreground)
                    .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                    .collapsible(false)
                    .resizable(false)
                    .fixed_size(Vec2::new(320.0, 210.0))
                    .show(egui_ctx, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(4.0);
                            ui.heading("Congratulations!");
                            if summary.new_best {
                                ui.label(
                                    RichText::new("NEW BEST TIME!")
                                        .strong()
                                        .color(Color32::from_rgb(0x18, 0x80, 0x38)),
                                );
                            }
                            ui.add_space(8.0);
                            egui::Grid::new("sudoku_victory_grid")
                                .num_columns(2)
                                .spacing([18.0, 4.0])
                                .show(ui, |ui| {
                                    ui.label("Puzzle:");
                                    ui.strong(&summary.mode_label);
                                    ui.end_row();
                                    ui.label("Time:");
                                    ui.strong(format_duration(summary.elapsed_secs));
                                    ui.end_row();
                                    ui.label("Mistakes:");
                                    ui.strong(summary.mistakes.to_string());
                                    ui.end_row();
                                    ui.label("Hints Used:");
                                    ui.strong(summary.hints_used.to_string());
                                    ui.end_row();
                                    ui.label("Current Streak:");
                                    ui.strong(summary.streak.to_string());
                                    ui.end_row();
                                });
                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                if classic_button_sized(ui, "New Game", Vec2::new(82.0, 24.0))
                                    .clicked()
                                {
                                    action_new = true;
                                }
                                if classic_button_sized(ui, "Daily", Vec2::new(66.0, 24.0)).clicked()
                                {
                                    action_daily = true;
                                }
                                if classic_button_sized(ui, "Stats", Vec2::new(62.0, 24.0)).clicked()
                                {
                                    action_stats = true;
                                }
                            });
                        });
                    });

                self.show_victory = open;
                if action_new {
                    let diff = self.mode.difficulty_opt().unwrap_or(self.prefs.last_difficulty);
                    self.start_standard_game(diff, None);
                    self.save_prefs(ctx);
                } else if action_daily {
                    self.start_daily_game();
                } else if action_stats {
                    self.show_victory = false;
                    self.show_stats = true;
                    self.confirm_reset_stats = false;
                }
            }
        }

        if self.show_stats {
            let mut open = self.show_stats;
            let mut close_clicked = false;
            egui::Window::new("OctoKing Sudoku - Statistics")
                .open(&mut open)
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .fixed_size(Vec2::new(340.0, 250.0))
                .show(egui_ctx, |ui| {
                    egui::Grid::new("sudoku_stats_grid")
                        .num_columns(3)
                        .spacing([20.0, 5.0])
                        .striped(true)
                        .show(ui, |ui| {
                            ui.strong("Difficulty");
                            ui.strong("Best Time");
                            ui.strong("Solved");
                            ui.end_row();
                            for &diff in &Difficulty::ALL {
                                let i = diff.index();
                                ui.label(diff.label());
                                let best = self.prefs.best_times[i]
                                    .map(format_duration)
                                    .unwrap_or_else(|| "--:--".to_string());
                                ui.label(best);
                                ui.label(self.prefs.solved_count[i].to_string());
                                ui.end_row();
                            }
                        });
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(format!("Current Streak: {}", self.prefs.current_streak));
                        ui.separator();
                        ui.label(format!("Best Streak: {}", self.prefs.best_streak));
                    });
                    ui.label(format!(
                        "Daily Puzzles Solved: {} {}",
                        self.prefs.daily_solved_count,
                        self.prefs
                            .last_daily_solved
                            .as_deref()
                            .map(|d| format!("(last: {})", d))
                            .unwrap_or_default()
                    ));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if self.confirm_reset_stats {
                            if classic_button(ui, "Confirm Reset").clicked() {
                                self.prefs.reset_stats();
                                self.save_prefs(ctx);
                                self.confirm_reset_stats = false;
                            }
                            if classic_button(ui, "Cancel").clicked() {
                                self.confirm_reset_stats = false;
                            }
                        } else if classic_button(ui, "Reset Statistics").clicked() {
                            self.confirm_reset_stats = true;
                        }
                        if classic_button(ui, "Close").clicked() {
                            close_clicked = true;
                        }
                    });
                });
            if close_clicked {
                open = false;
            }
            self.show_stats = open;
        }

        if self.show_paste_modal {
            let mut open = self.show_paste_modal;
            let mut apply = false;
            let mut cancel = false;
            egui::Window::new("Paste Custom Puzzle")
                .open(&mut open)
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .fixed_size(Vec2::new(360.0, 210.0))
                .show(egui_ctx, |ui| {
                    ui.label("Paste 81 digits (1-9 for clues; 0, ., or _ for blanks):");
                    ui.add(
                        TextEdit::multiline(&mut self.paste_buffer)
                            .id(Id::new("sudoku_paste_input"))
                            .desired_rows(5)
                            .desired_width(f32::INFINITY)
                            .font(FontId::monospace(12.0)),
                    );
                    if let Some(err) = &self.paste_error {
                        ui.colored_label(Color32::from_rgb(0xC8, 0x00, 0x00), err);
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if classic_button(ui, "Load & Validate").clicked() {
                            apply = true;
                        }
                        if classic_button(ui, "Cancel").clicked() {
                            cancel = true;
                        }
                    });
                });
            if apply {
                match parse_puzzle_text(&self.paste_buffer) {
                    Ok(grid) => {
                        self.board = grid;
                        self.notes = [0; CELL_COUNT];
                        self.paste_error = None;
                        open = false;
                        self.validate_and_play_custom();
                    }
                    Err(err) => {
                        self.paste_error = Some(err);
                    }
                }
            }
            if cancel {
                open = false;
            }
            self.show_paste_modal = open;
        }

        if let Some(CustomWarning::MultipleSolutions(sol)) = self.custom_warning.clone() {
            let mut play_anyway = false;
            let mut keep_editing = false;
            egui::Window::new("Multiple Solutions Detected")
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .fixed_size(Vec2::new(330.0, 130.0))
                .show(egui_ctx, |ui| {
                    ui.label(
                        "This custom puzzle is solvable, but it has more than one valid solution.",
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if classic_button(ui, "Play Anyway").clicked() {
                            play_anyway = true;
                        }
                        if classic_button(ui, "Keep Editing").clicked() {
                            keep_editing = true;
                        }
                    });
                });
            if play_anyway {
                if let Some(grid) = self.custom_pending_grid.take() {
                    let clues = grid.iter().filter(|&&v| v != 0).count();
                    self.load_puzzle(
                        GameMode::Custom,
                        grid,
                        Some(sol),
                        format!("Custom puzzle ({} clues, multiple solutions).", clues),
                    );
                }
                self.custom_warning = None;
            } else if keep_editing {
                self.custom_warning = None;
                self.custom_pending_grid = None;
            }
        }
    }
}

enum KeyAction {
    NewGame,
    Pause,
    ToggleNotes,
    Hint,
    Undo,
    Redo,
    Move(isize, isize),
    Erase,
    Digit(u8, bool),
}

impl OctoModule for SudokuModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "sudoku",
            name: "OctoKing Sudoku",
            description: "Classic 9x9 number puzzle with pencil marks, hints, and daily challenges.",
            category: ModuleCategory::Games,
            icon: IconId::Sudoku,
            default_size: [620.0, 680.0],
            supported_extensions: &[],
        }
    }

    fn on_init(&mut self, ctx: &mut ServiceContext) {
        self.ensure_initialized(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        self.ensure_initialized(ctx);
        self.handle_keyboard(ui, ctx);

        // Request periodic repaints while the game timer is actively ticking.
        if !self.paused && !self.won && !self.custom_editing {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }

        let palette = active_palette(ui.ctx());
        let egui_ctx = ui.ctx().clone();

        egui::TopBottomPanel::top("sudoku_top_chrome")
            .frame(egui::Frame::new().fill(palette.panel_bg))
            .show_inside(ui, |ui| {
                self.render_menu_bar(ui, ctx);
                self.render_toolbar(ui, ctx);
                self.render_custom_bar(ui, ctx);
            });

        egui::TopBottomPanel::bottom("sudoku_status_chrome")
            .frame(egui::Frame::new().fill(palette.panel_bg))
            .show_inside(ui, |ui| {
                self.render_status_bar(ui);
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(palette.panel_bg)
                    .inner_margin(egui::Margin::symmetric(8, 6)),
            )
            .show_inside(ui, |ui| {
                let controls_height = 84.0;
                let avail_w = (ui.available_width() - 12.0).max(216.0);
                let avail_h = (ui.available_height() - controls_height - 12.0).max(216.0);
                let board_side = avail_w.min(avail_h).clamp(216.0, 560.0);

                self.render_board(ui, board_side);
                ui.add_space(6.0);
                self.render_controls(ui, ctx, board_side);
            });

        self.render_modals(&egui_ctx, ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_restores_board_and_notes() {
        let mut module = SudokuModule::new();
        module.initialized = true;
        module.load_puzzle(
            GameMode::Standard(Difficulty::Easy),
            [0; CELL_COUNT],
            None,
            "test".to_string(),
        );
        module.selected = Some((0, 0));

        module.place_digit(4, true, None);
        assert_eq!(module.notes[idx(0, 0)], digit_bit(4));

        module.place_digit(7, false, None);
        assert_eq!(module.board[idx(0, 0)], 7);
        assert_eq!(module.notes[idx(0, 0)], 0);

        assert!(module.undo());
        assert_eq!(module.board[idx(0, 0)], 0);
        assert_eq!(module.notes[idx(0, 0)], digit_bit(4));

        assert!(module.undo());
        assert_eq!(module.board[idx(0, 0)], 0);
        assert_eq!(module.notes[idx(0, 0)], 0);
        assert!(!module.undo());

        assert!(module.redo());
        assert_eq!(module.notes[idx(0, 0)], digit_bit(4));

        assert!(module.redo());
        assert_eq!(module.board[idx(0, 0)], 7);
        assert_eq!(module.notes[idx(0, 0)], 0);
        assert!(!module.redo());
    }

    #[test]
    fn placing_digit_auto_prunes_peer_notes() {
        let mut module = SudokuModule::new();
        module.initialized = true;
        module.load_puzzle(
            GameMode::Standard(Difficulty::Easy),
            [0; CELL_COUNT],
            None,
            "test".to_string(),
        );
        module.prefs.auto_prune_notes = true;
        module.notes[idx(0, 5)] = digit_bit(6) | digit_bit(8);
        module.notes[idx(5, 0)] = digit_bit(6) | digit_bit(2);
        module.notes[idx(2, 2)] = digit_bit(6) | digit_bit(9);

        module.selected = Some((0, 0));
        module.place_digit(6, false, None);

        assert_eq!(module.notes[idx(0, 5)], digit_bit(8));
        assert_eq!(module.notes[idx(5, 0)], digit_bit(2));
        assert_eq!(module.notes[idx(2, 2)], digit_bit(9));
    }
}
