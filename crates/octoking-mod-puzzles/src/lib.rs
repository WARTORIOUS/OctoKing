mod codebreaker;
mod nonogram;
mod riddles;
mod rng;

use std::collections::BTreeSet;

use egui::{Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Vec2};
use octoking_core::{
    IconId, ModuleCategory, ModuleCommand, ModuleMeta, OctoModule, ServiceContext,
};
use octoking_ui::theme::{active_palette, ThemePreset};
use octoking_ui::widgets::{
    classic_button, classic_menu_bar, classic_status_bar, classic_status_pane,
    classic_toggle_button,
};
use serde::{Deserialize, Serialize};

use crate::codebreaker::{CodebreakerState, CodebreakerStats};
use crate::nonogram::{draw_star_icon, NonogramState, HANDCRAFTED_PUZZLES};
use crate::riddles::{RiddlesState, RIDDLES};

const PREFS_KEY: &str = "puzzles_prefs";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ActiveTab {
    #[default]
    Picross,
    Codebreaker,
    Riddles,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PuzzlesPrefs {
    #[serde(default)]
    pub active_tab: ActiveTab,
    #[serde(default)]
    pub picross_solved: BTreeSet<String>,
    #[serde(default)]
    pub codebreaker_stats: CodebreakerStats,
    #[serde(default = "default_num_pegs")]
    pub codebreaker_num_pegs: usize,
    #[serde(default = "default_allow_duplicates")]
    pub codebreaker_allow_duplicates: bool,
    #[serde(default)]
    pub riddles_solved: BTreeSet<usize>,
}

fn default_num_pegs() -> usize {
    4
}

fn default_allow_duplicates() -> bool {
    true
}

impl Default for PuzzlesPrefs {
    fn default() -> Self {
        Self {
            active_tab: ActiveTab::Picross,
            picross_solved: BTreeSet::new(),
            codebreaker_stats: CodebreakerStats::default(),
            codebreaker_num_pegs: default_num_pegs(),
            codebreaker_allow_duplicates: default_allow_duplicates(),
            riddles_solved: BTreeSet::new(),
        }
    }
}

pub struct PuzzlesModule {
    prefs: PuzzlesPrefs,
    prefs_loaded: bool,
    nonogram: NonogramState,
    codebreaker: CodebreakerState,
    riddles: RiddlesState,
    show_help: bool,
    show_reset_confirm: bool,
}

impl Default for PuzzlesModule {
    fn default() -> Self {
        Self::new()
    }
}

impl PuzzlesModule {
    pub fn new() -> Self {
        Self {
            prefs: PuzzlesPrefs::default(),
            prefs_loaded: false,
            nonogram: NonogramState::new(),
            codebreaker: CodebreakerState::new(4, true),
            riddles: RiddlesState::new(),
            show_help: false,
            show_reset_confirm: false,
        }
    }

    fn ensure_loaded(&mut self, ctx: &ServiceContext) {
        if !self.prefs_loaded {
            self.prefs_loaded = true;
            if let Some(loaded) = ctx.settings.get_module_pref::<PuzzlesPrefs>(PREFS_KEY) {
                self.prefs = loaded;
                let pegs = if self.prefs.codebreaker_num_pegs >= 5 {
                    5
                } else {
                    4
                };
                self.codebreaker
                    .new_game(pegs, self.prefs.codebreaker_allow_duplicates);
            }
        }
    }

    fn save_prefs(&mut self, ctx: &mut ServiceContext) {
        self.prefs.codebreaker_num_pegs = self.codebreaker.num_pegs;
        self.prefs.codebreaker_allow_duplicates = self.codebreaker.allow_duplicates;
        let _ = ctx.settings.set_module_pref(PREFS_KEY, &self.prefs);
        let _ = ctx.settings.save();
    }

    fn new_game_action(&mut self) {
        match self.prefs.active_tab {
            ActiveTab::Picross => {
                let sz = self.nonogram.puzzle.size;
                self.nonogram.load_random(sz);
            }
            ActiveTab::Codebreaker => {
                self.codebreaker
                    .new_game(self.codebreaker.num_pegs, self.codebreaker.allow_duplicates);
            }
            ActiveTab::Riddles => {
                if !self.riddles.pick_unsolved(&self.prefs.riddles_solved) {
                    self.riddles.pick_random();
                }
            }
        }
    }

    fn paint_header_badge(&self, ui: &mut egui::Ui) {
        let palette = active_palette(ui.ctx());
        let is_dark = matches!(palette.preset, ThemePreset::RetroDark);
        let bg = if is_dark {
            Color32::from_rgb(0x28, 0x35, 0x4E)
        } else {
            Color32::from_rgb(0xFF, 0xF8, 0xE1)
        };
        let border = if is_dark {
            Color32::from_rgb(0x5B, 0x76, 0xA8)
        } else {
            Color32::from_rgb(0xC9, 0xA2, 0x27)
        };
        let text_col = if is_dark {
            Color32::from_rgb(0xF5, 0xE6, 0xB8)
        } else {
            Color32::from_rgb(0x4A, 0x35, 0x00)
        };

        egui::Frame::new()
            .fill(bg)
            .stroke(Stroke::new(1.0_f32, border))
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    paint_mini_puzzle_icon(ui, 18.0);
                    ui.label(
                        egui::RichText::new(
                            "Tim's Puzzle Box -- Classic Logic Puzzles & Riddles, specially crafted for Tim",
                        )
                        .strong()
                        .color(text_col),
                    );
                });
            });
    }
}

