mod engine;
mod paint;
mod prefs;

use std::time::Duration;

use egui::{
    pos2, vec2, Align, Align2, CornerRadius, Key, Layout, Margin, Rect, RichText, Sense, Ui,
};
use octoking_core::{
    IconId, ModuleCategory, ModuleCommand, ModuleMeta, OctoModule, ServiceContext,
};
use octoking_ui::{
    active_palette, bevel_frame_sunken, classic_button, classic_menu_bar, classic_status_bar,
    classic_status_pane, draw_bevel_rect,
};

use crate::engine::{
    BoardConfig, CellMark, GameEngine, GameStatus, RevealResult, MAX_HEIGHT, MAX_WIDTH,
    MIN_HEIGHT, MIN_MINES, MIN_WIDTH,
};
use crate::paint::{
    draw_flag, draw_hint_highlight, draw_led_display, draw_mine, draw_number,
    draw_question_mark, draw_revealed_tile_bg, draw_smiley_button, draw_unrevealed_tile,
    draw_wrong_flag,
};
use crate::prefs::{load_prefs, save_prefs, DifficultyPreset, MinesweeperPrefs};

#[derive(Default)]
struct BoardInputState {
    left_down: bool,
    right_down: bool,
    middle_down: bool,
    chord_active: bool,
    suppress_left_release: bool,
    hovered_cell: Option<(usize, usize)>,
}

impl BoardInputState {
    fn reset_if_all_released(&mut self) {
        if !self.left_down && !self.right_down && !self.middle_down {
            self.chord_active = false;
            self.suppress_left_release = false;
        }
    }

    fn clear(&mut self) {
        *self = Self::default();
    }
}

pub struct MinesweeperModule {
    engine: GameEngine,
    prefs: MinesweeperPrefs,
    prefs_loaded: bool,
    input: BoardInputState,
    smiley_pressed: bool,

    // Modals
    show_custom_modal: bool,
    custom_w_input: i32,
    custom_h_input: i32,
    custom_m_input: i32,
    show_best_times_modal: bool,
    show_new_best_modal: bool,
    new_best_name: String,
    new_best_preset: DifficultyPreset,
    new_best_seconds: u32,
    new_best_focus_requested: bool,
    show_how_to_play: bool,
}

impl Default for MinesweeperModule {
    fn default() -> Self {
        Self::new()
    }
}

impl MinesweeperModule {
    pub fn new() -> Self {
        let prefs = MinesweeperPrefs::default();
        let config = prefs.active_config();
        Self {
            engine: GameEngine::new(prefs.last_difficulty, config),
            prefs,
            prefs_loaded: false,
            input: BoardInputState::default(),
            smiley_pressed: false,
            show_custom_modal: false,
            custom_w_input: 12,
            custom_h_input: 12,
            custom_m_input: 25,
            show_best_times_modal: false,
            show_new_best_modal: false,
            new_best_name: "Player".to_string(),
            new_best_preset: DifficultyPreset::Beginner,
            new_best_seconds: 0,
            new_best_focus_requested: false,
            show_how_to_play: false,
        }
    }

    fn ensure_prefs_loaded(&mut self, ctx: &ServiceContext) {
        if !self.prefs_loaded {
            self.prefs_loaded = true;
            self.prefs = load_prefs(ctx);
            self.custom_w_input = self.prefs.custom_width as i32;
            self.custom_h_input = self.prefs.custom_height as i32;
            self.custom_m_input = self.prefs.custom_mines as i32;
            let cfg = self.prefs.active_config();
            self.engine = GameEngine::new(self.prefs.last_difficulty, cfg);
        }
    }

    fn any_modal_open(&self) -> bool {
        self.show_custom_modal
            || self.show_best_times_modal
            || self.show_new_best_modal
            || self.show_how_to_play
    }

    fn start_new_game(&mut self) {
        self.engine.restart();
        self.input.clear();
        self.smiley_pressed = false;
    }

    fn set_difficulty(&mut self, preset: DifficultyPreset, ctx: &mut ServiceContext) {
        self.prefs.last_difficulty = preset;
        let cfg = self.prefs.active_config();
        self.engine = GameEngine::new(preset, cfg);
        self.input.clear();
        self.smiley_pressed = false;
        save_prefs(ctx, &self.prefs);
    }

