use egui::{Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use octoking_ui::theme::{active_palette, ThemePreset};
use octoking_ui::widgets::{
    bevel_frame_raised, bevel_frame_sunken, classic_button, classic_toggle_button,
};
use serde::{Deserialize, Serialize};

use crate::nonogram::draw_star_icon;
use crate::rng::SimpleRng;

pub const MAX_GUESSES: usize = 10;
pub const NUM_COLORS: usize = 6;

#[derive(Debug, Clone, Copy)]
pub struct PegColorDef {
    pub id: u8,
    pub code: char,
    pub name: &'static str,
    pub fill: Color32,
    pub text: Color32,
}

pub const PEG_COLORS: [PegColorDef; NUM_COLORS] = [
    PegColorDef {
        id: 0,
        code: 'R',
        name: "Red",
        fill: Color32::from_rgb(0xD6, 0x28, 0x28),
        text: Color32::WHITE,
    },
    PegColorDef {
        id: 1,
        code: 'G',
        name: "Green",
        fill: Color32::from_rgb(0x2A, 0x9D, 0x4E),
        text: Color32::WHITE,
    },
    PegColorDef {
        id: 2,
        code: 'B',
        name: "Blue",
        fill: Color32::from_rgb(0x1D, 0x5E, 0xC4),
        text: Color32::WHITE,
    },
    PegColorDef {
        id: 3,
        code: 'Y',
        name: "Yellow",
        fill: Color32::from_rgb(0xEE, 0xC4, 0x1A),
        text: Color32::BLACK,
    },
    PegColorDef {
        id: 4,
        code: 'P',
        name: "Purple",
        fill: Color32::from_rgb(0x7B, 0x2C, 0xBF),
        text: Color32::WHITE,
    },
    PegColorDef {
        id: 5,
        code: 'O',
        name: "Orange",
        fill: Color32::from_rgb(0xEB, 0x6E, 0x18),
        text: Color32::WHITE,
    },
];

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CodebreakerStats {
    #[serde(default)]
    pub games_played: u32,
    #[serde(default)]
    pub wins: u32,
    #[serde(default)]
    pub current_streak: u32,
    #[serde(default)]
    pub best_guesses: Option<usize>,
}

impl CodebreakerStats {
    pub fn win_percent(&self) -> f32 {
        if self.games_played == 0 {
            0.0
        } else {
            (self.wins as f32 / self.games_played as f32) * 100.0
        }
    }

    pub fn record_win(&mut self, guesses_used: usize) {
        self.games_played += 1;
        self.wins += 1;
        self.current_streak += 1;
        self.best_guesses = Some(match self.best_guesses {
            Some(best) => best.min(guesses_used),
            None => guesses_used,
        });
    }

    pub fn record_loss(&mut self) {
        self.games_played += 1;
        self.current_streak = 0;
    }
}

/// Computes exact (black pegs: right color & slot) and partial (white pegs: right color, wrong slot).
/// Accurately handles duplicate colors in both secret and guess.
pub fn score_guess(secret: &[u8], guess: &[u8]) -> (usize, usize) {
    debug_assert_eq!(secret.len(), guess.len());
    let mut exact = 0usize;
    let mut secret_counts = [0usize; NUM_COLORS];
    let mut guess_counts = [0usize; NUM_COLORS];

    for (&s, &g) in secret.iter().zip(guess.iter()) {
        if s == g {
            exact += 1;
        } else {
            if (s as usize) < NUM_COLORS {
                secret_counts[s as usize] += 1;
            }
            if (g as usize) < NUM_COLORS {
                guess_counts[g as usize] += 1;
            }
        }
    }

    let partial = secret_counts
        .iter()
        .zip(guess_counts.iter())
        .map(|(a, b)| (*a).min(*b))
        .sum();

    (exact, partial)
}

#[derive(Debug, Clone)]
pub struct GuessRow {
    pub pegs: Vec<u8>,
    pub exact: usize,
    pub partial: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameStatus {
    Playing,
    Won,
    Lost,
    GaveUp,
}

pub struct CodebreakerState {
    pub num_pegs: usize,
    pub allow_duplicates: bool,
    pub secret: Vec<u8>,
    pub guesses: Vec<GuessRow>,
    pub current: Vec<Option<u8>>,
    pub selected_slot: usize,
    pub status: GameStatus,
    pub status_message: String,
    serial: u64,
}

impl Default for CodebreakerState {
    fn default() -> Self {
        Self::new(4, true)
    }
}

impl CodebreakerState {
    pub fn new(num_pegs: usize, allow_duplicates: bool) -> Self {
        let clamped = if num_pegs >= 5 { 5 } else { 4 };
        let mut state = Self {
            num_pegs: clamped,
            allow_duplicates,
            secret: Vec::new(),
            guesses: Vec::new(),
            current: vec![None; clamped],
            selected_slot: 0,
            status: GameStatus::Playing,
            status_message: "Pick colors (1-6 or R/G/B/Y/P/O) and press Enter.".to_string(),
            serial: 1,
        };
        state.new_game(clamped, allow_duplicates);
        state
    }

    pub fn new_game(&mut self, num_pegs: usize, allow_duplicates: bool) {
        self.num_pegs = if num_pegs >= 5 { 5 } else { 4 };
        self.allow_duplicates = allow_duplicates;
        let mut rng = SimpleRng::from_clock(self.serial.wrapping_add(1337));
        self.serial = self.serial.wrapping_add(1);
        self.secret = Self::generate_secret(self.num_pegs, allow_duplicates, &mut rng);
        self.guesses.clear();
        self.current = vec![None; self.num_pegs];
        self.selected_slot = 0;
        self.status = GameStatus::Playing;
        self.status_message = format!(
            "New {}-peg code ready ({}). 10 guesses remaining.",
            self.num_pegs,
            if allow_duplicates {
                "duplicates allowed"
            } else {
                "unique colors"
            }
        );
    }

    pub fn generate_secret(num_pegs: usize, allow_duplicates: bool, rng: &mut SimpleRng) -> Vec<u8> {
        let n = num_pegs.clamp(1, NUM_COLORS);
        if allow_duplicates {
            (0..n).map(|_| rng.gen_range(NUM_COLORS) as u8).collect()
        } else {
            let mut pool: Vec<u8> = (0..NUM_COLORS as u8).collect();
            for i in (1..pool.len()).rev() {
                let j = rng.gen_range(i + 1);
                pool.swap(i, j);
            }
            pool.truncate(n);
            pool
        }
    }

    pub fn set_slot_color(&mut self, color_id: u8) {
        if self.status != GameStatus::Playing || (color_id as usize) >= NUM_COLORS {
            return;
        }
        if !self.allow_duplicates {
            // If unique-color mode and another slot already has this color, clear that slot first
            // so the player can seamlessly rearrange colors.
            for (idx, slot) in self.current.iter_mut().enumerate() {
                if idx != self.selected_slot && *slot == Some(color_id) {
                    *slot = None;
                }
            }
        }
        self.current[self.selected_slot] = Some(color_id);
        // Advance to next empty slot, or next slot cyclically.
        if let Some(next_empty) = ((self.selected_slot + 1)..self.num_pegs)
            .chain(0..self.selected_slot)
            .find(|&i| self.current[i].is_none())
        {
            self.selected_slot = next_empty;
        } else if self.selected_slot + 1 < self.num_pegs {
            self.selected_slot += 1;
        }
    }

    pub fn backspace(&mut self) {
        if self.status != GameStatus::Playing {
            return;
        }
        if self.current[self.selected_slot].is_some() {
            self.current[self.selected_slot] = None;
        } else if self.selected_slot > 0 {
            self.selected_slot -= 1;
            self.current[self.selected_slot] = None;
        }
    }

    pub fn clear_current(&mut self) {
        if self.status != GameStatus::Playing {
            return;
        }
        self.current.fill(None);
        self.selected_slot = 0;
    }

    pub fn current_complete(&self) -> bool {
        self.current.iter().all(|s| s.is_some())
    }

    /// Submits the current guess. Returns `true` if stats changed (win/loss).
    pub fn submit_guess(&mut self, stats: &mut CodebreakerStats) -> bool {
        if self.status != GameStatus::Playing {
            return false;
        }
        if !self.current_complete() {
            self.status_message = format!("Fill all {} peg slots before submitting.", self.num_pegs);
            return false;
        }
        let pegs: Vec<u8> = self.current.iter().filter_map(|&c| c).collect();
        let (exact, partial) = score_guess(&self.secret, &pegs);
        self.guesses.push(GuessRow {
            pegs,
            exact,
            partial,
        });
        self.current.fill(None);
        self.selected_slot = 0;

        if exact == self.num_pegs {
            self.status = GameStatus::Won;
            let count = self.guesses.len();
            stats.record_win(count);
            self.status_message = format!("Cracked the code in {} guess{}!", count, if count == 1 { "" } else { "es" });
            true
        } else if self.guesses.len() >= MAX_GUESSES {
            self.status = GameStatus::Lost;
            stats.record_loss();
            self.status_message = "Out of guesses! Secret code revealed.".to_string();
            true
        } else {
            let left = MAX_GUESSES - self.guesses.len();
            self.status_message = format!(
                "{} black, {} white -- {} guess{} left.",
                exact,
                partial,
                left,
                if left == 1 { "" } else { "es" }
            );
            false
        }
    }

    /// Reveals secret code and counts as a loss (if still playing). Returns `true` if stats changed.
    pub fn give_up(&mut self, stats: &mut CodebreakerStats) -> bool {
        if self.status != GameStatus::Playing {
            return false;
        }
        self.status = GameStatus::GaveUp;
        stats.record_loss();
        self.status_message = "Code revealed. Try another round with F2!".to_string();
        true
    }

    /// Renders Codebreaker tab. Returns `true` if persisted prefs/stats changed.
    pub fn ui(&mut self, ui: &mut egui::Ui, stats: &mut CodebreakerStats) -> bool {
        let mut changed = false;
        let palette = active_palette(ui.ctx());
        let is_dark = matches!(palette.preset, ThemePreset::RetroDark);

        // Handle keyboard input when playing
        if self.status == GameStatus::Playing {
            let mut key_color: Option<u8> = None;
            let mut do_backspace = false;
            let mut do_enter = false;
            let mut move_dir: isize = 0;

            ui.input(|i| {
                for ev in &i.events {
                    if let egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } = ev
                    {
                        if modifiers.ctrl || modifiers.alt || modifiers.command {
                            continue;
                        }
                        match key {
                            egui::Key::Num1 | egui::Key::R => key_color = Some(0),
                            egui::Key::Num2 | egui::Key::G => key_color = Some(1),
                            egui::Key::Num3 | egui::Key::B => key_color = Some(2),
                            egui::Key::Num4 | egui::Key::Y => key_color = Some(3),
                            egui::Key::Num5 | egui::Key::P => key_color = Some(4),
                            egui::Key::Num6 | egui::Key::O => key_color = Some(5),
                            egui::Key::Backspace => do_backspace = true,
                            egui::Key::Enter => do_enter = true,
                            egui::Key::ArrowLeft => move_dir = -1,
                            egui::Key::ArrowRight => move_dir = 1,
                            _ => {}
                        }
                    }
                }
            });

            if let Some(cid) = key_color {
                self.set_slot_color(cid);
            }
            if do_backspace {
                self.backspace();
            }
            if move_dir < 0 && self.selected_slot > 0 {
                self.selected_slot -= 1;
            } else if move_dir > 0 && self.selected_slot + 1 < self.num_pegs {
                self.selected_slot += 1;
            }
            if do_enter && self.submit_guess(stats) {
                changed = true;
            }
        }

        // Toolbar row
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("Mode:").strong());
            if classic_toggle_button(ui, "4 Pegs", self.num_pegs == 4).clicked()
                && self.num_pegs != 4
            {
                self.new_game(4, self.allow_duplicates);
                changed = true;
            }
            if classic_toggle_button(ui, "5 Pegs", self.num_pegs == 5).clicked()
                && self.num_pegs != 5
            {
                self.new_game(5, self.allow_duplicates);
                changed = true;
            }
            ui.separator();
            let mut dup = self.allow_duplicates;
            if ui.checkbox(&mut dup, "Allow Duplicates").changed() {
                self.new_game(self.num_pegs, dup);
                changed = true;
            }
            ui.separator();
            if classic_button(ui, "New Game (F2)").clicked() {
                self.new_game(self.num_pegs, self.allow_duplicates);
            }
            if self.status == GameStatus::Playing && classic_button(ui, "Reveal Code").clicked()
                && self.give_up(stats)
            {
                changed = true;
            }
        });

        ui.add_space(4.0);

        // Status banner on win/loss
        match self.status {
            GameStatus::Won => {
                egui::Frame::new()
                    .fill(Color32::from_rgb(0xE8, 0xF5, 0xE9))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x2E, 0x7D, 0x32)))
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            draw_star_icon(ui, 16.0, Color32::from_rgb(0xE5, 0xA9, 0x10));
                            ui.label(
                                egui::RichText::new(format!(
                                    "YOU CRACKED IT! {} guess{} used.",
                                    self.guesses.len(),
                                    if self.guesses.len() == 1 { "" } else { "es" }
                                ))
                                .strong()
                                .color(Color32::from_rgb(0x1B, 0x5E, 0x20)),
                            );
                            if classic_button(ui, "Play Again").clicked() {
                                self.new_game(self.num_pegs, self.allow_duplicates);
                            }
                        });
                    });
                ui.add_space(4.0);
            }
            GameStatus::Lost | GameStatus::GaveUp => {
                egui::Frame::new()
                    .fill(Color32::from_rgb(0xFD, 0xEC, 0xEA))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0xC6, 0x28, 0x28)))
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let label = if self.status == GameStatus::Lost {
                                "Out of guesses -- secret code revealed below!"
                            } else {
                                "Secret code revealed below!"
                            };
                            ui.label(
                                egui::RichText::new(label)
                                    .strong()
                                    .color(Color32::from_rgb(0x8E, 0x1C, 0x1C)),
                            );
                            if classic_button(ui, "Try Again").clicked() {
                                self.new_game(self.num_pegs, self.allow_duplicates);
                            }
                        });
                    });
                ui.add_space(4.0);
            }
            GameStatus::Playing => {}
        }

        // Main two-column layout: Board on left, Palette + Legend + Stats on right
        let peg_size = 30.0_f32;
        let peg_gap = 7.0_f32;
        let slots_w = self.num_pegs as f32 * peg_size + (self.num_pegs - 1) as f32 * peg_gap;
        let feedback_w = 56.0_f32;
        let row_num_w = 24.0_f32;
        let board_inner_w = row_num_w + 6.0 + slots_w + 14.0 + feedback_w;

        ui.horizontal(|ui| {
            // Left: Guess Board
            bevel_frame_sunken(ui, |ui| {
                ui.set_min_width(board_inner_w);
                ui.vertical(|ui| {
                    // Secret code row
                    let secret_bg = if is_dark {
                        Color32::from_rgb(0x28, 0x2E, 0x3A)
                    } else {
                        Color32::from_rgb(0xDF, 0xE4, 0xEC)
                    };
                    egui::Frame::new()
                        .fill(secret_bg)
                        .stroke(Stroke::new(1.0_f32, palette.bevel_shadow))
                        .inner_margin(egui::Margin::symmetric(4, 4))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.allocate_ui_with_layout(
                                    Vec2::new(row_num_w, peg_size),
                                    egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                                    |ui| {
                                        ui.label(egui::RichText::new("?").strong());
                                    },
                                );
                                let revealed = self.status != GameStatus::Playing;
                                for i in 0..self.num_pegs {
                                    let (rect, _) = ui.allocate_exact_size(
                                        Vec2::splat(peg_size),
                                        Sense::hover(),
                                    );
                                    if revealed {
                                        paint_peg(ui.painter(), rect, self.secret[i], false, &palette);
                                    } else {
                                        paint_hidden_peg(ui.painter(), rect, &palette);
                                    }
                                    if i + 1 < self.num_pegs {
                                        ui.add_space(peg_gap - ui.spacing().item_spacing.x);
                                    }
                                }
                                ui.add_space(6.0);
                                ui.label(
                                    egui::RichText::new(if revealed { "CODE" } else { "SECRET" })
                                        .small()
                                        .strong()
                                        .color(palette.text_muted),
                                );
                            });
                        });

                    ui.add_space(4.0);

                    // 10 rows (bottom-to-top feel? Top-to-bottom 1..=10 is super clear and scannable!)
                    for row_idx in 0..MAX_GUESSES {
                        let is_active =
                            self.status == GameStatus::Playing && row_idx == self.guesses.len();
                        let row_bg = if is_active {
                            if is_dark {
                                Color32::from_rgb(0x2F, 0x3B, 0x4E)
                            } else {
                                Color32::from_rgb(0xE8, 0xF0, 0xFE)
                            }
                        } else if row_idx % 2 == 1 {
                            if is_dark {
                                Color32::from_rgb(0x23, 0x27, 0x2E)
                            } else {
                                Color32::from_rgb(0xF4, 0xF4, 0xF4)
                            }
                        } else {
                            palette.surface_bg
                        };

                        egui::Frame::new()
                            .fill(row_bg)
                            .inner_margin(egui::Margin::symmetric(4, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    // Row number
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(row_num_w, peg_size),
                                        egui::Layout::centered_and_justified(
                                            egui::Direction::LeftToRight,
                                        ),
                                        |ui| {
                                            let txt = egui::RichText::new(format!("{:>2}", row_idx + 1))
                                                .small()
                                                .color(if is_active {
                                                    palette.text_primary
                                                } else {
                                                    palette.text_muted
                                                });
                                            ui.label(if is_active { txt.strong() } else { txt });
                                        },
                                    );

                                    // Slots
                                    if let Some(guess) = self.guesses.get(row_idx) {
                                        for i in 0..self.num_pegs {
                                            let (rect, _) = ui.allocate_exact_size(
                                                Vec2::splat(peg_size),
                                                Sense::hover(),
                                            );
                                            paint_peg(
                                                ui.painter(),
                                                rect,
                                                guess.pegs[i],
                                                false,
                                                &palette,
                                            );
                                            if i + 1 < self.num_pegs {
                                                ui.add_space(peg_gap - ui.spacing().item_spacing.x);
                                            }
                                        }
                                        ui.add_space(6.0);
                                        let (fb_rect, _) = ui.allocate_exact_size(
                                            Vec2::new(feedback_w, peg_size),
                                            Sense::hover(),
                                        );
                                        paint_feedback_pegs(
                                            ui.painter(),
                                            fb_rect,
                                            self.num_pegs,
                                            guess.exact,
                                            guess.partial,
                                            &palette,
                                        );
                                    } else if is_active {
                                        for i in 0..self.num_pegs {
                                            let (rect, resp) = ui.allocate_exact_size(
                                                Vec2::splat(peg_size),
                                                Sense::click(),
                                            );
                                            let selected = i == self.selected_slot;
                                            if let Some(cid) = self.current[i] {
                                                paint_peg(
                                                    ui.painter(),
                                                    rect,
                                                    cid,
                                                    selected,
                                                    &palette,
                                                );
                                            } else {
                                                paint_empty_slot(
                                                    ui.painter(),
                                                    rect,
                                                    selected,
                                                    &palette,
                                                );
                                            }
                                            if resp.clicked() {
                                                self.selected_slot = i;
                                            }
                                            if resp.secondary_clicked() {
                                                self.current[i] = None;
                                                self.selected_slot = i;
                                            }
                                            if i + 1 < self.num_pegs {
                                                ui.add_space(peg_gap - ui.spacing().item_spacing.x);
                                            }
                                        }
                                        ui.add_space(6.0);
                                        let (fb_rect, _) = ui.allocate_exact_size(
                                            Vec2::new(feedback_w, peg_size),
                                            Sense::hover(),
                                        );
                                        paint_feedback_pegs(
                                            ui.painter(),
                                            fb_rect,
                                            self.num_pegs,
                                            0,
                                            0,
                                            &palette,
                                        );
                                    } else {
                                        for i in 0..self.num_pegs {
                                            let (rect, _) = ui.allocate_exact_size(
                                                Vec2::splat(peg_size),
                                                Sense::hover(),
                                            );
                                            paint_empty_slot(
                                                ui.painter(),
                                                rect,
                                                false,
                                                &palette,
                                            );
                                            if i + 1 < self.num_pegs {
                                                ui.add_space(peg_gap - ui.spacing().item_spacing.x);
                                            }
                                        }
                                        ui.add_space(6.0);
                                        let (fb_rect, _) = ui.allocate_exact_size(
                                            Vec2::new(feedback_w, peg_size),
                                            Sense::hover(),
                                        );
                                        paint_feedback_pegs(
                                            ui.painter(),
                                            fb_rect,
                                            self.num_pegs,
                                            0,
                                            0,
                                            &palette,
                                        );
                                    }
                                });
                            });
                    }
                });
            });

            ui.add_space(10.0);

            // Right: Color Picker + Controls + Legend + Stats
            ui.vertical(|ui| {
                bevel_frame_raised(ui, |ui| {
                    ui.set_min_width(240.0);
                    ui.label(egui::RichText::new("Pick Color (keys 1-6)").strong());
                    ui.add_space(4.0);
                    egui::Grid::new("cb_color_palette")
                        .num_columns(2)
                        .spacing(Vec2::new(6.0, 6.0))
                        .show(ui, |ui| {
                            for (idx, def) in PEG_COLORS.iter().enumerate() {
                                let (rect, resp) = ui.allocate_exact_size(
                                    Vec2::new(112.0, 32.0),
                                    Sense::click(),
                                );
                                let pressed = resp.is_pointer_button_down_on();
                                let bg = if resp.hovered() && !pressed {
                                    palette.panel_bg_alt
                                } else {
                                    palette.panel_bg
                                };
                                ui.painter().rect_filled(rect, CornerRadius::ZERO, bg);
                                octoking_ui::widgets::draw_bevel_rect(
                                    ui.painter(),
                                    rect,
                                    !pressed,
                                    &palette,
                                );
                                let peg_rect = Rect::from_min_size(
                                    Pos2::new(rect.left() + 6.0, rect.center().y - 11.0),
                                    Vec2::splat(22.0),
                                );
                                paint_peg(ui.painter(), peg_rect, def.id, false, &palette);
                                ui.painter().text(
                                    Pos2::new(peg_rect.right() + 7.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    format!("{} ({})", def.name, def.id + 1),
                                    egui::FontId::proportional(12.0),
                                    palette.text_primary,
                                );
                                if resp.clicked() && self.status == GameStatus::Playing {
                                    self.set_slot_color(def.id);
                                }
                                if idx % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                        });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let ready = self.status == GameStatus::Playing && self.current_complete();
                        ui.add_enabled_ui(ready, |ui| {
                            if classic_button(ui, "Submit Guess").clicked()
                                && self.submit_guess(stats)
                            {
                                changed = true;
                            }
                        });
                        if classic_button(ui, "Clear Row").clicked() {
                            self.clear_current();
                        }
                        if classic_button(ui, "Bksp").clicked() {
                            self.backspace();
                        }
                    });
                });

                ui.add_space(8.0);

                // Feedback key
                bevel_frame_raised(ui, |ui| {
                    ui.set_min_width(240.0);
                    ui.label(egui::RichText::new("Feedback Key").strong());
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 5.5, Color32::BLACK);
                        ui.painter().circle_stroke(
                            r.center(),
                            5.5,
                            Stroke::new(1.0_f32, Color32::from_rgb(0x90, 0x90, 0x90)),
                        );
                        ui.label("Black: right color & slot");
                    });
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 5.5, Color32::WHITE);
                        ui.painter().circle_stroke(
                            r.center(),
                            5.5,
                            Stroke::new(1.2_f32, Color32::from_rgb(0x30, 0x30, 0x30)),
                        );
                        ui.label("White: right color, wrong slot");
                    });
                    ui.add_space(2.0);
                    ui.label(
                        egui::RichText::new("Tip: Right-click a slot to clear it.")
                            .small()
                            .color(palette.text_muted),
                    );
                });

                ui.add_space(8.0);

                // Stats panel
                bevel_frame_raised(ui, |ui| {
                    ui.set_min_width(240.0);
                    ui.label(egui::RichText::new("Codebreaker Stats").strong());
                    ui.add_space(3.0);
                    egui::Grid::new("cb_stats_grid")
                        .num_columns(2)
                        .spacing(Vec2::new(18.0, 3.0))
                        .show(ui, |ui| {
                            ui.label("Games Played:");
                            ui.label(egui::RichText::new(stats.games_played.to_string()).strong());
                            ui.end_row();
                            ui.label("Wins:");
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} ({:.0}%)",
                                    stats.wins,
                                    stats.win_percent()
                                ))
                                .strong(),
                            );
                            ui.end_row();
                            ui.label("Current Streak:");
                            ui.label(egui::RichText::new(stats.current_streak.to_string()).strong());
                            ui.end_row();
                            ui.label("Best Guesses:");
                            let best_txt = stats
                                .best_guesses
                                .map(|b| format!("{}", b))
                                .unwrap_or_else(|| "-".to_string());
                            ui.label(egui::RichText::new(best_txt).strong());
                            ui.end_row();
                        });
                });
            });
        });

        changed
    }
}