fn paint_mini_puzzle_icon(ui: &mut egui::Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let half = size * 0.5;
    let c1 = Color32::from_rgb(0x1D, 0x5E, 0xC4);
    let c2 = Color32::from_rgb(0xD6, 0x28, 0x28);
    let c3 = Color32::from_rgb(0x2A, 0x9D, 0x4E);
    let c4 = Color32::from_rgb(0xE5, 0xA9, 0x10);
    let tl = Rect::from_min_size(rect.min, Vec2::splat(half - 0.5));
    let tr = Rect::from_min_size(Pos2::new(rect.left() + half + 0.5, rect.top()), Vec2::splat(half - 0.5));
    let bl = Rect::from_min_size(Pos2::new(rect.left(), rect.top() + half + 0.5), Vec2::splat(half - 0.5));
    let br = Rect::from_min_size(Pos2::new(rect.left() + half + 0.5, rect.top() + half + 0.5), Vec2::splat(half - 0.5));
    ui.painter().rect_filled(tl, CornerRadius::ZERO, c1);
    ui.painter().rect_filled(tr, CornerRadius::ZERO, c2);
    ui.painter().rect_filled(bl, CornerRadius::ZERO, c3);
    ui.painter().rect_filled(br, CornerRadius::ZERO, c4);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(1.0_f32, Color32::from_rgb(0x20, 0x20, 0x20)),
        egui::StrokeKind::Inside,
    );
}