    fn open_custom_modal(&mut self) {
        self.custom_w_input = self.prefs.custom_width as i32;
        self.custom_h_input = self.prefs.custom_height as i32;
        self.custom_m_input = self.prefs.custom_mines as i32;
        self.show_custom_modal = true;
        self.input.clear();
    }

    fn trigger_hint(&mut self) {
        if !matches!(self.engine.status, GameStatus::Ready | GameStatus::Playing) {
            return;
        }
        // Pressing H a second time while a hint is already active reveals that hinted safe cell.
        if let Some((hx, hy)) = self.engine.hint_cell {
            let res = self.engine.reveal(hx, hy);
            self.handle_reveal_outcome(res);
            return;
        }
        self.engine.find_hint();
    }

    fn handle_reveal_outcome(&mut self, res: RevealResult) {
        if res == RevealResult::Won {
            let secs = self.engine.elapsed_seconds();
            if self.prefs.best_times.is_new_best(self.engine.preset, secs) {
                self.new_best_preset = self.engine.preset;
                self.new_best_seconds = secs;
                if self.new_best_name.trim().is_empty() {
                    self.new_best_name = "Player".to_string();
                }
                self.show_new_best_modal = true;
                self.new_best_focus_requested = true;
            }
        }
    }

    fn render_menu_bar(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        classic_menu_bar(ui, |ui| {
            ui.menu_button("Game", |ui| {
                ui.set_min_width(185.0);
                if ui.button("New                      F2").clicked() {
                    self.start_new_game();
                    ui.close_menu();
                }
                ui.separator();

                let preset = self.engine.preset;
                if ui
                    .selectable_label(preset == DifficultyPreset::Beginner, "Beginner  (9x9, 10)")
                    .clicked()
                {
                    self.set_difficulty(DifficultyPreset::Beginner, ctx);
                    ui.close_menu();
                }
                if ui
                    .selectable_label(
                        preset == DifficultyPreset::Intermediate,
                        "Intermediate  (16x16, 40)",
                    )
                    .clicked()
                {
                    self.set_difficulty(DifficultyPreset::Intermediate, ctx);
                    ui.close_menu();
                }
                if ui
                    .selectable_label(preset == DifficultyPreset::Expert, "Expert  (30x16, 99)")
                    .clicked()
                {
                    self.set_difficulty(DifficultyPreset::Expert, ctx);
                    ui.close_menu();
                }
                if ui
                    .selectable_label(preset == DifficultyPreset::Custom, "Custom...")
                    .clicked()
                {
                    self.open_custom_modal();
                    ui.close_menu();
                }

                ui.separator();
                if ui
                    .checkbox(&mut self.prefs.marks_enabled, "Marks (?)")
                    .changed()
                {
                    save_prefs(ctx, &self.prefs);
                }
                if ui.button("Hint                     H").clicked() {
                    self.trigger_hint();
                    ui.close_menu();
                }

                ui.separator();
                if ui.button("Best Times...").clicked() {
                    self.show_best_times_modal = true;
                    ui.close_menu();
                }
            });

            ui.menu_button("Help", |ui| {
                ui.set_min_width(195.0);
                if ui.button("How to Play...").clicked() {
                    self.show_how_to_play = true;
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Credits & About OctoKing").clicked() {
                    ctx.push_command(ModuleCommand::ShowCredits);
                    ui.close_menu();
                }
            });
        });
    }