fn paint_peg(
    painter: &egui::Painter,
    rect: Rect,
    color_id: u8,
    selected: bool,
    palette: &octoking_ui::theme::RetroPalette,
) {
    let def = &PEG_COLORS[(color_id as usize).min(NUM_COLORS - 1)];
    let center = rect.center();
    let radius = rect.width().min(rect.height()) * 0.43;

    if selected {
        painter.rect_stroke(
            rect.shrink(0.5),
            CornerRadius::ZERO,
            Stroke::new(2.0_f32, palette.selection_bg),
            StrokeKind::Inside,
        );
    }

    // Subtle drop shadow
    painter.circle_filled(
        center + Vec2::new(1.0, 1.0),
        radius,
        Color32::from_rgba_unmultiplied(0, 0, 0, 70),
    );
    // Main peg circle
    painter.circle_filled(center, radius, def.fill);
    painter.circle_stroke(center, radius, Stroke::new(1.2_f32, Color32::from_rgb(0x20, 0x20, 0x20)));
    // Tactile retro specular highlight
    painter.circle_filled(
        center + Vec2::new(-radius * 0.30, -radius * 0.30),
        radius * 0.22,
        Color32::from_rgba_unmultiplied(255, 255, 255, 95),
    );
    // Crisp letter code for colorblind-friendly readability
    painter.text(
        center + Vec2::new(0.0, 0.5),
        egui::Align2::CENTER_CENTER,
        def.code.to_string(),
        egui::FontId::proportional((radius * 1.05).max(10.0)),
        def.text,
    );
}

