mod cards;
mod engine;

use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Key, LayerId, Order, PointerButton, Pos2,
    Rect, Sense, Stroke, StrokeKind, Ui, Vec2,
};
use octoking_core::{
    IconId, ModuleCategory, ModuleCommand, ModuleMeta, OctoModule, ServiceContext,
};
use octoking_ui::theme::active_palette;
use octoking_ui::widgets::{
    classic_button, classic_menu_bar, classic_status_bar, classic_status_pane,
};

use cards::{
    draw_card_back, draw_card_face, draw_empty_foundation, draw_empty_stock, draw_empty_tableau,
    draw_felt_background, HIGHLIGHT_HINT, HIGHLIGHT_SELECT, HIGHLIGHT_TARGET,
};
use engine::{
    random_deal_number, Card, CardBack, MoveHint, PileLoc, ScoringMode, SolitaireGame,
    SolitairePrefs, Suit, MAX_DEAL_NUMBER, MIN_DEAL_NUMBER,
};

const PREFS_KEY: &str = "solitaire_prefs";
const CARD_ASPECT: f32 = 1.40;
const DRAG_THRESHOLD_PX: f32 = 5.0;
const MAX_CASCADE_TRAILS: usize = 1200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CardSelection {
    from: PileLoc,
    card_idx: usize,
}

#[derive(Debug, Clone)]
struct DragState {
    from: PileLoc,
    card_idx: usize,
    press_pos: Pos2,
    grab_offset: Vec2,
    active: bool,
}

#[derive(Debug, Clone)]
struct FlyingCard {
    card: Card,
    start: Pos2,
    end: Pos2,
    progress: f32,
    duration: f32,
    size: Vec2,
}

#[derive(Debug, Clone)]
struct BouncingCard {
    card: Card,
    pos: Pos2,
    vel: Vec2,
    size: Vec2,
}

#[derive(Debug, Clone)]
struct VictoryCascade {
    next_rank: u8, // 13 down to 1
    next_suit_idx: usize,
    spawn_timer: f32,
    active_cards: Vec<BouncingCard>,
    trails: Vec<(Pos2, Vec2, Card)>,
    skipped: bool,
    elapsed: f32,
}

impl VictoryCascade {
    fn new() -> Self {
        Self {
            next_rank: 13,
            next_suit_idx: 0,
            spawn_timer: 0.0,
            active_cards: Vec::new(),
            trails: Vec::with_capacity(MAX_CASCADE_TRAILS),
            skipped: false,
            elapsed: 0.0,
        }
    }

    fn finished_spawning(&self) -> bool {
        self.next_rank == 0
    }

    fn update(&mut self, dt: f32, layout: &BoardLayout, board_rect: Rect) {
        if self.skipped {
            return;
        }
        let dt = dt.min(0.05);
        self.elapsed += dt;
        self.spawn_timer -= dt;

        // Spawn next card from foundation in reverse rank order (K -> A).
        if !self.finished_spawning() && self.spawn_timer <= 0.0 {
            let suit = Suit::from_foundation_index(self.next_suit_idx);
            let f_rect = layout.foundations[self.next_suit_idx];
            let seed = (self.next_rank as u64) * 31 + (self.next_suit_idx as u64) * 17;
            let dir = if seed.is_multiple_of(2) { -1.0 } else { 1.0 };
            let speed_x = dir * (130.0 + ((seed * 47) % 190) as f32);
            let speed_y = -(40.0 + ((seed * 29) % 180) as f32);

            self.active_cards.push(BouncingCard {
                card: Card::new(suit, self.next_rank, true),
                pos: f_rect.min,
                vel: vec2(speed_x, speed_y),
                size: layout.card_size(),
            });

            self.next_suit_idx += 1;
            if self.next_suit_idx >= 4 {
                self.next_suit_idx = 0;
                self.next_rank = self.next_rank.saturating_sub(1);
            }
            self.spawn_timer = 0.22;
        }

        // Physics step with floor bounce & stamp trail.
        let gravity = 1150.0_f32;
        let floor_y = board_rect.bottom();
        let mut keep = Vec::with_capacity(self.active_cards.len());
        for mut b in self.active_cards.drain(..) {
            // Leave a crisp classic trail stamp.
            if self.trails.len() >= MAX_CASCADE_TRAILS {
                self.trails.remove(0);
            }
            self.trails.push((b.pos, b.size, b.card));

            b.vel.y += gravity * dt;
            b.pos += b.vel * dt;

            if b.pos.y + b.size.y >= floor_y {
                b.pos.y = floor_y - b.size.y;
                b.vel.y = -b.vel.y.abs() * 0.78;
                if b.vel.y.abs() < 45.0 {
                    b.vel.y = -110.0;
                }
            }

            // Cull once it exits horizontally.
            if b.pos.x + b.size.x >= board_rect.left() - 20.0
                && b.pos.x <= board_rect.right() + 20.0
            {
                keep.push(b);
            }
        }
        self.active_cards = keep;
    }
}

#[derive(Debug, Clone)]
struct BoardLayout {
    board_rect: Rect,
    card_w: f32,
    card_h: f32,
    gap: f32,
    stock: Rect,
    waste_base: Pos2,
    waste_fan_dx: f32,
    foundations: [Rect; 4],
    tableau_tops: [Pos2; 7],
    base_face_down_dy: f32,
    base_face_up_dy: f32,
}

impl BoardLayout {
    fn card_size(&self) -> Vec2 {
        vec2(self.card_w, self.card_h)
    }

    fn compute(board_rect: Rect) -> Self {
        let pad_x = (board_rect.width() * 0.025).clamp(10.0, 28.0);
        let pad_y = (board_rect.height() * 0.028).clamp(10.0, 24.0);
        let usable_w = (board_rect.width() - pad_x * 2.0).max(200.0);
        let usable_h = (board_rect.height() - pad_y * 2.0).max(180.0);

        // 7 columns + 6 gaps.
        let gap_ratio = 0.16_f32;
        let max_card_w_by_w = usable_w / (7.0 + 6.0 * gap_ratio);
        // Reserve room for top row + gap + ~2.6 card heights for tableau cascades.
        let max_card_w_by_h = usable_h / (CARD_ASPECT * 3.15);
        let card_w = max_card_w_by_w.min(max_card_w_by_h).clamp(44.0, 128.0);
        let card_h = card_w * CARD_ASPECT;
        let gap = (card_w * gap_ratio).clamp(6.0, 20.0);

        let total_w = 7.0 * card_w + 6.0 * gap;
        let start_x = board_rect.left() + (board_rect.width() - total_w) * 0.5;
        let top_y = board_rect.top() + pad_y;
        let row_gap = (card_h * 0.18).clamp(12.0, 28.0);
        let tableau_y = top_y + card_h + row_gap;

        let col_x = |c: usize| start_x + c as f32 * (card_w + gap);

        let stock = Rect::from_min_size(pos2(col_x(0), top_y), vec2(card_w, card_h));
        let waste_base = pos2(col_x(1), top_y);
        let waste_fan_dx = (card_w * 0.28).clamp(14.0, 34.0);

        let foundations = [
            Rect::from_min_size(pos2(col_x(3), top_y), vec2(card_w, card_h)),
            Rect::from_min_size(pos2(col_x(4), top_y), vec2(card_w, card_h)),
            Rect::from_min_size(pos2(col_x(5), top_y), vec2(card_w, card_h)),
            Rect::from_min_size(pos2(col_x(6), top_y), vec2(card_w, card_h)),
        ];

        let tableau_tops = [
            pos2(col_x(0), tableau_y),
            pos2(col_x(1), tableau_y),
            pos2(col_x(2), tableau_y),
            pos2(col_x(3), tableau_y),
            pos2(col_x(4), tableau_y),
            pos2(col_x(5), tableau_y),
            pos2(col_x(6), tableau_y),
        ];

        let base_face_down_dy = (card_h * 0.125).clamp(8.0, 16.0);
        let base_face_up_dy = (card_h * 0.235).clamp(17.0, 32.0);

        Self {
            board_rect,
            card_w,
            card_h,
            gap,
            stock,
            waste_base,
            waste_fan_dx,
            foundations,
            tableau_tops,
            base_face_down_dy,
            base_face_up_dy,
        }
    }