    fn render_game_area(&mut self, ui: &mut Ui) {
        let palette = active_palette(ui.ctx());
        let cols = self.engine.config.width;
        let rows = self.engine.config.height;

        // Reserve space for the bottom status bar so it is never clipped.
        let status_reserve = 28.0;
        let avail_w = ui.available_width().max(120.0);
        let avail_h = (ui.available_height() - status_reserve).max(120.0);

        // Cabinet padding: outer margin (8*2) + outer frame padding (8*2) + board border (2*2)
        // Height also includes HUD strip (44) + gap (6).
        let overhead_w = 40.0;
        let overhead_h = 88.0;
        let max_tile_w = ((avail_w - overhead_w) / cols as f32).floor();
        let max_tile_h = ((avail_h - overhead_h) / rows as f32).floor();
        let tile_size = max_tile_w.min(max_tile_h).clamp(14.0, 44.0);

        let board_w = cols as f32 * tile_size;
        let board_h = rows as f32 * tile_size;
        let hud_w = board_w.max(198.0);
        let inner_w = hud_w;
        let cabinet_w = inner_w + 16.0;
        let cabinet_h = 44.0 + 6.0 + board_h + 24.0;

        let needs_scroll = cabinet_w + 12.0 > avail_w || cabinet_h + 12.0 > avail_h;

        let draw_cabinet = |this: &mut Self, ui: &mut Ui| {
            let modal_open = this.any_modal_open();
            let cabinet_frame = egui::Frame::new()
                .fill(palette.panel_bg)
                .inner_margin(Margin::same(8))
                .corner_radius(CornerRadius::ZERO)
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.spacing_mut().item_spacing = vec2(0.0, 6.0);

                    // Top HUD strip with sunken bevel
                    let hud_frame = egui::Frame::new()
                        .fill(palette.panel_bg)
                        .inner_margin(Margin::symmetric(6, 5))
                        .corner_radius(CornerRadius::ZERO)
                        .show(ui, |ui| {
                            let (hud_rect, _) =
                                ui.allocate_exact_size(vec2((inner_w - 12.0).max(168.0), 34.0), Sense::hover());

                            let led_w = 56.0_f32.min((hud_rect.width() - 44.0) * 0.5).max(44.0);
                            let led_h = 30.0_f32;
                            let left_led = Rect::from_min_size(
                                pos2(hud_rect.left() + 2.0, hud_rect.center().y - led_h * 0.5),
                                vec2(led_w, led_h),
                            );
                            let right_led = Rect::from_min_size(
                                pos2(hud_rect.right() - led_w - 2.0, hud_rect.center().y - led_h * 0.5),
                                vec2(led_w, led_h),
                            );
                            let smiley_size = 32.0_f32;
                            let smiley_rect = Rect::from_center_size(
                                hud_rect.center(),
                                vec2(smiley_size, smiley_size),
                            );

                            let painter = ui.painter();
                            draw_led_display(painter, left_led, this.engine.remaining_mines(), &palette);
                            draw_led_display(
                                painter,
                                right_led,
                                this.engine.elapsed_seconds() as i32,
                                &palette,
                            );

                            // Smiley reset button interaction
                            let smiley_resp = if modal_open {
                                ui.interact(smiley_rect, ui.id().with("smiley"), Sense::hover())
                            } else {
                                ui.interact(smiley_rect, ui.id().with("smiley"), Sense::click())
                            };
                            this.smiley_pressed = !modal_open && smiley_resp.is_pointer_button_down_on();

                            let holding_tile = !modal_open
                                && (this.input.left_down || this.input.middle_down || this.input.chord_active)
                                && this.input.hovered_cell.is_some();
                            let mood = this.engine.smiley_mood(holding_tile);
                            draw_smiley_button(painter, smiley_rect, mood, this.smiley_pressed, &palette);

                            if !modal_open && smiley_resp.clicked() {
                                this.start_new_game();
                            }
                            if smiley_resp.hovered() {
                                smiley_resp.on_hover_text("New Game (F2)");
                            }
                        });
                    draw_bevel_rect(ui.painter(), hud_frame.response.rect, false, &palette);

                    // Board container centered horizontally if HUD minimum width > board width
                    let pad_x = ((inner_w - board_w) * 0.5).max(0.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        if pad_x > 0.0 {
                            ui.add_space(pad_x);
                        }
                        let board_frame = egui::Frame::new()
                            .fill(palette.panel_bg)
                            .inner_margin(Margin::same(2))
                            .corner_radius(CornerRadius::ZERO)
                            .show(ui, |ui| {
                                this.render_board(ui, tile_size, modal_open, &palette);
                            });
                        draw_bevel_rect(ui.painter(), board_frame.response.rect, false, &palette);
                    });
                });
            draw_bevel_rect(ui.painter(), cabinet_frame.response.rect, true, &palette);
        };

        ui.allocate_ui_with_layout(
            vec2(avail_w, avail_h),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_min_size(vec2(avail_w, avail_h));
                ui.set_max_size(vec2(avail_w, avail_h));
                if needs_scroll {
                    egui::ScrollArea::both()
                        .max_width(avail_w)
                        .max_height(avail_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.add_space(6.0);
                                draw_cabinet(self, ui);
                                ui.add_space(6.0);
                            });
                        });
                } else {
                    let top_pad = ((avail_h - cabinet_h) * 0.5).max(4.0);
                    ui.vertical_centered(|ui| {
                        ui.add_space(top_pad);
                        draw_cabinet(self, ui);
                    });
                }
            },
        );
    }

    fn render_board(
        &mut self,
        ui: &mut Ui,
        tile_size: f32,
        modal_open: bool,
        palette: &octoking_ui::RetroPalette,
    ) {
        let cols = self.engine.config.width;
        let rows = self.engine.config.height;
        let board_size = vec2(cols as f32 * tile_size, rows as f32 * tile_size);
        let (board_rect, board_resp) = ui.allocate_exact_size(board_size, Sense::click_and_drag());

        let cell_at = |pos: egui::Pos2| -> Option<(usize, usize)> {
            if !board_rect.contains(pos) {
                return None;
            }
            let cx = ((pos.x - board_rect.left()) / tile_size).floor() as isize;
            let cy = ((pos.y - board_rect.top()) / tile_size).floor() as isize;
            if cx >= 0 && cy >= 0 && (cx as usize) < cols && (cy as usize) < rows {
                Some((cx as usize, cy as usize))
            } else {
                None
            }
        };

        if modal_open {
            self.input.clear();
        } else {
            let (
                pointer_pos,
                primary_pressed,
                primary_released,
                primary_down,
                secondary_pressed,
                secondary_released,
                secondary_down,
                middle_pressed,
                middle_released,
                middle_down,
            ) = ui.input(|i| {
                (
                    i.pointer.interact_pos().or_else(|| i.pointer.hover_pos()),
                    i.pointer.primary_pressed(),
                    i.pointer.primary_released(),
                    i.pointer.primary_down(),
                    i.pointer.secondary_pressed(),
                    i.pointer.secondary_released(),
                    i.pointer.secondary_down(),
                    i.pointer.button_pressed(egui::PointerButton::Middle),
                    i.pointer.button_released(egui::PointerButton::Middle),
                    i.pointer.middle_down(),
                )
            });

            let hovered = pointer_pos.and_then(cell_at);
            self.input.hovered_cell = hovered;

            let pointer_over_board = board_resp.contains_pointer() && hovered.is_some();

            // Handle presses
            if primary_pressed && pointer_over_board {
                self.input.left_down = true;
                if self.input.right_down {
                    self.input.chord_active = true;
                    self.input.suppress_left_release = true;
                }
            }
            if secondary_pressed && pointer_over_board {
                self.input.right_down = true;
                if self.input.left_down {
                    self.input.chord_active = true;
                    self.input.suppress_left_release = true;
                } else if let Some((x, y)) = hovered {
                    // Instant snappy flag toggling on standalone right-press.
                    self.engine.toggle_mark(x, y, self.prefs.marks_enabled);
                }
            }
            if middle_pressed && pointer_over_board {
                self.input.middle_down = true;
                self.input.chord_active = true;
            }

            // Track chord completion on release
            if self.input.chord_active
                && ((middle_released && self.input.middle_down)
                    || (primary_released && self.input.left_down)
                    || (secondary_released && self.input.right_down))
            {
                if let Some((x, y)) = hovered {
                    let res = self.engine.chord(x, y);
                    self.handle_reveal_outcome(res);
                }
                self.input.chord_active = false;
                self.input.suppress_left_release = true;
            }

            // Standalone left release reveals tile (or chords an already-revealed satisfied number).
            if primary_released && self.input.left_down && !self.input.suppress_left_release {
                if let Some((x, y)) = hovered {
                    let cell = self.engine.cell(x, y);
                    let res = if cell.revealed && cell.adjacent_mines > 0 {
                        self.engine.chord(x, y)
                    } else {
                        self.engine.reveal(x, y)
                    };
                    self.handle_reveal_outcome(res);
                }
            }

            if primary_released || !primary_down {
                self.input.left_down = false;
            }
            if secondary_released || !secondary_down {
                self.input.right_down = false;
            }
            if middle_released || !middle_down {
                self.input.middle_down = false;
            }
            self.input.reset_if_all_released();
        }

        // Compute pulse animation for hint highlight.
        let hint_pulse = if let Some(started) = self.engine.hint_set_at {
            let t = started.elapsed().as_secs_f32();
            (t * 5.0).sin() * 0.5 + 0.5
        } else {
            0.0
        };

        let is_game_over_lost = self.engine.status == GameStatus::Lost;
        let is_active_play = matches!(self.engine.status, GameStatus::Ready | GameStatus::Playing);
        let painter = ui.painter_at(board_rect);

        let chord_preview_center = if is_active_play
            && !modal_open
            && (self.input.chord_active || self.input.middle_down)
        {
            self.input.hovered_cell
        } else {
            None
        };

        let single_press_cell = if is_active_play
            && !modal_open
            && self.input.left_down
            && !self.input.chord_active
            && !self.input.suppress_left_release
        {
            self.input.hovered_cell
        } else {
            None
        };

        for y in 0..rows {
            for x in 0..cols {
                let rect = Rect::from_min_size(
                    pos2(
                        board_rect.left() + x as f32 * tile_size,
                        board_rect.top() + y as f32 * tile_size,
                    ),
                    vec2(tile_size, tile_size),
                );
                let cell = self.engine.cell(x, y);

                if cell.revealed {
                    draw_revealed_tile_bg(&painter, rect, cell.exploded, palette);
                    if cell.is_mine {
                        draw_mine(&painter, rect);
                    } else if cell.adjacent_mines > 0 {
                        draw_number(&painter, rect, cell.adjacent_mines, palette);
                    }
                } else {
                    let wrong_flag = is_game_over_lost && cell.mark == CellMark::Flag && !cell.is_mine;
                    if wrong_flag {
                        draw_revealed_tile_bg(&painter, rect, false, palette);
                        draw_wrong_flag(&painter, rect);
                    } else {
                        let depressed = cell.mark != CellMark::Flag
                            && (single_press_cell == Some((x, y))
                                || chord_preview_center.is_some_and(|(cx, cy)| {
                                    x.abs_diff(cx) <= 1 && y.abs_diff(cy) <= 1
                                }));
                        draw_unrevealed_tile(&painter, rect, depressed, palette);
                        match cell.mark {
                            CellMark::None => {}
                            CellMark::Flag => draw_flag(&painter, rect),
                            CellMark::Question => draw_question_mark(&painter, rect, palette),
                        }
                    }
                }

                if self.engine.hint_cell == Some((x, y)) && !cell.revealed {
                    draw_hint_highlight(&painter, rect, hint_pulse);
                }
            }
        }
    }

    fn render_status_bar(&self, ui: &mut Ui) {
        let diff_label = format!(
            "{} {}x{}",
            self.engine.preset.label(),
            self.engine.config.width,
            self.engine.config.height
        );
        let mines_label = format!("Mines: {}", self.engine.remaining_mines());
        classic_status_bar(ui, |ui| {
            classic_status_pane(ui, &diff_label, 118.0);
            classic_status_pane(ui, &mines_label, 74.0);
            let remaining = (ui.available_width() - 4.0).max(80.0);
            classic_status_pane(ui, &self.engine.status_message, remaining);
        });
    }

    fn render_modals(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        let egui_ctx = ui.ctx().clone();
        let palette = active_palette(&egui_ctx);

        // Custom Board modal
        if self.show_custom_modal {
            let mut open = self.show_custom_modal;
            let mut apply = false;
            let mut cancel = false;

            egui::Window::new("Custom Field")
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(&egui_ctx, |ui| {
                    ui.set_min_width(240.0);
                    egui::Grid::new("custom_minesweeper_grid")
                        .num_columns(2)
                        .spacing([12.0, 8.0])
                        .show(ui, |ui| {
                            ui.label(format!("Width ({MIN_WIDTH}..={MAX_WIDTH}):"));
                            ui.add(
                                egui::DragValue::new(&mut self.custom_w_input)
                                    .range(MIN_WIDTH as i32..=MAX_WIDTH as i32),
                            );
                            ui.end_row();

                            ui.label(format!("Height ({MIN_HEIGHT}..={MAX_HEIGHT}):"));
                            ui.add(
                                egui::DragValue::new(&mut self.custom_h_input)
                                    .range(MIN_HEIGHT as i32..=MAX_HEIGHT as i32),
                            );
                            ui.end_row();

                            let w_clamped = (self.custom_w_input as usize).clamp(MIN_WIDTH, MAX_WIDTH);
                            let h_clamped = (self.custom_h_input as usize).clamp(MIN_HEIGHT, MAX_HEIGHT);
                            let max_m = BoardConfig::max_mines(w_clamped, h_clamped);
                            self.custom_m_input = self.custom_m_input.clamp(MIN_MINES as i32, max_m as i32);

                            ui.label(format!("Mines ({MIN_MINES}..={max_m}):"));
                            ui.add(
                                egui::DragValue::new(&mut self.custom_m_input)
                                    .range(MIN_MINES as i32..=max_m as i32),
                            );
                            ui.end_row();
                        });

                    ui.add_space(6.0);
                    bevel_frame_sunken(ui, |ui| {
                        let cfg = BoardConfig::clamped(
                            self.custom_w_input.max(0) as usize,
                            self.custom_h_input.max(0) as usize,
                            self.custom_m_input.max(0) as usize,
                        );
                        let density = (cfg.mines as f32 / cfg.total_cells() as f32) * 100.0;
                        ui.label(
                            RichText::new(format!(
                                "{} cells  |  {density:.1}% mines",
                                cfg.total_cells()
                            ))
                            .small()
                            .color(palette.text_muted),
                        );
                    });

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if classic_button(ui, "OK").clicked() {
                            apply = true;
                        }
                        if classic_button(ui, "Cancel").clicked() {
                            cancel = true;
                        }
                    });
                });

            self.show_custom_modal = open;
            if apply {
                let cfg = BoardConfig::clamped(
                    self.custom_w_input.max(0) as usize,
                    self.custom_h_input.max(0) as usize,
                    self.custom_m_input.max(0) as usize,
                );
                self.prefs.custom_width = cfg.width;
                self.prefs.custom_height = cfg.height;
                self.prefs.custom_mines = cfg.mines;
                self.prefs.last_difficulty = DifficultyPreset::Custom;
                self.engine = GameEngine::new(DifficultyPreset::Custom, cfg);
                self.input.clear();
                save_prefs(ctx, &self.prefs);
                self.show_custom_modal = false;
            } else if cancel {
                self.show_custom_modal = false;
            }
        }

        // Best Times modal
        if self.show_best_times_modal {
            let mut open = self.show_best_times_modal;
            let mut close = false;
            let mut reset = false;

            egui::Window::new("Best Times")
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(&egui_ctx, |ui| {
                    ui.set_min_width(270.0);
                    bevel_frame_sunken(ui, |ui| {
                        ui.set_min_width(254.0);
                        egui::Grid::new("best_times_grid")
                            .num_columns(3)
                            .spacing([16.0, 6.0])
                            .striped(true)
                            .show(ui, |ui| {
                                ui.label(RichText::new("Level").strong());
                                ui.label(RichText::new("Time").strong());
                                ui.label(RichText::new("Player").strong());
                                ui.end_row();

                                for preset in [
                                    DifficultyPreset::Beginner,
                                    DifficultyPreset::Intermediate,
                                    DifficultyPreset::Expert,
                                ] {
                                    ui.label(preset.label());
                                    if let Some(score) = self.prefs.best_times.get(preset) {
                                        ui.label(format!("{} s", score.seconds));
                                        ui.label(&score.name);
                                    } else {
                                        ui.label("---");
                                        ui.label("Anonymous");
                                    }
                                    ui.end_row();
                                }
                            });
                    });

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if classic_button(ui, "Reset Scores").clicked() {
                            reset = true;
                        }
                        if classic_button(ui, "OK").clicked() {
                            close = true;
                        }
                    });
                });

            self.show_best_times_modal = open;
            if reset {
                self.prefs.best_times.reset();
                save_prefs(ctx, &self.prefs);
            }
            if close {
                self.show_best_times_modal = false;
            }
        }

        // New Best Time Victory modal
        if self.show_new_best_modal {
            let mut open = self.show_new_best_modal;
            let mut save = false;

            egui::Window::new("New Best Time!")
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(&egui_ctx, |ui| {
                    ui.set_min_width(260.0);
                    ui.with_layout(Layout::top_down(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "You set the fastest {} time!",
                                self.new_best_preset.label()
                            ))
                            .strong(),
                        );
                        ui.label(format!("Completed in {} seconds.", self.new_best_seconds));
                    });
                    ui.add_space(6.0);
                    ui.label("Please enter your name:");
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut self.new_best_name)
                            .desired_width(240.0)
                            .char_limit(24),
                    );
                    if self.new_best_focus_requested {
                        edit.request_focus();
                        self.new_best_focus_requested = false;
                    }
                    if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        save = true;
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if classic_button(ui, "OK").clicked() {
                            save = true;
                        }
                    });
                });

            if save || (!open && self.show_new_best_modal) {
                self.prefs.best_times.record(
                    self.new_best_preset,
                    self.new_best_seconds,
                    self.new_best_name.clone(),
                );
                save_prefs(ctx, &self.prefs);
                self.show_new_best_modal = false;
            }
        }

        // How to Play modal
        if self.show_how_to_play {
            let mut open = self.show_how_to_play;
            let mut close = false;

            egui::Window::new("How to Play OctoKing Minesweeper")
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(&egui_ctx, |ui| {
                    ui.set_min_width(300.0);
                    bevel_frame_sunken(ui, |ui| {
                        ui.label(RichText::new("Goal").strong());
                        ui.label("Reveal every safe tile without hitting a hidden mine. Your first click is always safe!");
                        ui.add_space(6.0);
                        ui.label(RichText::new("Controls").strong());
                        ui.label("- Left-click: Reveal a tile.");
                        ui.label("- Right-click: Toggle Flag -> ? -> Clear.");
                        ui.label("- Chord: Middle-click, Left+Right click, or click a satisfied revealed number to open all unflagged neighbors.");
                        ui.add_space(6.0);
                        ui.label(RichText::new("Shortcuts").strong());
                        ui.label("- F2: Start a new game.");
                        ui.label("- H: Highlight a safe tile (press H again to reveal it).");
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if classic_button(ui, "OK").clicked() {
                            close = true;
                        }
                    });
                });

            self.show_how_to_play = open && !close;
        }
    }
}