fn paint_empty_slot(
    painter: &egui::Painter,
    rect: Rect,
    selected: bool,
    palette: &octoking_ui::theme::RetroPalette,
) {
    let center = rect.center();
    let radius = rect.width().min(rect.height()) * 0.35;
    if selected {
        painter.rect_stroke(
            rect.shrink(0.5),
            CornerRadius::ZERO,
            Stroke::new(2.0_f32, palette.selection_bg),
            StrokeKind::Inside,
        );
    }
    painter.circle_filled(center, radius, palette.panel_bg_alt);
    painter.circle_stroke(center, radius, Stroke::new(1.0_f32, palette.bevel_shadow));
}

fn paint_hidden_peg(
    painter: &egui::Painter,
    rect: Rect,
    palette: &octoking_ui::theme::RetroPalette,
) {
    let inner = rect.shrink(2.0);
    painter.rect_filled(inner, CornerRadius::ZERO, palette.panel_bg);
    octoking_ui::widgets::draw_bevel_rect(painter, inner, true, palette);
    painter.text(
        inner.center(),
        egui::Align2::CENTER_CENTER,
        "?",
        egui::FontId::proportional(14.0),
        palette.text_primary,
    );
}

fn paint_feedback_pegs(
    painter: &egui::Painter,
    rect: Rect,
    num_pegs: usize,
    exact: usize,
    partial: usize,
    palette: &octoking_ui::theme::RetroPalette,
) {
    let cols = if num_pegs >= 5 { 3 } else { 2 };
    let rows = 2;
    let dx = 14.0_f32;
    let dy = 12.0_f32;
    let start_x = rect.center().x - (cols as f32 - 1.0) * dx * 0.5;
    let start_y = rect.center().y - (rows as f32 - 1.0) * dy * 0.5;

    for i in 0..num_pegs {
        let r = i / cols;
        let c = i % cols;
        let center = Pos2::new(start_x + c as f32 * dx, start_y + r as f32 * dy);
        if i < exact {
            painter.circle_filled(center, 4.8, Color32::BLACK);
            painter.circle_stroke(
                center,
                4.8,
                Stroke::new(1.0_f32, Color32::from_rgb(0x90, 0x90, 0x90)),
            );
        } else if i < exact + partial {
            painter.circle_filled(center, 4.8, Color32::WHITE);
            painter.circle_stroke(
                center,
                4.8,
                Stroke::new(1.2_f32, Color32::from_rgb(0x28, 0x28, 0x28)),
            );
        } else {
            painter.circle_filled(center, 2.5, palette.bevel_shadow);
        }
    }
}