    fn waste_card_rects(&self, waste: &[Card], draw_three: bool) -> Vec<(usize, Rect)> {
        if waste.is_empty() {
            return Vec::new();
        }
        let show = if draw_three { 3.min(waste.len()) } else { 1 };
        let start = waste.len() - show;
        let mut out = Vec::with_capacity(show);
        for (offset, idx) in (start..waste.len()).enumerate() {
            let x = self.waste_base.x + offset as f32 * self.waste_fan_dx;
            out.push((
                idx,
                Rect::from_min_size(pos2(x, self.waste_base.y), self.card_size()),
            ));
        }
        out
    }

    fn tableau_card_rects(&self, col: usize, pile: &[Card]) -> Vec<Rect> {
        let mut rects = Vec::with_capacity(pile.len());
        if pile.is_empty() {
            return rects;
        }
        let origin = self.tableau_tops[col];
        let max_bottom = self.board_rect.bottom() - 10.0;
        let available_stack_h = (max_bottom - origin.y - self.card_h).max(20.0);

        let down_count = pile[..pile.len() - 1].iter().filter(|c| !c.face_up).count() as f32;
        let up_count = pile[..pile.len() - 1].iter().filter(|c| c.face_up).count() as f32;
        let natural_h = down_count * self.base_face_down_dy + up_count * self.base_face_up_dy;
        let scale = if natural_h > available_stack_h && natural_h > 0.0 {
            (available_stack_h / natural_h).clamp(0.42, 1.0)
        } else {
            1.0
        };

        let mut y = origin.y;
        for (i, card) in pile.iter().enumerate() {
            rects.push(Rect::from_min_size(pos2(origin.x, y), self.card_size()));
            if i + 1 < pile.len() {
                y += if card.face_up {
                    self.base_face_up_dy * scale
                } else {
                    self.base_face_down_dy * scale
                };
            }
        }
        rects
    }

    fn tableau_slot_rect(&self, col: usize) -> Rect {
        Rect::from_min_size(self.tableau_tops[col], self.card_size())
    }

    fn tableau_drop_zone(&self, col: usize, pile: &[Card]) -> Rect {
        let top = self.tableau_tops[col];
        let bottom = if let Some(last) = self.tableau_card_rects(col, pile).last() {
            last.bottom().max(self.board_rect.bottom() - 12.0)
        } else {
            (top.y + self.card_h * 1.4).max(self.board_rect.bottom() - 12.0)
        };
        Rect::from_min_max(
            pos2(top.x - self.gap * 0.45, top.y - 6.0),
            pos2(top.x + self.card_w + self.gap * 0.45, bottom),
        )
    }

    fn card_pos_for(&self, game: &SolitaireGame, loc: PileLoc, idx: usize) -> Pos2 {
        match loc {
            PileLoc::Stock => self.stock.min,
            PileLoc::Waste => self
                .waste_card_rects(&game.waste, game.draw_three)
                .into_iter()
                .find(|(i, _)| *i == idx)
                .map(|(_, r)| r.min)
                .unwrap_or(self.waste_base),
            PileLoc::Foundation(f) => self.foundations[f.min(3)].min,
            PileLoc::Tableau(col) => {
                let rects = self.tableau_card_rects(col.min(6), &game.tableau[col.min(6)]);
                rects
                    .get(idx)
                    .map(|r| r.min)
                    .unwrap_or(self.tableau_tops[col.min(6)])
            }
        }
    }
}

pub struct SolitaireModule {
    prefs: SolitairePrefs,
    prefs_loaded: bool,
    game: SolitaireGame,
    deal_salt: u64,
    selection: Option<CardSelection>,
    drag: Option<DragState>,
    hint: Option<(MoveHint, f32)>,
    flying: Vec<FlyingCard>,
    auto_completing: bool,
    auto_complete_timer: f32,
    auto_complete_draws: usize,
    cascade: Option<VictoryCascade>,
    status_msg: String,
    // Dialog flags
    show_deck_dialog: bool,
    show_deal_dialog: bool,
    deal_input: String,
    deal_error: Option<String>,
    show_stats_dialog: bool,
    show_help_dialog: bool,
    last_layout: Option<BoardLayout>,
}

impl Default for SolitaireModule {
    fn default() -> Self {
        Self::new()
    }
}

impl SolitaireModule {
    pub fn new() -> Self {
        let prefs = SolitairePrefs::default();
        let deal = random_deal_number(1);
        let game = SolitaireGame::new_deal(deal, &prefs);
        Self {
            prefs,
            prefs_loaded: false,
            game,
            deal_salt: 2,
            selection: None,
            drag: None,
            hint: None,
            flying: Vec::new(),
            auto_completing: false,
            auto_complete_timer: 0.0,
            auto_complete_draws: 0,
            cascade: None,
            status_msg: "Click or drag cards. Double-click or right-click sends to Foundation."
                .to_string(),
            show_deck_dialog: false,
            show_deal_dialog: false,
            deal_input: deal.to_string(),
            deal_error: None,
            show_stats_dialog: false,
            show_help_dialog: false,
            last_layout: None,
        }
    }

    fn ensure_prefs_loaded(&mut self, ctx: &mut ServiceContext) {
        if !self.prefs_loaded {
            self.prefs_loaded = true;
            if let Some(loaded) = ctx.settings.get_module_pref::<SolitairePrefs>(PREFS_KEY) {
                self.prefs = loaded;
                let deal = self.game.deal_number;
                self.game = SolitaireGame::new_deal(deal, &self.prefs);
            }
        }
    }

    fn save_prefs(&self, ctx: &mut ServiceContext) {
        let _ = ctx.settings.set_module_pref(PREFS_KEY, &self.prefs);
        let _ = ctx.settings.save();
    }

    fn start_new_deal(&mut self, deal_number: u64) {
        let deal = deal_number.clamp(MIN_DEAL_NUMBER, MAX_DEAL_NUMBER);
        self.game = SolitaireGame::new_deal(deal, &self.prefs);
        self.selection = None;
        self.drag = None;
        self.hint = None;
        self.flying.clear();
        self.auto_completing = false;
        self.auto_complete_timer = 0.0;
        self.auto_complete_draws = 0;
        self.cascade = None;
        self.deal_input = deal.to_string();
        self.status_msg = format!("New Deal #{deal}. Good luck!");
    }