impl OctoModule for PuzzlesModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "puzzles",
            name: "Tim's Puzzle Box",
            description: "Collection of classic brainteasers, riddles, nonograms, and code puzzles.",
            category: ModuleCategory::Games,
            icon: IconId::Puzzles,
            default_size: [780.0, 640.0],
            supported_extensions: &[],
        }
    }

    fn on_init(&mut self, ctx: &mut ServiceContext) {
        self.ensure_loaded(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ServiceContext) {
        self.ensure_loaded(ctx);
        let mut dirty = false;

        // Global F2 shortcut for New Game / Random Puzzle
        if ui.input(|i| i.key_pressed(egui::Key::F2)) {
            self.new_game_action();
        }

        let palette = active_palette(ui.ctx());

        // Top Menu Bar anchored to module top
        egui::TopBottomPanel::top("puzzles_top_chrome")
            .frame(egui::Frame::new().fill(palette.panel_bg))
            .show_inside(ui, |ui| {
                classic_menu_bar(ui, |ui| {
                    ui.menu_button("Game", |ui| {
                        if ui.button("New Game / Random (F2)").clicked() {
                            self.new_game_action();
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Picross / Nonograms").clicked() {
                            self.prefs.active_tab = ActiveTab::Picross;
                            dirty = true;
                            ui.close_menu();
                        }
                        if ui.button("Codebreaker").clicked() {
                            self.prefs.active_tab = ActiveTab::Codebreaker;
                            dirty = true;
                            ui.close_menu();
                        }
                        if ui.button("Tim's Riddle Vault").clicked() {
                            self.prefs.active_tab = ActiveTab::Riddles;
                            dirty = true;
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Reset All Progress...").clicked() {
                            self.show_reset_confirm = true;
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("Help", |ui| {
                        if ui.button("How to Play").clicked() {
                            self.show_help = true;
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Credits & About OctoKing").clicked() {
                            ctx.push_command(ModuleCommand::ShowCredits);
                            ui.close_menu();
                        }
                    });
                });
            });

        // Dedicated Bottom Status Bar anchored flush to bottom of module
        egui::TopBottomPanel::bottom("puzzles_status_chrome")
            .frame(egui::Frame::new().fill(palette.panel_bg))
            .show_inside(ui, |ui| {
                classic_status_bar(ui, |ui| {
                    let active_msg = match self.prefs.active_tab {
                        ActiveTab::Picross => self.nonogram.status_message.as_str(),
                        ActiveTab::Codebreaker => self.codebreaker.status_message.as_str(),
                        ActiveTab::Riddles => {
                            let r = self.riddles.current_riddle();
                            if self.prefs.riddles_solved.contains(&r.id) {
                                "Riddle solved! Try Next or Pick Unsolved."
                            } else {
                                "Type your answer and press Enter, or use Hint 1 / Hint 2."
                            }
                        }
                    };
                    let main_w = (ui.available_width() - 282.0).max(160.0);
                    classic_status_pane(ui, active_msg, main_w);
                    classic_status_pane(
                        ui,
                        &format!(
                            "Picross: {}/{}",
                            self.prefs.picross_solved.len(),
                            HANDCRAFTED_PUZZLES.len()
                        ),
                        90.0,
                    );
                    classic_status_pane(
                        ui,
                        &format!(
                            "Riddles: {}/{}",
                            self.prefs.riddles_solved.len(),
                            RIDDLES.len()
                        ),
                        90.0,
                    );
                    classic_status_pane(
                        ui,
                        &format!(
                            "Streak: {}",
                            self.prefs.codebreaker_stats.current_streak
                        ),
                        74.0,
                    );
                });
            });

        // Central content area fills exact remaining height between menu & status bar
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(palette.panel_bg)
                    .inner_margin(egui::Margin::symmetric(8, 6)),
            )
            .show_inside(ui, |ui| {
                // Warm classic header badge
                self.paint_header_badge(ui);
                ui.add_space(5.0);

                // 3 Crisp Retro Tab Buttons
                ui.horizontal(|ui| {
                    let picross_label = format!(
                        "Picross / Nonograms ({}/{})",
                        self.prefs.picross_solved.len(),
                        HANDCRAFTED_PUZZLES.len()
                    );
                    let cb_label = format!(
                        "Codebreaker ({}W)",
                        self.prefs.codebreaker_stats.wins
                    );
                    let riddles_label = format!(
                        "Tim's Riddle Vault ({}/{})",
                        self.prefs.riddles_solved.len(),
                        RIDDLES.len()
                    );

                    if classic_toggle_button(
                        ui,
                        &picross_label,
                        self.prefs.active_tab == ActiveTab::Picross,
                    )
                    .clicked()
                        && self.prefs.active_tab != ActiveTab::Picross
                    {
                        self.prefs.active_tab = ActiveTab::Picross;
                        dirty = true;
                    }
                    if classic_toggle_button(
                        ui,
                        &cb_label,
                        self.prefs.active_tab == ActiveTab::Codebreaker,
                    )
                    .clicked()
                        && self.prefs.active_tab != ActiveTab::Codebreaker
                    {
                        self.prefs.active_tab = ActiveTab::Codebreaker;
                        dirty = true;
                    }
                    if classic_toggle_button(
                        ui,
                        &riddles_label,
                        self.prefs.active_tab == ActiveTab::Riddles,
                    )
                    .clicked()
                        && self.prefs.active_tab != ActiveTab::Riddles
                    {
                        self.prefs.active_tab = ActiveTab::Riddles;
                        dirty = true;
                    }
                });

                octoking_ui::widgets::classic_separator(ui);
                ui.add_space(2.0);

                // Active Tab Content
                match self.prefs.active_tab {
                    ActiveTab::Picross => {
                        if self.nonogram.ui(ui, &mut self.prefs.picross_solved) {
                            dirty = true;
                        }
                    }
                    ActiveTab::Codebreaker => {
                        if self.codebreaker.ui(ui, &mut self.prefs.codebreaker_stats) {
                            dirty = true;
                        }
                    }
                    ActiveTab::Riddles => {
                        if self.riddles.ui(ui, &mut self.prefs.riddles_solved) {
                            dirty = true;
                        }
                    }
                }
            });

        // Help Modal (Order::Foreground + centered!)
        if self.show_help {
            let mut open = self.show_help;
            let mut close_clicked = false;
            egui::Window::new("How to Play -- Tim's Puzzle Box")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .default_width(440.0)
                .show(ui.ctx(), |ui| {
                    ui.horizontal(|ui| {
                        draw_star_icon(ui, 16.0, Color32::from_rgb(0xE5, 0xA9, 0x10));
                        ui.label(egui::RichText::new("Welcome to Tim's Puzzle Box!").strong());
                    });
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Picross / Nonograms").strong());
                    ui.label("Each row and column lists the lengths of filled block runs in order. Left-click and drag to fill dark blocks; right-click and drag to place X marks. Satisfied clue lines turn green! Use Undo (Ctrl+Z) or Hint anytime.");
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Codebreaker").strong());
                    ui.label("Crack the hidden 4-peg or 5-peg color code in 10 guesses using keys 1-6 (or R/G/B/Y/P/O) and Enter. Black pegs mean right color & right slot; white pegs mean right color in the wrong slot.");
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Tim's Riddle Vault").strong());
                    ui.label("Solve 25 classic Logic, Wordplay, Lateral Thinking, and Math riddles. Answers ignore case, punctuation, and leading 'a'/'an'/'the'. Use Hint 1 and Hint 2 whenever you want a nudge!");
                    ui.add_space(8.0);
                    if classic_button(ui, "OK").clicked() {
                        close_clicked = true;
                    }
                });
            if close_clicked {
                open = false;
            }
            self.show_help = open;
        }

        // Reset Confirmation Modal (Order::Foreground + centered!)
        if self.show_reset_confirm {
            let mut open = self.show_reset_confirm;
            let mut close_clicked = false;
            let mut confirmed = false;
            egui::Window::new("Reset All Progress")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .default_width(360.0)
                .show(ui.ctx(), |ui| {
                    ui.label("Clear all saved Picross completions, Codebreaker stats, and solved Riddles?");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if classic_button(ui, "Yes, Reset All").clicked() {
                            confirmed = true;
                            close_clicked = true;
                        }
                        if classic_button(ui, "Cancel").clicked() {
                            close_clicked = true;
                        }
                    });
                });
            if close_clicked {
                open = false;
            }
            if confirmed {
                let tab = self.prefs.active_tab;
                self.prefs = PuzzlesPrefs {
                    active_tab: tab,
                    ..PuzzlesPrefs::default()
                };
                self.nonogram.load_handcrafted(0);
                self.codebreaker.new_game(4, true);
                self.riddles.select_riddle(1);
                dirty = true;
            }
            self.show_reset_confirm = open;
        }

        if dirty {
            self.save_prefs(ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codebreaker::{score_guess, CodebreakerStats};
    use crate::nonogram::{
        compute_clues, compute_col_clues, compute_row_clues, is_line_satisfied, ActivePuzzle,
        CellState, HANDCRAFTED_PUZZLES,
    };
    use crate::riddles::{check_riddle_answer, normalize_answer, RiddleCategory, RIDDLES};
    use crate::rng::SimpleRng;

    #[test]
    fn nonogram_clue_computation_and_satisfaction() {
        assert_eq!(compute_clues(&[false, false, false, false, false]), vec![0]);
        assert_eq!(compute_clues(&[true, true, false, true, true]), vec![2, 2]);
        assert_eq!(compute_clues(&[true, true, true, true, true]), vec![5]);
        assert_eq!(compute_clues(&[false, true, false, true, false]), vec![1, 1]);

        let clue = vec![2, 1];
        let ok_line = vec![
            CellState::Filled,
            CellState::Filled,
            CellState::MarkedX,
            CellState::Filled,
            CellState::Empty,
        ];
        assert!(is_line_satisfied(&clue, &ok_line));

        let bad_line = vec![
            CellState::Filled,
            CellState::Empty,
            CellState::Filled,
            CellState::Filled,
            CellState::Empty,
        ];
        assert!(!is_line_satisfied(&clue, &bad_line));

        assert!(is_line_satisfied(
            &[0],
            &[CellState::Empty, CellState::MarkedX, CellState::Empty]
        ));
        assert!(!is_line_satisfied(
            &[0],
            &[CellState::Empty, CellState::Filled, CellState::Empty]
        ));
    }

    #[test]
    fn nonogram_all_12_handcrafted_valid_and_distinct() {
        assert_eq!(HANDCRAFTED_PUZZLES.len(), 12);
        let mut seen_ids = BTreeSet::new();
        let mut seen_signatures = BTreeSet::new();

        for def in HANDCRAFTED_PUZZLES {
            assert!(seen_ids.insert(def.id), "duplicate id: {}", def.id);
            assert!(def.size == 5 || def.size == 10, "bad size for {}", def.id);
            assert_eq!(def.art.len(), def.size, "row count mismatch for {}", def.id);
            for (r, row_str) in def.art.iter().enumerate() {
                assert_eq!(
                    row_str.len(),
                    def.size,
                    "col count mismatch for {} row {}",
                    def.id,
                    r
                );
                // Every non-'.' pixel must have an entry in the palette.
                for ch in row_str.chars() {
                    if ch != '.' {
                        assert!(
                            def.palette.iter().any(|&(k, _)| k == ch),
                            "missing color '{}' in puzzle {}",
                            ch,
                            def.id
                        );
                    }
                }
            }

            let sol = def.solution_grid();
            let row_clues = compute_row_clues(&sol);
            let col_clues = compute_col_clues(&sol);
            assert_eq!(row_clues.len(), def.size);
            assert_eq!(col_clues.len(), def.size);
            // Every row and column in all handcrafted puzzles must be non-empty.
            for (r, rc) in row_clues.iter().enumerate() {
                assert!(
                    !rc.is_empty() && rc != &[0],
                    "empty row {} in puzzle {}",
                    r,
                    def.id
                );
            }
            for (c, cc) in col_clues.iter().enumerate() {
                assert!(
                    !cc.is_empty() && cc != &[0],
                    "empty col {} in puzzle {}",
                    c,
                    def.id
                );
            }

            // Distinct clue signatures across all 12 puzzles.
            let sig = format!("{:?}|{:?}", row_clues, col_clues);
            assert!(
                seen_signatures.insert(sig),
                "duplicate clue pattern found on {}",
                def.id
            );

            // Check ActivePuzzle builds cleanly and matches its own solution clues.
            let active = ActivePuzzle::from_handcrafted(def);
            let mut st = NonogramState::new();
            st.puzzle = active;
            st.board = sol
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|&v| if v { CellState::Filled } else { CellState::Empty })
                        .collect()
                })
                .collect();
            assert!(st.check_all_clues_satisfied(), "solution failed clues for {}", def.id);
        }
    }

    #[test]
    fn nonogram_random_generator_produces_valid_puzzles() {
        let mut rng = SimpleRng::from_seed(12345);
        for sz in [5, 10] {
            for serial in 1..=5 {
                let p = ActivePuzzle::generate_random(sz, &mut rng, serial);
                assert_eq!(p.size, sz);
                assert_eq!(p.solution.len(), sz);
                assert_eq!(p.row_clues.len(), sz);
                assert_eq!(p.col_clues.len(), sz);
                for r in 0..sz {
                    assert!(p.row_clues[r] != [0], "empty row in random puzzle");
                }
                for c in 0..sz {
                    assert!(p.col_clues[c] != [0], "empty col in random puzzle");
                }
            }
        }
    }

    #[test]
    fn codebreaker_scoring_handles_duplicates_and_edges() {
        // R=0, G=1, B=2, Y=3, P=4, O=5
        // Tricky duplicate case from spec: [R,R,G,B] vs [R,G,R,R] -> 1 exact, 2 partial
        assert_eq!(score_guess(&[0, 0, 1, 2], &[0, 1, 0, 0]), (1, 2));
        // All exact
        assert_eq!(score_guess(&[0, 1, 2, 3], &[0, 1, 2, 3]), (4, 0));
        // Zero match
        assert_eq!(score_guess(&[0, 0, 1, 1], &[2, 3, 4, 5]), (0, 0));
        // All right colors, all wrong slots
        assert_eq!(score_guess(&[0, 1, 2, 3], &[3, 2, 1, 0]), (0, 4));
        // Single color in secret, four copies in guess
        assert_eq!(score_guess(&[0, 1, 2, 3], &[0, 0, 0, 0]), (1, 0));
        // 5-peg duplicate case: [Y,Y,P,P,O] vs [P,Y,O,P,P]
        // exact: slot 1 (Y), slot 3 (P) -> 2
        // remaining secret: [Y, P, O], remaining guess: [P, O, P] -> partial: P(1)+O(1)=2
        assert_eq!(score_guess(&[3, 3, 4, 4, 5], &[4, 3, 5, 4, 4]), (2, 2));
    }

    #[test]
    fn codebreaker_unique_secret_and_stats() {
        let mut rng = SimpleRng::from_seed(99);
        let secret = CodebreakerState::generate_secret(5, false, &mut rng);
        assert_eq!(secret.len(), 5);
        let uniq: BTreeSet<u8> = secret.into_iter().collect();
        assert_eq!(uniq.len(), 5, "unique mode produced duplicate color");

        let mut stats = CodebreakerStats::default();
        stats.record_win(6);
        stats.record_win(4);
        stats.record_loss();
        stats.record_win(5);
        assert_eq!(stats.games_played, 4);
        assert_eq!(stats.wins, 3);
        assert_eq!(stats.current_streak, 1);
        assert_eq!(stats.best_guesses, Some(4));
        assert!((stats.win_percent() - 75.0).abs() < 0.01);
    }

    #[test]
    fn riddles_25_unique_with_hints_and_smart_matching() {
        assert_eq!(RIDDLES.len(), 25);
        let mut ids = BTreeSet::new();
        let mut titles = BTreeSet::new();
        let mut logic_cnt = 0;
        let mut word_cnt = 0;
        let mut lat_cnt = 0;
        let mut math_cnt = 0;

        for r in RIDDLES {
            assert!(ids.insert(r.id), "duplicate riddle id {}", r.id);
            assert!(titles.insert(r.title), "duplicate riddle title {}", r.title);
            assert!(!r.prompt.trim().is_empty());
            assert!(!r.answer_display.trim().is_empty());
            assert!(!r.accepted.is_empty());
            assert!(!r.hint1.trim().is_empty(), "empty hint1 on #{}", r.id);
            assert!(!r.hint2.trim().is_empty(), "empty hint2 on #{}", r.id);
            assert!(!r.explanation.trim().is_empty(), "empty explanation on #{}", r.id);
            assert!(
                check_riddle_answer(r, r.answer_display),
                "display answer rejected on #{}",
                r.id
            );
            match r.category {
                RiddleCategory::Logic => logic_cnt += 1,
                RiddleCategory::Wordplay => word_cnt += 1,
                RiddleCategory::Lateral => lat_cnt += 1,
                RiddleCategory::Math => math_cnt += 1,
            }
        }
        assert!(logic_cnt > 0 && word_cnt > 0 && lat_cnt > 0 && math_cnt > 0);
        assert_eq!(logic_cnt + word_cnt + lat_cnt + math_cnt, 25);

        // Normalization & synonym checks
        assert_eq!(normalize_answer("  An Echo! "), "echo");
        assert_eq!(normalize_answer("The  letter-R."), "letter r");
        assert!(check_riddle_answer(&RIDDLES[0], "AN echo!"));
        assert!(check_riddle_answer(&RIDDLES[0], "echo"));
        assert!(!check_riddle_answer(&RIDDLES[0], "shadow"));
        assert!(check_riddle_answer(&RIDDLES[4], "steps"));
        assert!(check_riddle_answer(&RIDDLES[4], "Footsteps!"));
        assert!(check_riddle_answer(&RIDDLES[19], "5"));
        assert!(check_riddle_answer(&RIDDLES[19], "five cents"));
        assert!(check_riddle_answer(&RIDDLES[24], "70"));
        assert!(check_riddle_answer(&RIDDLES[18], "Tim!"));
    }

    #[test]
    fn prefs_serde_roundtrip() {
        let mut prefs = PuzzlesPrefs {
            active_tab: ActiveTab::Riddles,
            codebreaker_num_pegs: 5,
            codebreaker_allow_duplicates: false,
            ..PuzzlesPrefs::default()
        };
        prefs.picross_solved.insert("heart".to_string());
        prefs.picross_solved.insert("octopus".to_string());
        prefs.codebreaker_stats.record_win(3);
        prefs.riddles_solved.insert(1);
        prefs.riddles_solved.insert(19);

        let json = serde_json::to_string(&prefs).expect("serialize prefs");
        let back: PuzzlesPrefs = serde_json::from_str(&json).expect("deserialize prefs");
        assert_eq!(back.active_tab, ActiveTab::Riddles);
        assert_eq!(back.picross_solved.len(), 2);
        assert_eq!(back.codebreaker_stats.best_guesses, Some(3));
        assert_eq!(back.codebreaker_num_pegs, 5);
        assert!(!back.codebreaker_allow_duplicates);
        assert!(back.riddles_solved.contains(&19));
    }
}