impl OctoModule for MinesweeperModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "minesweeper",
            name: "OctoKing Minesweeper",
            description: "Classic mine-sweeping logic game with custom boards and best times.",
            category: ModuleCategory::Games,
            icon: IconId::Minesweeper,
            default_size: [520.0, 560.0],
            supported_extensions: &[],
        }
    }

    fn on_init(&mut self, ctx: &mut ServiceContext) {
        self.ensure_prefs_loaded(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        self.ensure_prefs_loaded(ctx);

        // Keyboard shortcuts when no modal is capturing focus
        if !self.any_modal_open() {
            let (f2, h) = ui.input(|i| (i.key_pressed(Key::F2), i.key_pressed(Key::H)));
            if f2 {
                self.start_new_game();
            } else if h && !ui.ctx().wants_keyboard_input() {
                self.trigger_hint();
            }
        }

        // Smooth repaint while timer is ticking or hint glow is pulsing
        if self.engine.status == GameStatus::Playing {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        } else if self.engine.hint_cell.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }

        let palette = active_palette(ui.ctx());
        egui::Frame::new()
            .fill(palette.panel_bg)
            .inner_margin(Margin::ZERO)
            .corner_radius(CornerRadius::ZERO)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                self.render_menu_bar(ui, ctx);
                self.render_game_area(ui);
                self.render_status_bar(ui);
            });

        self.render_modals(ui, ctx);
    }
}