    fn start_random_deal(&mut self) {
        self.deal_salt = self.deal_salt.wrapping_add(1);
        let deal = random_deal_number(self.deal_salt);
        self.start_new_deal(deal);
    }

    fn mark_game_started_if_needed(&mut self, ctx: &mut ServiceContext) {
        if self.game.started && !self.game.counted_as_played {
            self.game.counted_as_played = true;
            self.prefs.games_played = self.prefs.games_played.saturating_add(1);
            if self.prefs.vegas_mode && self.prefs.vegas_cumulative {
                self.prefs.vegas_bankroll -= 52;
            }
            self.save_prefs(ctx);
        }
    }

    fn handle_win_if_needed(&mut self, ctx: &mut ServiceContext) {
        if self.game.won && self.cascade.is_none() {
            self.auto_completing = false;
            self.selection = None;
            self.drag = None;
            self.hint = None;
            self.prefs.games_won = self.prefs.games_won.saturating_add(1);
            self.prefs.current_streak = self.prefs.current_streak.saturating_add(1);
            if self.prefs.current_streak > self.prefs.best_streak {
                self.prefs.best_streak = self.prefs.current_streak;
            }
            if self.game.scoring_mode == ScoringMode::Standard
                && self.game.score > self.prefs.best_score
            {
                self.prefs.best_score = self.game.score;
            }
            if self.game.scoring_mode == ScoringMode::Vegas && self.prefs.vegas_cumulative {
                self.prefs.vegas_bankroll = self.game.score;
            }
            self.save_prefs(ctx);
            self.cascade = Some(VictoryCascade::new());
            self.status_msg = format!(
                "You won Deal #{} in {} moves! Click or press any key to skip cascade.",
                self.game.deal_number, self.game.moves
            );
        }
    }

    fn record_move_outcome(&mut self, from: PileLoc, card_idx: usize, to: PileLoc, ctx: &mut ServiceContext) {
        let was_started = self.game.started;
        if let Some(flipped) = self.game.execute_move(from, card_idx, to) {
            self.selection = None;
            self.hint = None;
            if !was_started {
                self.mark_game_started_if_needed(ctx);
            }
            if self.game.scoring_mode == ScoringMode::Vegas && self.prefs.vegas_cumulative {
                match (from, to) {
                    (_, PileLoc::Foundation(_)) => self.prefs.vegas_bankroll += 5,
                    (PileLoc::Foundation(_), _) => self.prefs.vegas_bankroll -= 5,
                    _ => {}
                }
            }
            if flipped {
                self.status_msg = "Flipped a face-down card (+5).".to_string();
            } else if matches!(to, PileLoc::Foundation(_)) {
                self.status_msg = if self.game.scoring_mode == ScoringMode::Vegas {
                    "Sent card to Foundation (+$5).".to_string()
                } else {
                    "Sent card to Foundation (+10).".to_string()
                };
            } else {
                self.status_msg = "Move complete.".to_string();
            }
            self.handle_win_if_needed(ctx);
        }
    }

    fn try_auto_send(&mut self, from: PileLoc, card_idx: usize, layout: &BoardLayout, ctx: &mut ServiceContext) -> bool {
        let card = match from {
            PileLoc::Waste => self.game.waste.get(card_idx).copied(),
            PileLoc::Tableau(c) => self.game.tableau[c].get(card_idx).copied(),
            _ => None,
        };
        let Some(card) = card else {
            return false;
        };
        let start_pos = layout.card_pos_for(&self.game, from, card_idx);
        let was_started = self.game.started;
        if let Some(found_idx) = self.game.auto_send_to_foundation(from, card_idx) {
            let end_pos = layout.foundations[found_idx].min;
            self.flying.push(FlyingCard {
                card,
                start: start_pos,
                end: end_pos,
                progress: 0.0,
                duration: 0.14,
                size: layout.card_size(),
            });
            self.selection = None;
            self.hint = None;
            if !was_started {
                self.mark_game_started_if_needed(ctx);
            }
            if self.game.scoring_mode == ScoringMode::Vegas && self.prefs.vegas_cumulative {
                self.prefs.vegas_bankroll += 5;
            }
            self.status_msg = format!("{} sent to Foundation.", card.short_name());
            self.handle_win_if_needed(ctx);
            true
        } else {
            false
        }
    }

    fn draw_stock_action(&mut self, ctx: &mut ServiceContext) {
        self.selection = None;
        self.hint = None;
        let was_started = self.game.started;
        if self.game.draw_from_stock() {
            if !was_started {
                self.mark_game_started_if_needed(ctx);
            }
            if self.game.waste.is_empty() {
                self.status_msg = "Recycled waste pile into stock.".to_string();
            } else if self.game.draw_three {
                self.status_msg = "Drew up to 3 cards.".to_string();
            } else {
                self.status_msg = "Drew 1 card.".to_string();
            }
        } else if self.game.scoring_mode == ScoringMode::Vegas {
            self.status_msg = "No more stock recycles allowed in Vegas mode.".to_string();
        } else {
            self.status_msg = "Stock and waste are empty.".to_string();
        }
    }

    fn trigger_hint(&mut self) {
        if self.game.won {
            return;
        }
        if let Some(h) = self.game.find_hint() {
            self.status_msg = format!("Hint: {}", h.description);
            self.hint = Some((h, 0.0));
        } else {
            self.status_msg = "No legal moves found. Try Undo or New Deal.".to_string();
            self.hint = None;
        }
    }

    fn trigger_undo(&mut self) {
        self.auto_completing = false;
        self.selection = None;
        self.drag = None;
        self.hint = None;
        if self.game.undo() {
            self.status_msg = "Undid last move.".to_string();
        } else {
            self.status_msg = "Nothing to undo.".to_string();
        }
    }

    fn trigger_auto_complete(&mut self) {
        if self.game.can_auto_complete() {
            self.auto_completing = true;
            self.auto_complete_timer = 0.0;
            self.auto_complete_draws = 0;
            self.selection = None;
            self.drag = None;
            self.hint = None;
            self.status_msg = "Auto-completing game...".to_string();
        }
    }

    fn update_auto_complete(&mut self, dt: f32, layout: &BoardLayout, ctx: &mut ServiceContext) {
        if !self.auto_completing {
            return;
        }
        if self.game.won {
            self.auto_completing = false;
            return;
        }
        self.auto_complete_timer -= dt;
        if self.auto_complete_timer > 0.0 {
            return;
        }
        self.auto_complete_timer = 0.09;

        if let Some((from, idx, card, f_idx)) = self.game.next_auto_complete_card() {
            self.auto_complete_draws = 0;
            let start = layout.card_pos_for(&self.game, from, idx);
            let end = layout.foundations[f_idx].min;
            if self.game.execute_move(from, idx, PileLoc::Foundation(f_idx)).is_some() {
                self.flying.push(FlyingCard {
                    card,
                    start,
                    end,
                    progress: 0.0,
                    duration: 0.13,
                    size: layout.card_size(),
                });
                self.mark_game_started_if_needed(ctx);
                if self.game.scoring_mode == ScoringMode::Vegas && self.prefs.vegas_cumulative {
                    self.prefs.vegas_bankroll += 5;
                }
                self.handle_win_if_needed(ctx);
            }
        } else if !self.game.stock.is_empty() || self.game.can_recycle_stock() {
            let max_draws = self.game.stock.len() + self.game.waste.len() + 6;
            if self.auto_complete_draws >= max_draws {
                self.auto_completing = false;
                self.status_msg = "Auto-complete paused: play stock cards manually.".to_string();
            } else {
                self.auto_complete_draws += 1;
                self.draw_stock_action(ctx);
                self.auto_complete_timer = 0.08;
            }
        } else {
            self.auto_completing = false;
            self.status_msg = "No more auto-complete moves available.".to_string();
        }
    }

    fn handle_shortcuts(&mut self, ui: &Ui, ctx: &mut ServiceContext) {
        if self.show_deal_dialog {
            return;
        }

        let (f2, undo, hint, draw_key, esc, enter_or_a, any_key) = ui.input(|i| {
            let any = i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key {
                        pressed: true,
                        ..
                    }
                )
            });
            (
                i.key_pressed(Key::F2),
                i.modifiers.command && i.key_pressed(Key::Z),
                i.key_pressed(Key::H),
                i.key_pressed(Key::Space) || i.key_pressed(Key::D),
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::Enter) || i.key_pressed(Key::A),
                any,
            )
        });

        if self.cascade.as_ref().is_some_and(|c| !c.skipped) && any_key && !f2 {
            if let Some(c) = &mut self.cascade {
                c.skipped = true;
            }
            return;
        }

        if f2 {
            self.start_random_deal();
        } else if undo {
            self.trigger_undo();
        } else if hint {
            self.trigger_hint();
        } else if draw_key && !self.game.won {
            self.draw_stock_action(ctx);
        } else if esc {
            self.selection = None;
            self.drag = None;
            self.hint = None;
        } else if enter_or_a && self.game.can_auto_complete() && !self.auto_completing {
            self.trigger_auto_complete();
        }
    }

    fn render_menu_bar(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        classic_menu_bar(ui, |ui| {
            ui.menu_button("Game", |ui| {
                if ui.button("New Deal   (F2)").clicked() {
                    self.start_random_deal();
                    ui.close_menu();
                }
                if ui.button("Replay This Deal").clicked() {
                    let deal = self.game.deal_number;
                    self.start_new_deal(deal);
                    ui.close_menu();
                }
                if ui.button("Select Deal #...").clicked() {
                    self.deal_input = self.game.deal_number.to_string();
                    self.deal_error = None;
                    self.show_deal_dialog = true;
                    ui.close_menu();
                }
                ui.separator();
                if ui
                    .add_enabled(self.game.can_undo(), egui::Button::new("Undo   (Ctrl+Z)"))
                    .clicked()
                {
                    self.trigger_undo();
                    ui.close_menu();
                }
                if ui.button("Hint   (H)").clicked() {
                    self.trigger_hint();
                    ui.close_menu();
                }
                if ui
                    .add_enabled(
                        self.game.can_auto_complete() && !self.auto_completing,
                        egui::Button::new("Auto-Complete"),
                    )
                    .clicked()
                {
                    self.trigger_auto_complete();
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Statistics...").clicked() {
                    self.show_stats_dialog = true;
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Exit").clicked() {
                    ctx.push_command(ModuleCommand::RequestClose);
                    ui.close_menu();
                }
            });

            ui.menu_button("Options", |ui| {
                let d1 = !self.prefs.draw_three;
                if ui.radio(d1, "Draw 1").clicked() && self.prefs.draw_three {
                    self.prefs.draw_three = false;
                    self.save_prefs(ctx);
                    self.start_random_deal();
                    ui.close_menu();
                }
                if ui.radio(self.prefs.draw_three, "Draw 3").clicked() && !self.prefs.draw_three {
                    self.prefs.draw_three = true;
                    self.save_prefs(ctx);
                    self.start_random_deal();
                    ui.close_menu();
                }
                ui.separator();
                if ui.radio(!self.prefs.vegas_mode, "Standard Scoring").clicked()
                    && self.prefs.vegas_mode
                {
                    self.prefs.vegas_mode = false;
                    self.save_prefs(ctx);
                    self.start_random_deal();
                    ui.close_menu();
                }
                if ui.radio(self.prefs.vegas_mode, "Vegas Scoring").clicked()
                    && !self.prefs.vegas_mode
                {
                    self.prefs.vegas_mode = true;
                    self.save_prefs(ctx);
                    self.start_random_deal();
                    ui.close_menu();
                }
                let mut cum = self.prefs.vegas_cumulative;
                if ui
                    .add_enabled(
                        self.prefs.vegas_mode,
                        egui::Checkbox::new(&mut cum, "Vegas Cumulative"),
                    )
                    .changed()
                {
                    self.prefs.vegas_cumulative = cum;
                    self.save_prefs(ctx);
                    let deal = self.game.deal_number;
                    self.start_new_deal(deal);
                }
                let mut pen = self.prefs.recycle_penalty;
                if ui
                    .add_enabled(
                        !self.prefs.vegas_mode,
                        egui::Checkbox::new(&mut pen, "Recycle Penalty"),
                    )
                    .changed()
                {
                    self.prefs.recycle_penalty = pen;
                    self.game.recycle_penalty = pen;
                    self.save_prefs(ctx);
                }
                ui.separator();
                if ui.button("Deck...").clicked() {
                    self.show_deck_dialog = true;
                    ui.close_menu();
                }
            });

            ui.menu_button("Help", |ui| {
                if ui.button("How to Play...").clicked() {
                    self.show_help_dialog = true;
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

    fn render_status_bar(&self, ui: &mut Ui) {
        let secs = self.game.elapsed_secs.floor() as u64;
        let mins = secs / 60;
        let rem = secs % 60;
        let score_text = if self.game.scoring_mode == ScoringMode::Vegas {
            if self.game.score < 0 {
                format!("Score: -${}", self.game.score.abs())
            } else {
                format!("Score: ${}", self.game.score)
            }
        } else {
            format!("Score: {}", self.game.score)
        };
        let time_text = format!("Time: {mins:02}:{rem:02}");
        let moves_text = format!("Moves: {}", self.game.moves);
        let deal_text = format!("Deal #{}", self.game.deal_number);
        let draw_text = if self.game.draw_three {
            "Draw 3"
        } else {
            "Draw 1"
        };

        classic_status_bar(ui, |ui| {
            let fixed_w = 104.0 + 82.0 + 78.0 + 96.0 + 58.0 + 36.0;
            let status_w = (ui.available_width() - fixed_w).max(120.0);
            classic_status_pane(ui, &self.status_msg, status_w);
            classic_status_pane(ui, &score_text, 96.0);
            classic_status_pane(ui, &time_text, 76.0);
            classic_status_pane(ui, &moves_text, 72.0);
            classic_status_pane(ui, &deal_text, 90.0);
            classic_status_pane(ui, draw_text, 52.0);
        });
    }

    fn card_highlight(
        &self,
        loc: PileLoc,
        idx: usize,
        hint_pulse: bool,
    ) -> Option<Color32> {
        if let Some(sel) = self.selection {
            if sel.from == loc {
                match loc {
                    PileLoc::Tableau(_) if idx >= sel.card_idx => return Some(HIGHLIGHT_SELECT),
                    PileLoc::Waste | PileLoc::Foundation(_) if idx == sel.card_idx => {
                        return Some(HIGHLIGHT_SELECT);
                    }
                    _ => {}
                }
            }
        }
        if let Some((h, _)) = self.hint {
            if hint_pulse && h.from == loc {
                match loc {
                    PileLoc::Tableau(_) => {
                        if idx >= h.from_card_idx {
                            return Some(HIGHLIGHT_HINT);
                        }
                    }
                    PileLoc::Stock | PileLoc::Waste | PileLoc::Foundation(_) => {
                        return Some(HIGHLIGHT_HINT);
                    }
                }
            }
        }
        None
    }

    fn slot_highlight(&self, loc: PileLoc, pointer_pos: Option<Pos2>, layout: &BoardLayout, hint_pulse: bool) -> Option<Color32> {
        // Active drag drop-target highlight!
        if let Some(drag) = &self.drag {
            if drag.active && self.game.can_execute_move(drag.from, drag.card_idx, loc) {
                if let Some(pos) = pointer_pos {
                    let hovered = match loc {
                        PileLoc::Foundation(f) => layout.foundations[f].contains(pos),
                        PileLoc::Tableau(c) => layout.tableau_drop_zone(c, &self.game.tableau[c]).contains(pos),
                        _ => false,
                    };
                    if hovered {
                        return Some(HIGHLIGHT_SELECT);
                    }
                }
                return Some(HIGHLIGHT_TARGET);
            }
        }

        // Click-selected legal destination highlight.
        if let Some(sel) = self.selection {
            if self.game.can_execute_move(sel.from, sel.card_idx, loc) {
                return Some(Color32::from_rgba_premultiplied(255, 226, 82, 165));
            }
        }

        // Hint destination highlight.
        if let Some((h, _)) = self.hint {
            if hint_pulse && h.to == loc {
                return Some(HIGHLIGHT_HINT);
            }
        }
        None
    }

    fn is_being_dragged(&self, loc: PileLoc, idx: usize) -> bool {
        if let Some(drag) = &self.drag {
            if drag.active && drag.from == loc {
                return match loc {
                    PileLoc::Tableau(_) => idx >= drag.card_idx,
                    _ => idx == drag.card_idx,
                };
            }
        }
        false
    }

    fn hit_test_card(&self, pos: Pos2, layout: &BoardLayout) -> Option<(PileLoc, usize, Rect)> {
        // 1. Check tableau piles from top-most visible card backwards.
        for col in 0..7 {
            let rects = layout.tableau_card_rects(col, &self.game.tableau[col]);
            for (idx, rect) in rects.into_iter().enumerate().rev() {
                if rect.contains(pos) && self.game.tableau[col][idx].face_up {
                    if self.game.is_valid_tableau_run(col, idx) {
                        return Some((PileLoc::Tableau(col), idx, rect));
                    }
                    return None;
                }
            }
        }

        // 2. Check top waste card.
        if let Some((idx, rect)) = layout
            .waste_card_rects(&self.game.waste, self.game.draw_three)
            .last()
            .copied()
        {
            if rect.contains(pos) {
                return Some((PileLoc::Waste, idx, rect));
            }
        }

        // 3. Check top foundation cards.
        for f in 0..4 {
            if !self.game.foundations[f].is_empty() && layout.foundations[f].contains(pos) {
                return Some((
                    PileLoc::Foundation(f),
                    self.game.foundations[f].len() - 1,
                    layout.foundations[f],
                ));
            }
        }

        None
    }

    fn hit_test_destination(&self, pos: Pos2, layout: &BoardLayout) -> Option<PileLoc> {
        for f in 0..4 {
            if layout.foundations[f].expand(6.0).contains(pos) {
                return Some(PileLoc::Foundation(f));
            }
        }
        for col in 0..7 {
            if layout
                .tableau_drop_zone(col, &self.game.tableau[col])
                .contains(pos)
            {
                return Some(PileLoc::Tableau(col));
            }
        }
        None
    }

    fn render_board(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        let avail = ui.available_size();
        let board_size = vec2(avail.x.max(320.0), avail.y.max(240.0));
        let (board_rect, response) = ui.allocate_exact_size(board_size, Sense::click_and_drag());
        let layout = BoardLayout::compute(board_rect);
        self.last_layout = Some(layout.clone());

        let dt = ui.input(|i| i.unstable_dt).min(0.05);
        if self.game.started && !self.game.won {
            self.game.elapsed_secs += dt as f64;
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }

        // Update hint pulse timer.
        let mut hint_pulse = false;
        if let Some((_, t)) = &mut self.hint {
            *t += dt;
            hint_pulse = ((*t * 4.5).sin() * 0.5 + 0.5) > 0.25;
            if *t > 12.0 {
                self.hint = None;
            } else {
                ui.ctx().request_repaint();
            }
        }

        // Update flying cards.
        if !self.flying.is_empty() {
            for f in &mut self.flying {
                f.progress = (f.progress + dt / f.duration).min(1.0);
            }
            self.flying.retain(|f| f.progress < 1.0);
            ui.ctx().request_repaint();
        }

        // Update auto-complete cascade.
        self.update_auto_complete(dt, &layout, ctx);
        if self.auto_completing {
            ui.ctx().request_repaint();
        }

        // Update victory cascade.
        if let Some(cascade) = &mut self.cascade {
            if !cascade.skipped {
                cascade.update(dt, &layout, board_rect);
                ui.ctx().request_repaint();
            }
        }

        // Handle pointer input on the felt table.
        let modal_open = self.show_deck_dialog
            || self.show_deal_dialog
            || self.show_stats_dialog
            || self.show_help_dialog;

        if !modal_open {
            self.handle_board_pointer(ui, &response, &layout, ctx);
        }

        // Paint table felt.
        let painter = ui.painter_at(board_rect);
        draw_felt_background(&painter, board_rect);

        // Paint Stock pile.
        let stock_hl = self.card_highlight(PileLoc::Stock, 0, hint_pulse);
        if self.game.stock.is_empty() {
            draw_empty_stock(&painter, layout.stock, self.game.can_recycle_stock(), stock_hl);
        } else {
            // Subtle stack thickness edge for stock.
            let depth = (self.game.stock.len() / 6).min(3);
            for d in (1..=depth).rev() {
                let offset = vec2(d as f32 * 1.4, d as f32 * 1.4);
                painter.rect_filled(
                    layout.stock.translate(offset),
                    cards::card_corner_radius(layout.stock),
                    Color32::from_rgb(0xDF, 0xDF, 0xDC),
                );
            }
            draw_card_back(&painter, layout.stock, self.prefs.card_back, true);
            if let Some(hl) = stock_hl {
                cards::draw_glow_outline(&painter, layout.stock, hl);
            }
            // Crisp dark pill badge for stock count centered neatly inside the bottom card margin.
            let count_text = format!("{}", self.game.stock.len());
            let font_sz = (layout.card_w * 0.14).clamp(9.0, 12.0);
            let pill_w = (count_text.len() as f32 * font_sz * 0.72 + 10.0).max(24.0);
            let pill_h = font_sz + 4.0;
            let margin = (layout.card_w * 0.075).clamp(3.0, 7.0);
            let pill_rect = Rect::from_center_size(
                pos2(
                    layout.stock.center().x,
                    layout.stock.bottom() - margin - pill_h * 0.5 - 3.0,
                ),
                vec2(pill_w, pill_h),
            );
            painter.rect_filled(
                pill_rect,
                CornerRadius::same(4),
                Color32::from_rgba_premultiplied(16, 12, 28, 215),
            );
            painter.rect_stroke(
                pill_rect,
                CornerRadius::same(4),
                Stroke::new(1.0_f32, Color32::from_rgb(0xF0, 0xC2, 0x43)),
                StrokeKind::Inside,
            );
            painter.text(
                pill_rect.center(),
                Align2::CENTER_CENTER,
                count_text,
                FontId::proportional(font_sz),
                Color32::WHITE,
            );
        }

        // Paint Waste pile (fans up to 3 in Draw 3).
        let waste_rects = layout.waste_card_rects(&self.game.waste, self.game.draw_three);
        for (idx, rect) in waste_rects {
            if self.is_being_dragged(PileLoc::Waste, idx) {
                continue;
            }
            let card = self.game.waste[idx];
            let hl = self.card_highlight(PileLoc::Waste, idx, hint_pulse);
            draw_card_face(&painter, rect, card, hl, true);
        }

        let pointer_pos = ui.input(|i| i.pointer.interact_pos());

        // Paint 4 Foundation piles.
        for f in 0..4 {
            let rect = layout.foundations[f];
            let suit = Suit::from_foundation_index(f);
            let slot_hl = self.slot_highlight(PileLoc::Foundation(f), pointer_pos, &layout, hint_pulse);
            if let Some(top) = self.game.foundations[f].last().copied() {
                let top_idx = self.game.foundations[f].len() - 1;
                if self.is_being_dragged(PileLoc::Foundation(f), top_idx) {
                    if self.game.foundations[f].len() >= 2 {
                        let under = self.game.foundations[f][top_idx - 1];
                        draw_card_face(&painter, rect, under, slot_hl, true);
                    } else {
                        draw_empty_foundation(&painter, rect, suit, slot_hl);
                    }
                } else {
                    let hl = slot_hl.or_else(|| self.card_highlight(PileLoc::Foundation(f), top_idx, hint_pulse));
                    draw_card_face(&painter, rect, top, hl, true);
                }
            } else {
                draw_empty_foundation(&painter, rect, suit, slot_hl);
            }
        }

        // Paint 7 Tableau columns.
        for col in 0..7 {
            let pile = &self.game.tableau[col];
            let slot_hl = self.slot_highlight(PileLoc::Tableau(col), pointer_pos, &layout, hint_pulse);
            if pile.is_empty() {
                draw_empty_tableau(&painter, layout.tableau_slot_rect(col), slot_hl);
            } else {
                let rects = layout.tableau_card_rects(col, pile);
                for (idx, rect) in rects.iter().copied().enumerate() {
                    if self.is_being_dragged(PileLoc::Tableau(col), idx) {
                        if idx == 0 {
                            draw_empty_tableau(&painter, layout.tableau_slot_rect(col), slot_hl);
                        }
                        break;
                    }
                    let card = pile[idx];
                    if card.face_up {
                        let is_top = idx + 1 == pile.len();
                        let hl = self
                            .card_highlight(PileLoc::Tableau(col), idx, hint_pulse)
                            .or(if is_top { slot_hl } else { None });
                        draw_card_face(&painter, rect, card, hl, true);
                    } else {
                        draw_card_back(&painter, rect, self.prefs.card_back, true);
                    }
                }
            }
        }

        // Paint flying cards (on top of piles).
        for f in &self.flying {
            let t = 1.0 - (1.0 - f.progress).powi(3);
            let pos = pos2(
                f.start.x + (f.end.x - f.start.x) * t,
                f.start.y + (f.end.y - f.start.y) * t - (t * (1.0 - t) * 48.0),
            );
            let rect = Rect::from_min_size(pos, f.size);
            draw_card_face(&painter, rect, f.card, None, true);
        }

        // Paint active dragged stack on the foreground layer so it floats above everything!
        if let Some(drag) = &self.drag {
            if drag.active {
                if let Some(ptr) = ui.input(|i| i.pointer.hover_pos().or(i.pointer.interact_pos())) {
                    let fg = ui.ctx().layer_painter(LayerId::new(
                        Order::Tooltip,
                        egui::Id::new("solitaire_drag_layer"),
                    ));
                    let base = ptr - drag.grab_offset;
                    let dy = layout.base_face_up_dy;
                    let cards_to_draw: Vec<Card> = match drag.from {
                        PileLoc::Waste => self.game.waste.get(drag.card_idx).copied().into_iter().collect(),
                        PileLoc::Foundation(f) => self.game.foundations[f]
                            .get(drag.card_idx)
                            .copied()
                            .into_iter()
                            .collect(),
                        PileLoc::Tableau(col) => self.game.tableau[col][drag.card_idx..].to_vec(),
                        PileLoc::Stock => Vec::new(),
                    };
                    for (i, card) in cards_to_draw.into_iter().enumerate() {
                        let r = Rect::from_min_size(
                            pos2(base.x, base.y + i as f32 * dy),
                            layout.card_size(),
                        );
                        cards::draw_card_shadow(&fg, r, vec2(6.0, 9.0));
                        draw_card_face(&fg, r, card, Some(HIGHLIGHT_SELECT), false);
                    }
                }
            }
        }

        // Floating Auto-Complete button when eligible!
        if self.game.can_auto_complete() && !self.auto_completing && !modal_open {
            let btn_rect = Rect::from_center_size(
                pos2(board_rect.center().x, board_rect.bottom() - 28.0),
                vec2(148.0, 30.0),
            );
            let mut btn_ui = ui.new_child(egui::UiBuilder::new().max_rect(btn_rect));
            btn_ui.centered_and_justified(|ui| {
                if classic_button(ui, "Auto-Complete (A)").clicked() {
                    self.trigger_auto_complete();
                }
            });
        }

        // Victory cascading bouncing-card trails & controls.
        if let Some(cascade) = &self.cascade {
            if !cascade.skipped {
                for (pos, size, card) in &cascade.trails {
                    draw_card_face(&painter, Rect::from_min_size(*pos, *size), *card, None, false);
                }
                for b in &cascade.active_cards {
                    draw_card_face(&painter, Rect::from_min_size(b.pos, b.size), b.card, None, true);
                }
            }

            // Crisp classic victory banner with action buttons.
            let banner_w = 310.0_f32.min(board_rect.width() - 24.0);
            let banner_rect = Rect::from_center_size(
                pos2(board_rect.center().x, board_rect.center().y - 8.0),
                vec2(banner_w, 126.0),
            );
            let palette = active_palette(ui.ctx());
            painter.rect_filled(banner_rect.translate(vec2(4.0, 4.0)), CornerRadius::same(2), Color32::from_rgba_premultiplied(0, 0, 0, 120));
            painter.rect_filled(banner_rect, CornerRadius::same(2), palette.panel_bg);
            octoking_ui::widgets::draw_bevel_rect(&painter, banner_rect, true, &palette);

            let mut banner_ui = ui.new_child(egui::UiBuilder::new().max_rect(banner_rect.shrink(12.0)));
            banner_ui.vertical_centered(|ui| {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("VICTORY!")
                        .strong()
                        .size(18.0)
                        .color(Color32::from_rgb(0x00, 0x6A, 0x2E)),
                );
                let summary = if self.game.scoring_mode == ScoringMode::Vegas {
                    format!(
                        "Deal #{}  |  ${}  |  {} moves",
                        self.game.deal_number, self.game.score, self.game.moves
                    )
                } else {
                    format!(
                        "Deal #{}  |  Score {}  |  {} moves",
                        self.game.deal_number, self.game.score, self.game.moves
                    )
                };
                ui.label(summary);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if classic_button(ui, "New Deal (F2)").clicked() {
                        self.start_random_deal();
                    }
                    if classic_button(ui, "Replay").clicked() {
                        let deal = self.game.deal_number;
                        self.start_new_deal(deal);
                    }
                    if self.cascade.as_ref().is_some_and(|c| !c.skipped)
                        && classic_button(ui, "Stop").clicked()
                    {
                        if let Some(c) = &mut self.cascade {
                            c.skipped = true;
                        }
                    }
                });
            });
        }
    }

    fn handle_board_pointer(
        &mut self,
        ui: &Ui,
        response: &egui::Response,
        layout: &BoardLayout,
        ctx: &mut ServiceContext,
    ) {
        // Click anywhere on the felt during cascade skips the animation.
        if let Some(cascade) = &mut self.cascade {
            if !cascade.skipped && response.clicked() {
                cascade.skipped = true;
            }
            return;
        }

        // Right-click any exposed card to auto-send to foundation.
        if response.clicked_by(PointerButton::Secondary) {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                if let Some((from, idx, _)) = self.hit_test_card(pos, layout) {
                    if !self.try_auto_send(from, idx, layout, ctx) {
                        self.status_msg = "Card cannot move to Foundation yet.".to_string();
                    }
                } else {
                    self.selection = None;
                }
            }
            return;
        }

        // Double-click any exposed card to auto-send to foundation.
        if response.double_clicked_by(PointerButton::Primary) {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                if let Some((from, idx, _)) = self.hit_test_card(pos, layout) {
                    if self.try_auto_send(from, idx, layout, ctx) {
                        self.drag = None;
                        return;
                    }
                }
            }
        }

        let (pressed, released, interact_pos) = ui.input(|i| {
            (
                i.pointer.button_pressed(PointerButton::Primary),
                i.pointer.button_released(PointerButton::Primary),
                i.pointer.interact_pos(),
            )
        });

        // Begin potential drag on primary press.
        if pressed && response.hovered() {
            if let Some(pos) = interact_pos {
                if let Some((from, idx, rect)) = self.hit_test_card(pos, layout) {
                    self.drag = Some(DragState {
                        from,
                        card_idx: idx,
                        press_pos: pos,
                        grab_offset: pos - rect.min,
                        active: false,
                    });
                }
            }
        }

        // Promote to active drag once pointer moves beyond threshold.
        if let Some(drag) = &mut self.drag {
            if !drag.active {
                if let Some(pos) = ui.input(|i| i.pointer.hover_pos().or(i.pointer.interact_pos())) {
                    if pos.distance(drag.press_pos) >= DRAG_THRESHOLD_PX
                        && ui.input(|i| i.pointer.primary_down())
                    {
                        drag.active = true;
                        self.selection = None;
                    }
                }
            }
        }

        // Finish drag or handle click-to-select / click-to-move on release.
        if released {
            if let Some(drag) = self.drag.take() {
                if drag.active {
                    if let Some(pos) = interact_pos {
                        if let Some(dest) = self.hit_test_destination(pos, layout) {
                            if self.game.can_execute_move(drag.from, drag.card_idx, dest) {
                                self.record_move_outcome(drag.from, drag.card_idx, dest, ctx);
                            }
                        }
                    }
                    return;
                }
            }
        }

        // Normal primary click handling (Stock draw, click-to-select, click-to-move).
        if response.clicked_by(PointerButton::Primary) {
            let Some(pos) = interact_pos else {
                return;
            };

            // Stock pile click.
            if layout.stock.contains(pos) {
                self.draw_stock_action(ctx);
                return;
            }

            // If a card/stack is already selected, try moving it to the clicked destination.
            if let Some(sel) = self.selection {
                if let Some(dest) = self.hit_test_destination(pos, layout) {
                    if sel.from != dest && self.game.can_execute_move(sel.from, sel.card_idx, dest) {
                        self.record_move_outcome(sel.from, sel.card_idx, dest, ctx);
                        return;
                    }
                }
                // Clicking same card again deselects.
                if let Some((clicked_from, clicked_idx, _)) = self.hit_test_card(pos, layout) {
                    if clicked_from == sel.from && clicked_idx == sel.card_idx {
                        self.selection = None;
                        self.status_msg = "Selection cleared.".to_string();
                    } else {
                        self.selection = Some(CardSelection {
                            from: clicked_from,
                            card_idx: clicked_idx,
                        });
                        self.status_msg = "Selected card. Click a highlighted destination."
                            .to_string();
                    }
                } else {
                    self.selection = None;
                }
                return;
            }

            // Select clicked playable card.
            if let Some((from, idx, _)) = self.hit_test_card(pos, layout) {
                self.selection = Some(CardSelection {
                    from,
                    card_idx: idx,
                });
                self.status_msg = "Selected card. Click a destination or double-click for Foundation."
                    .to_string();
            }
        }
    }

    fn render_dialogs(&mut self, egui_ctx: &egui::Context, ctx: &mut ServiceContext) {
        // 1. Deck Selection Modal (6 procedural card backs).
        if self.show_deck_dialog {
            let mut open = self.show_deck_dialog;
            let mut close_clicked = false;
            let mut chosen: Option<CardBack> = None;

            egui::Window::new("Select Card Back")
                .open(&mut open)
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(egui_ctx, |ui| {
                    ui.label("Choose a classic procedural card back design:");
                    ui.add_space(6.0);
                    egui::Grid::new("solitaire_deck_grid")
                        .spacing([12.0, 12.0])
                        .show(ui, |ui| {
                            for (i, back) in CardBack::ALL.iter().copied().enumerate() {
                                let selected = self.prefs.card_back == back;
                                ui.vertical_centered(|ui| {
                                    ui.set_min_width(136.0);
                                    let (rect, resp) = ui.allocate_exact_size(
                                        vec2(84.0, 118.0),
                                        Sense::click(),
                                    );
                                    let p = ui.painter();
                                    draw_card_back(p, rect, back, true);
                                    if selected {
                                        p.rect_stroke(
                                            rect.expand(3.0),
                                            CornerRadius::same(6),
                                            Stroke::new(2.5_f32, Color32::from_rgb(0xFF, 0xC8, 0x2E)),
                                            StrokeKind::Outside,
                                        );
                                    } else if resp.hovered() {
                                        p.rect_stroke(
                                            rect.expand(2.0),
                                            CornerRadius::same(6),
                                            Stroke::new(2.0_f32, HIGHLIGHT_SELECT),
                                            StrokeKind::Outside,
                                        );
                                    }
                                    if resp.clicked() {
                                        chosen = Some(back);
                                    }
                                    ui.add_space(2.0);
                                    ui.label(
                                        egui::RichText::new(back.label())
                                            .small()
                                            .strong(),
                                    );
                                });
                                if i % 3 == 2 {
                                    ui.end_row();
                                }
                            }
                        });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if classic_button(ui, "OK").clicked() {
                            close_clicked = true;
                        }
                    });
                });

            if let Some(back) = chosen {
                self.prefs.card_back = back;
                self.save_prefs(ctx);
                self.status_msg = format!("Card back set to {}.", back.label());
            }
            if close_clicked {
                open = false;
            }
            self.show_deck_dialog = open;
        }

        // 2. Select Deal # Modal.
        if self.show_deal_dialog {
            let mut open = self.show_deal_dialog;
            let mut start_deal: Option<u64> = None;
            let mut pick_random = false;
            let mut cancel = false;

            egui::Window::new("Select Deal #")
                .open(&mut open)
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(egui_ctx, |ui| {
                    ui.label(format!(
                        "Enter a deal number ({MIN_DEAL_NUMBER} - {MAX_DEAL_NUMBER}):"
                    ));
                    ui.add_space(4.0);
                    let te = ui.text_edit_singleline(&mut self.deal_input);
                    let enter = te.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if let Some(err) = &self.deal_error {
                        ui.colored_label(Color32::from_rgb(0xB0, 0x10, 0x10), err);
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if classic_button(ui, "Play Deal").clicked() || enter {
                            match self.deal_input.trim().parse::<u64>() {
                                Ok(n) if (MIN_DEAL_NUMBER..=MAX_DEAL_NUMBER).contains(&n) => {
                                    start_deal = Some(n);
                                }
                                _ => {
                                    self.deal_error = Some(format!(
                                        "Please enter a whole number from {MIN_DEAL_NUMBER} to {MAX_DEAL_NUMBER}."
                                    ));
                                }
                            }
                        }
                        if classic_button(ui, "Random").clicked() {
                            pick_random = true;
                        }
                        if classic_button(ui, "Cancel").clicked() {
                            cancel = true;
                        }
                    });
                });

            if let Some(n) = start_deal {
                self.start_new_deal(n);
                open = false;
            } else if pick_random {
                self.start_random_deal();
                open = false;
            } else if cancel {
                open = false;
            }
            self.show_deal_dialog = open;
        }

        // 3. Statistics Modal.
        if self.show_stats_dialog {
            let mut open = self.show_stats_dialog;
            let mut reset = false;
            let mut close_btn = false;

            egui::Window::new("OctoKing Solitaire Statistics")
                .open(&mut open)
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(egui_ctx, |ui| {
                    egui::Grid::new("solitaire_stats_grid")
                        .num_columns(2)
                        .spacing([24.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("Games Played:");
                            ui.strong(self.prefs.games_played.to_string());
                            ui.end_row();

                            ui.label("Games Won:");
                            ui.strong(self.prefs.games_won.to_string());
                            ui.end_row();

                            ui.label("Win Percentage:");
                            ui.strong(format!("{:.1}%", self.prefs.win_percent()));
                            ui.end_row();

                            ui.label("Current Streak:");
                            ui.strong(self.prefs.current_streak.to_string());
                            ui.end_row();

                            ui.label("Best Streak:");
                            ui.strong(self.prefs.best_streak.to_string());
                            ui.end_row();

                            ui.label("Best Standard Score:");
                            ui.strong(self.prefs.best_score.to_string());
                            ui.end_row();

                            ui.label("Vegas Bankroll:");
                            let vb = if self.prefs.vegas_bankroll < 0 {
                                format!("-${}", self.prefs.vegas_bankroll.abs())
                            } else {
                                format!("${}", self.prefs.vegas_bankroll)
                            };
                            ui.strong(vb);
                            ui.end_row();
                        });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if classic_button(ui, "Reset Stats").clicked() {
                            reset = true;
                        }
                        if classic_button(ui, "Close").clicked() {
                            close_btn = true;
                        }
                    });
                });

            if reset {
                self.prefs.reset_stats();
                self.save_prefs(ctx);
                self.status_msg = "Solitaire statistics reset.".to_string();
            }
            if close_btn {
                open = false;
            }
            self.show_stats_dialog = open;
        }

        // 4. How to Play Modal.
        if self.show_help_dialog {
            let mut open = self.show_help_dialog;
            let mut close_btn = false;

            egui::Window::new("How to Play OctoKing Solitaire")
                .open(&mut open)
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .collapsible(false)
                .resizable(false)
                .show(egui_ctx, |ui| {
                    ui.set_max_width(380.0);
                    ui.strong("Goal");
                    ui.label("Build all four Foundations from Ace up to King, sorted by suit.");
                    ui.add_space(6.0);
                    ui.strong("Tableau Rules");
                    ui.label("Stack cards in descending order with alternating colors (red on black, black on red). Only a King may fill an empty column.");
                    ui.add_space(6.0);
                    ui.strong("Controls");
                    ui.label("- Drag & Drop single cards or valid stacks\n- Click to select, then click a highlighted destination\n- Double-click or Right-click to send to Foundation\n- Click Stock (or press Space/D) to draw cards\n- Ctrl+Z: Undo   |   H: Hint   |   F2: New Deal\n- A / Enter: Auto-Complete when all tableau cards are face-up");
                    ui.add_space(10.0);
                    if classic_button(ui, "OK").clicked() {
                        close_btn = true;
                    }
                });

            if close_btn {
                open = false;
            }
            self.show_help_dialog = open;
        }
    }
}

impl OctoModule for SolitaireModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "solitaire",
            name: "OctoKing Solitaire",
            description: "Classic Klondike card solitaire with Draw 1/3, undo, hints, deck backs, and stats.",
            category: ModuleCategory::Games,
            icon: IconId::Solitaire,
            default_size: [880.0, 650.0],
            supported_extensions: &[],
        }
    }

    fn on_init(&mut self, ctx: &mut ServiceContext) {
        self.ensure_prefs_loaded(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        self.ensure_prefs_loaded(ctx);
        self.handle_shortcuts(ui, ctx);

        // Allocate menu bar at top, status bar at bottom, and felt table filling the exact remaining area.
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            self.render_menu_bar(ui, ctx);

            let status_h = 26.0;
            let felt_h = (ui.available_height() - status_h).max(200.0);
            let felt_size = vec2(ui.available_width().max(320.0), felt_h);
            let (felt_rect, _) = ui.allocate_exact_size(felt_size, Sense::hover());
            let mut board_ui = ui.new_child(egui::UiBuilder::new().max_rect(felt_rect));
            self.render_board(&mut board_ui, ctx);

            self.render_status_bar(ui);
        });

        self.render_dialogs(ui.ctx(), ctx);
    }
}
