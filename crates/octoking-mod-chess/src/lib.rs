//! OctoKing Chess — Classic '98-style chess powered by the MIT-licensed `cozy-chess` library,
//! featuring a 5-level variable-difficulty AI engine and an animated Purple Octopus opponent.

mod ai;
mod octopus;
mod pieces;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use cozy_chess::{Board, Color, File, Move, Piece, Rank, Square};
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Id, Key, Modifiers, Order, Pos2, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2,
};
use octoking_core::{
    IconId, ModuleCategory, ModuleCommand, ModuleMeta, OctoModule, ServiceContext,
};
use octoking_ui::{
    active_palette, bevel_frame_sunken, classic_button, classic_menu_bar, classic_separator,
    classic_status_bar, classic_status_pane, classic_toggle_button, classic_toolbar_strip,
    draw_bevel_rect,
};
use serde::{Deserialize, Serialize};

use crate::ai::{
    captured_material, check_outcome, display_dest_square, format_san, format_uci, is_capture,
    legal_moves, search_best_move, Difficulty, GameOutcome, SearchResult,
};
use crate::octopus::{draw_octopus_portrait, OctoMood};
use crate::pieces::{draw_piece, BoardTheme};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
enum PlayMode {
    #[default]
    VsOctopusWhite,
    VsOctopusBlack,
    TwoPlayer,
}

impl PlayMode {
    fn label(self) -> &'static str {
        match self {
            Self::VsOctopusWhite => "Play White",
            Self::VsOctopusBlack => "Play Black",
            Self::TwoPlayer => "2-Player Local",
        }
    }

    fn human_color(self) -> Option<Color> {
        match self {
            Self::VsOctopusWhite => Some(Color::White),
            Self::VsOctopusBlack => Some(Color::Black),
            Self::TwoPlayer => None,
        }
    }

    fn octopus_color(self) -> Option<Color> {
        match self {
            Self::VsOctopusWhite => Some(Color::Black),
            Self::VsOctopusBlack => Some(Color::White),
            Self::TwoPlayer => None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct DiffStats {
    wins: u32,
    losses: u32,
    draws: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ChessPrefs {
    difficulty: Difficulty,
    play_mode: PlayMode,
    board_theme: BoardTheme,
    show_legal_moves: bool,
    show_coords: bool,
    stats: [DiffStats; 5],
}

impl Default for ChessPrefs {
    fn default() -> Self {
        Self {
            difficulty: Difficulty::CleverKraken,
            play_mode: PlayMode::VsOctopusWhite,
            board_theme: BoardTheme::OctoKingRoyal,
            show_legal_moves: true,
            show_coords: true,
            stats: Default::default(),
        }
    }
}

#[derive(Clone)]
struct HistoryEntry {
    board_before: Board,
    mv: Move,
    san: String,
    uci: String,
}

struct PendingSearch {
    rx: Receiver<SearchResult>,
    cancel: Arc<AtomicBool>,
    is_hint: bool,
}

struct PendingPromotion {
    from: Square,
    to: Square,
}

/// OctoKing Chess module implementing `OctoModule`.
pub struct ChessModule {
    initialized: bool,
    prefs: ChessPrefs,

    board: Board,
    history: Vec<HistoryEntry>,
    hash_history: Vec<u64>,
    outcome: GameOutcome,
    flipped: bool,

    selected_sq: Option<Square>,
    dragging_from: Option<Square>,
    hint_move: Option<(Square, Square, String)>,
    pending_promo: Option<PendingPromotion>,

    search: Option<PendingSearch>,
    last_score_cp: Option<i32>,
    last_depth: u8,
    last_nodes: u64,
    last_from_book: bool,
    quip_tick: u64,
    mood_override: Option<(OctoMood, f64)>,

    stats_open: bool,
    help_open: bool,
    gameover_open: bool,
    recorded_outcome: bool,
    status_note: String,
}

impl Default for ChessModule {
    fn default() -> Self {
        Self::new()
    }
}

impl ChessModule {
    pub fn new() -> Self {
        let board = Board::default();
        let h = board.hash();
        Self {
            initialized: false,
            prefs: ChessPrefs::default(),
            board,
            history: Vec::new(),
            hash_history: vec![h],
            outcome: GameOutcome::Ongoing,
            flipped: false,
            selected_sq: None,
            dragging_from: None,
            hint_move: None,
            pending_promo: None,
            search: None,
            last_score_cp: None,
            last_depth: 0,
            last_nodes: 0,
            last_from_book: false,
            quip_tick: 0,
            mood_override: None,
            stats_open: false,
            help_open: false,
            gameover_open: false,
            recorded_outcome: false,
            status_note: "Your move! Play White vs OctoKing.".to_string(),
        }
    }

    fn ensure_initialized(&mut self, ctx: &ServiceContext) {
        if self.initialized {
            return;
        }
        self.initialized = true;
        if let Some(saved) = ctx.settings.get_module_pref::<ChessPrefs>("chess_prefs") {
            self.prefs = saved;
            self.flipped = self.prefs.play_mode == PlayMode::VsOctopusBlack;
        }
        self.status_note = match self.prefs.play_mode {
            PlayMode::VsOctopusWhite => "Your move (White) vs OctoKing.".to_string(),
            PlayMode::VsOctopusBlack => "OctoKing moves first (White).".to_string(),
            PlayMode::TwoPlayer => "2-Player Local: White to move.".to_string(),
        };
    }

    fn save_prefs(&self, ctx: &mut ServiceContext) {
        let _ = ctx.settings.set_module_pref("chess_prefs", &self.prefs);
        let _ = ctx.settings.save();
    }

    fn cancel_search(&mut self) {
        if let Some(s) = self.search.take() {
            s.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn new_game(&mut self) {
        self.cancel_search();
        self.board = Board::default();
        self.history.clear();
        self.hash_history = vec![self.board.hash()];
        self.outcome = GameOutcome::Ongoing;
        self.flipped = self.prefs.play_mode == PlayMode::VsOctopusBlack;
        self.selected_sq = None;
        self.dragging_from = None;
        self.hint_move = None;
        self.pending_promo = None;
        self.last_score_cp = None;
        self.last_depth = 0;
        self.last_nodes = 0;
        self.last_from_book = false;
        self.gameover_open = false;
        self.recorded_outcome = false;
        self.mood_override = None;
        self.quip_tick = self.quip_tick.wrapping_add(1);
        self.status_note = match self.prefs.play_mode {
            PlayMode::VsOctopusWhite => "New game! White to move.".to_string(),
            PlayMode::VsOctopusBlack => "New game! OctoKing (White) is thinking...".to_string(),
            PlayMode::TwoPlayer => "New 2-Player game! White to move.".to_string(),
        };
    }

    fn uci_history(&self) -> Vec<String> {
        self.history.iter().map(|h| h.uci.clone()).collect()
    }

    fn is_human_turn(&self) -> bool {
        if self.outcome.is_over() || self.pending_promo.is_some() {
            return false;
        }
        match self.prefs.play_mode.human_color() {
            Some(c) => self.board.side_to_move() == c,
            None => true,
        }
    }

    fn seed_now(&self) -> u64 {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0xCAFE_BABE);
        nanos ^ self.board.hash() ^ (self.history.len() as u64 * 2654435761)
    }

    fn spawn_search(&mut self, difficulty: Difficulty, is_hint: bool) {
        self.cancel_search();
        let board_clone = self.board.clone();
        let uci_hist = self.uci_history();
        let seed = self.seed_now();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_worker = cancel.clone();
        let (tx, rx) = mpsc::channel();

        thread::spawn(move || {
            let res = search_best_move(&board_clone, &uci_hist, difficulty, cancel_worker, seed);
            let _ = tx.send(res);
        });

        self.search = Some(PendingSearch {
            rx,
            cancel,
            is_hint,
        });
        if is_hint {
            self.status_note = "Calculating best hint...".to_string();
        } else {
            self.status_note = format!("OctoKing ({}) is thinking...", difficulty.short_label());
        }
    }

    fn apply_move(&mut self, mv: Move, time_secs: f64, ctx: &mut ServiceContext) {
        if !self.board.is_legal(mv) {
            return;
        }
        let board_before = self.board.clone();
        let cap = is_capture(&self.board, mv);
        let san = format_san(&self.board, mv);
        let uci = format_uci(&self.board, mv);
        let mover = self.board.side_to_move();

        self.board.play_unchecked(mv);
        self.hash_history.push(self.board.hash());
        self.history.push(HistoryEntry {
            board_before,
            mv,
            san: san.clone(),
            uci,
        });

        self.selected_sq = None;
        self.dragging_from = None;
        self.hint_move = None;
        self.pending_promo = None;
        self.outcome = check_outcome(&self.board, &self.hash_history);
        self.quip_tick = self.quip_tick.wrapping_add(1);

        if let Some(octo_c) = self.prefs.play_mode.octopus_color() {
            if mover == octo_c && cap && !self.outcome.is_over() {
                self.mood_override = Some((OctoMood::HappyCapture, time_secs + 2.6));
            } else if mover != octo_c && !self.board.checkers().is_empty() && !self.outcome.is_over()
            {
                self.mood_override = Some((OctoMood::InCheck, time_secs + 2.6));
            }
        }

        if self.outcome.is_over() {
            self.cancel_search();
            self.record_outcome_once(ctx);
            self.gameover_open = true;
            self.status_note = self.outcome_message();
        } else {
            let side_lbl = if self.board.side_to_move() == Color::White {
                "White"
            } else {
                "Black"
            };
            let chk = if !self.board.checkers().is_empty() {
                " (CHECK!)"
            } else {
                ""
            };
            self.status_note = format!("Played {san}. {side_lbl} to move{chk}.");
        }
    }

    fn record_outcome_once(&mut self, ctx: &mut ServiceContext) {
        if self.recorded_outcome {
            return;
        }
        let Some(human_c) = self.prefs.play_mode.human_color() else {
            self.recorded_outcome = true;
            return;
        };
        let slot = &mut self.prefs.stats[self.prefs.difficulty.index()];
        match self.outcome {
            GameOutcome::Checkmate { winner } | GameOutcome::Resigned { winner } => {
                if winner == human_c {
                    slot.wins += 1;
                } else {
                    slot.losses += 1;
                }
            }
            GameOutcome::Stalemate
            | GameOutcome::DrawFiftyMove
            | GameOutcome::DrawRepetition
            | GameOutcome::DrawInsufficientMaterial => {
                slot.draws += 1;
            }
            GameOutcome::Ongoing => return,
        }
        self.recorded_outcome = true;
        self.save_prefs(ctx);
    }

    fn outcome_message(&self) -> String {
        match self.outcome {
            GameOutcome::Ongoing => String::new(),
            GameOutcome::Checkmate { winner } => {
                let w = if winner == Color::White { "White" } else { "Black" };
                format!("Checkmate! {w} wins!")
            }
            GameOutcome::Stalemate => "Draw by stalemate.".to_string(),
            GameOutcome::DrawFiftyMove => "Draw by 50-move rule.".to_string(),
            GameOutcome::DrawRepetition => "Draw by threefold repetition.".to_string(),
            GameOutcome::DrawInsufficientMaterial => "Draw by insufficient material.".to_string(),
            GameOutcome::Resigned { winner } => {
                let w = if winner == Color::White { "White" } else { "Black" };
                format!("Resignation. {w} wins.")
            }
        }
    }

    fn undo_move(&mut self) {
        if self.history.is_empty() {
            return;
        }
        self.cancel_search();
        // In vs-Octopus mode, pop both the AI reply and human move when it's the human's turn
        let steps = if self.prefs.play_mode != PlayMode::TwoPlayer
            && self.is_human_turn()
            && self.history.len() >= 2
        {
            2
        } else {
            1
        };
        for _ in 0..steps {
            if let Some(last) = self.history.pop() {
                self.board = last.board_before;
                self.hash_history.pop();
            }
        }
        self.outcome = GameOutcome::Ongoing;
        self.gameover_open = false;
        self.recorded_outcome = false;
        self.selected_sq = None;
        self.dragging_from = None;
        self.hint_move = None;
        self.pending_promo = None;
        self.mood_override = None;
        self.status_note = "Move undone.".to_string();
    }

    fn try_user_move(&mut self, from: Square, to_sq: Square, time_secs: f64, ctx: &mut ServiceContext) {
        if !self.is_human_turn() {
            return;
        }
        let all = legal_moves(&self.board);
        let matches: Vec<Move> = all
            .into_iter()
            .filter(|&m| m.from == from && (m.to == to_sq || display_dest_square(&self.board, m) == to_sq))
            .collect();
        if matches.is_empty() {
            return;
        }
        if matches.iter().any(|m| m.promotion.is_some()) {
            self.pending_promo = Some(PendingPromotion {
                from,
                to: matches[0].to,
            });
            self.selected_sq = None;
            self.dragging_from = None;
            return;
        }
        self.apply_move(matches[0], time_secs, ctx);
    }

    fn current_mood(&self, time_secs: f64) -> OctoMood {
        if self.outcome.is_over() {
            return match self.outcome {
                GameOutcome::Checkmate { winner } | GameOutcome::Resigned { winner } => {
                    if self.prefs.play_mode.octopus_color() == Some(winner) {
                        OctoMood::Victorious
                    } else if self.prefs.play_mode == PlayMode::TwoPlayer {
                        OctoMood::Idle
                    } else {
                        OctoMood::Defeated
                    }
                }
                _ => OctoMood::Draw,
            };
        }
        if self.search.as_ref().is_some_and(|s| !s.is_hint) {
            return OctoMood::Thinking;
        }
        if let Some((m, until)) = self.mood_override {
            if time_secs < until {
                return m;
            }
        }
        if let Some(octo_c) = self.prefs.play_mode.octopus_color() {
            if self.board.side_to_move() == octo_c && !self.board.checkers().is_empty() {
                return OctoMood::InCheck;
            }
        }
        OctoMood::Idle
    }

    fn poll_engine(&mut self, time_secs: f64, ctx: &mut ServiceContext) {
        let finished = if let Some(ref s) = self.search {
            match s.rx.try_recv() {
                Ok(res) => Some((res, s.is_hint)),
                Err(_) => None,
            }
        } else {
            None
        };

        if let Some((res, is_hint)) = finished {
            self.search = None;
            self.last_score_cp = Some(res.score_cp);
            self.last_depth = res.depth;
            self.last_nodes = res.nodes;
            self.last_from_book = res.from_book;
            if let Some(mv) = res.best_move {
                if is_hint {
                    let san = format_san(&self.board, mv);
                    let dest = display_dest_square(&self.board, mv);
                    self.hint_move = Some((mv.from, dest, san.clone()));
                    self.status_note = if res.from_book {
                        format!("Hint: {san} (book)")
                    } else {
                        format!("Hint: {san}")
                    };
                } else if self.board.is_legal(mv) {
                    self.apply_move(mv, time_secs, ctx);
                }
            }
        }

        // Kick off Octopus AI search when it is the octopus's turn
        if !self.outcome.is_over()
            && self.search.is_none()
            && self.prefs.play_mode.octopus_color() == Some(self.board.side_to_move())
        {
            self.spawn_search(self.prefs.difficulty, false);
        }

        // Smooth animation tick while thinking or gently blinking/bobbing
        let interval = if self.search.is_some() { 50 } else { 200 };
        ctx.egui_ctx.request_repaint_after(Duration::from_millis(interval));
    }

    fn square_at(&self, board_rect: Rect, pos: Pos2) -> Option<Square> {
        if !board_rect.contains(pos) {
            return None;
        }
        let sq_sz = board_rect.width() / 8.0;
        let col = ((pos.x - board_rect.left()) / sq_sz).floor() as i32;
        let row = ((pos.y - board_rect.top()) / sq_sz).floor() as i32;
        if !(0..8).contains(&col) || !(0..8).contains(&row) {
            return None;
        }
        let (file_idx, rank_idx) = if self.flipped {
            (7 - col as usize, row as usize)
        } else {
            (col as usize, 7 - row as usize)
        };
        Some(Square::new(File::ALL[file_idx], Rank::ALL[rank_idx]))
    }

    fn square_rect(&self, board_rect: Rect, sq: Square) -> Rect {
        let sq_sz = board_rect.width() / 8.0;
        let (col, row) = if self.flipped {
            (7 - sq.file() as usize, sq.rank() as usize)
        } else {
            (sq.file() as usize, 7 - sq.rank() as usize)
        };
        Rect::from_min_size(
            Pos2::new(
                board_rect.left() + col as f32 * sq_sz,
                board_rect.top() + row as f32 * sq_sz,
            ),
            Vec2::splat(sq_sz),
        )
    }

    fn render_menu_and_toolbar(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        classic_menu_bar(ui, |ui| {
            ui.menu_button("Game", |ui| {
                if ui.button("New Game   F2").clicked() {
                    self.new_game();
                    ui.close_menu();
                }
                if ui.button("Undo Move   Ctrl+Z").clicked() {
                    self.undo_move();
                    ui.close_menu();
                }
                if ui.button("Hint   H").clicked() {
                    if self.is_human_turn() {
                        self.spawn_search(Difficulty::RoyalOctoKing, true);
                    }
                    ui.close_menu();
                }
                if ui.button("Resign").clicked() {
                    if !self.outcome.is_over() {
                        let winner = !self.board.side_to_move();
                        self.outcome = GameOutcome::Resigned { winner };
                        self.cancel_search();
                        self.record_outcome_once(ctx);
                        self.gameover_open = true;
                        self.status_note = self.outcome_message();
                    }
                    ui.close_menu();
                }
                classic_separator(ui);
                if ui.button("Copy FEN").clicked() {
                    let fen = self.board.to_string();
                    match ctx.clipboard_set_text(&fen) {
                        Ok(()) => self.status_note = "Copied FEN to clipboard.".to_string(),
                        Err(e) => self.status_note = format!("Clipboard error: {e}"),
                    }
                    ui.close_menu();
                }
                if ui.button("Statistics...").clicked() {
                    self.stats_open = true;
                    ui.close_menu();
                }
            });

            ui.menu_button("Difficulty", |ui| {
                for diff in Difficulty::ALL {
                    if ui
                        .selectable_label(self.prefs.difficulty == diff, diff.label())
                        .clicked()
                    {
                        self.prefs.difficulty = diff;
                        self.save_prefs(ctx);
                        self.status_note = format!("OctoKing set to {}.", diff.label());
                        ui.close_menu();
                    }
                }
            });

            ui.menu_button("Options", |ui| {
                ui.label(RichText::new("Play Mode").strong().small());
                for mode in [
                    PlayMode::VsOctopusWhite,
                    PlayMode::VsOctopusBlack,
                    PlayMode::TwoPlayer,
                ] {
                    if ui
                        .selectable_label(self.prefs.play_mode == mode, mode.label())
                        .clicked()
                    {
                        self.prefs.play_mode = mode;
                        self.save_prefs(ctx);
                        self.new_game();
                        ui.close_menu();
                    }
                }
                classic_separator(ui);
                ui.label(RichText::new("Board Theme").strong().small());
                for theme in BoardTheme::ALL {
                    if ui
                        .selectable_label(self.prefs.board_theme == theme, theme.label())
                        .clicked()
                    {
                        self.prefs.board_theme = theme;
                        self.save_prefs(ctx);
                        ui.close_menu();
                    }
                }
                classic_separator(ui);
                if ui
                    .checkbox(&mut self.prefs.show_legal_moves, "Show Legal Moves")
                    .changed()
                {
                    self.save_prefs(ctx);
                }
                if ui
                    .checkbox(&mut self.prefs.show_coords, "Show Coordinates (a-h / 1-8)")
                    .changed()
                {
                    self.save_prefs(ctx);
                }
                if ui.button("Flip Board").clicked() {
                    self.flipped = !self.flipped;
                    ui.close_menu();
                }
            });

            ui.menu_button("Help", |ui| {
                if ui.button("How to Play / Engine Info...").clicked() {
                    self.help_open = true;
                    ui.close_menu();
                }
                classic_separator(ui);
                if ui.button("Credits & About OctoKing").clicked() {
                    ctx.push_command(ModuleCommand::ShowCredits);
                    ui.close_menu();
                }
            });
        });

        classic_toolbar_strip(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if classic_button(ui, "New (F2)").clicked() {
                    self.new_game();
                }
                if ui
                    .add_enabled(!self.history.is_empty(), egui::Button::new("Undo"))
                    .clicked()
                {
                    self.undo_move();
                }
                if ui
                    .add_enabled(
                        self.is_human_turn() && self.search.is_none(),
                        egui::Button::new("Hint (H)"),
                    )
                    .clicked()
                {
                    self.spawn_search(Difficulty::RoyalOctoKing, true);
                }
                if classic_toggle_button(ui, "Flip", self.flipped).clicked() {
                    self.flipped = !self.flipped;
                }
                ui.separator();
                ui.label(RichText::new("AI:").small());
                egui::ComboBox::from_id_salt("chess_diff_combo")
                    .selected_text(self.prefs.difficulty.short_label())
                    .width(126.0)
                    .show_ui(ui, |ui| {
                        for diff in Difficulty::ALL {
                            if ui
                                .selectable_value(&mut self.prefs.difficulty, diff, diff.label())
                                .changed()
                            {
                                self.save_prefs(ctx);
                                self.status_note = format!("OctoKing set to {}.", diff.label());
                            }
                        }
                    });
                ui.separator();
                egui::ComboBox::from_id_salt("chess_mode_combo")
                    .selected_text(self.prefs.play_mode.label())
                    .width(106.0)
                    .show_ui(ui, |ui| {
                        for mode in [
                            PlayMode::VsOctopusWhite,
                            PlayMode::VsOctopusBlack,
                            PlayMode::TwoPlayer,
                        ] {
                            if ui
                                .selectable_value(&mut self.prefs.play_mode, mode, mode.label())
                                .changed()
                            {
                                self.save_prefs(ctx);
                                self.new_game();
                            }
                        }
                    });
                if classic_button(ui, "Stats").clicked() {
                    self.stats_open = true;
                }
            });
        });
    }

    fn render_board(
        &mut self,
        ui: &mut Ui,
        max_side: f32,
        time_secs: f64,
        ctx: &mut ServiceContext,
    ) {
        let palette = active_palette(ui.ctx());
        let coord_pad = if self.prefs.show_coords { 20.0 } else { 4.0 };
        let board_side = (max_side - coord_pad - 16.0).max(240.0);

        let (outer_frame, resp) = ui.allocate_exact_size(
            Vec2::splat(board_side + coord_pad + 6.0),
            Sense::click_and_drag(),
        );
        let outer = outer_frame.shrink(3.0);
        ui.painter()
            .rect_filled(outer_frame, CornerRadius::ZERO, palette.panel_bg);
        draw_bevel_rect(ui.painter(), outer_frame, false, &palette);
        let board_rect = Rect::from_min_size(
            Pos2::new(outer.left() + coord_pad, outer.top()),
            Vec2::splat(board_side),
        );
        let sq_sz = board_side / 8.0;
        let p = ui.painter();

        // Legal move targets for selected/dragged piece
            let active_src = self.dragging_from.or(self.selected_sq);
            let targets: Vec<Square> = if self.prefs.show_legal_moves {
                if let Some(src) = active_src {
                    legal_moves(&self.board)
                        .into_iter()
                        .filter(|m| m.from == src)
                        .map(|m| display_dest_square(&self.board, m))
                        .collect()
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            };

            let last_mv = self
                .history
                .last()
                .map(|h| (h.mv.from, display_dest_square(&h.board_before, h.mv)));
            let in_check_king = if !self.board.checkers().is_empty() {
                Some(self.board.king(self.board.side_to_move()))
            } else {
                None
            };

            // Paint 64 squares + highlights
            for row in 0..8 {
                for col in 0..8 {
                    let (file_idx, rank_idx) = if self.flipped {
                        (7 - col, row)
                    } else {
                        (col, 7 - row)
                    };
                    let sq = Square::new(File::ALL[file_idx], Rank::ALL[rank_idx]);
                    let r = Rect::from_min_size(
                        Pos2::new(
                            board_rect.left() + col as f32 * sq_sz,
                            board_rect.top() + row as f32 * sq_sz,
                        ),
                        Vec2::splat(sq_sz),
                    );
                    let is_light = (file_idx + rank_idx) % 2 == 1;
                    let base_col = if is_light {
                        self.prefs.board_theme.light_square()
                    } else {
                        self.prefs.board_theme.dark_square()
                    };
                    p.rect_filled(r, CornerRadius::ZERO, base_col);

                    if let Some((lf, lt)) = last_mv {
                        if sq == lf || sq == lt {
                            p.rect_filled(
                                r,
                                CornerRadius::ZERO,
                                Color32::from_rgba_unmultiplied(245, 222, 65, 95),
                            );
                        }
                    }
                    if let Some((hf, ht, _)) = self.hint_move.as_ref() {
                        if sq == *hf || sq == *ht {
                            p.rect_filled(
                                r,
                                CornerRadius::ZERO,
                                Color32::from_rgba_unmultiplied(40, 210, 235, 110),
                            );
                        }
                    }
                    if active_src == Some(sq) {
                        p.rect_stroke(
                            r.shrink(2.0),
                            CornerRadius::ZERO,
                            Stroke::new(3.0_f32, Color32::from_rgb(20, 170, 90)),
                            StrokeKind::Inside,
                        );
                    }
                    if in_check_king == Some(sq) {
                        p.rect_filled(
                            r,
                            CornerRadius::ZERO,
                            Color32::from_rgba_unmultiplied(220, 40, 40, 145),
                        );
                    }
                }
            }

            // Crisp border around the 8x8 board
            p.rect_stroke(
                board_rect,
                CornerRadius::ZERO,
                Stroke::new(1.5_f32, Color32::from_rgb(32, 32, 36)),
                StrokeKind::Outside,
            );

            // Edge coordinates (ranks 1..8 left, files a..h bottom)
            if self.prefs.show_coords {
                for i in 0..8 {
                    let rank_ch = if self.flipped {
                        (b'1' + i as u8) as char
                    } else {
                        (b'8' - i as u8) as char
                    };
                    p.text(
                        Pos2::new(
                            outer.left() + coord_pad * 0.5,
                            board_rect.top() + (i as f32 + 0.5) * sq_sz,
                        ),
                        Align2::CENTER_CENTER,
                        rank_ch,
                        FontId::monospace(11.0),
                        palette.text_primary,
                    );
                    let file_ch = if self.flipped {
                        (b'h' - i as u8) as char
                    } else {
                        (b'a' + i as u8) as char
                    };
                    p.text(
                        Pos2::new(
                            board_rect.left() + (i as f32 + 0.5) * sq_sz,
                            board_rect.bottom() + coord_pad * 0.52,
                        ),
                        Align2::CENTER_CENTER,
                        file_ch,
                        FontId::monospace(11.0),
                        palette.text_primary,
                    );
                }
            }

            // Draw pieces (skip currently dragged piece so it floats under cursor)
            for sq in Square::ALL {
                if self.dragging_from == Some(sq) {
                    continue;
                }
                if let (Some(piece), Some(color)) =
                    (self.board.piece_on(sq), self.board.color_on(sq))
                {
                    let r = self.square_rect(board_rect, sq);
                    draw_piece(p, r.shrink(sq_sz * 0.05), piece, color);
                }
            }

            // Draw legal move hints (dots for quiet moves, rings for captures)
            for dst in &targets {
                let r = self.square_rect(board_rect, *dst);
                let occupied = self.board.piece_on(*dst).is_some();
                if occupied {
                    p.circle_stroke(
                        r.center(),
                        sq_sz * 0.43,
                        Stroke::new((sq_sz * 0.08).max(2.5), Color32::from_rgba_unmultiplied(20, 145, 70, 185)),
                    );
                } else {
                    p.circle_filled(
                        r.center(),
                        sq_sz * 0.16,
                        Color32::from_rgba_unmultiplied(20, 145, 70, 175),
                    );
                }
            }

            // Handle drag-and-drop & click-to-move
            if self.is_human_turn() {
                let side_to_move = self.board.side_to_move();

                if resp.drag_started() {
                    if let Some(pos) = resp
                        .interact_pointer_pos()
                        .or_else(|| ui.input(|i| i.pointer.press_origin()))
                    {
                        if let Some(sq) = self.square_at(board_rect, pos) {
                            if self.board.color_on(sq) == Some(side_to_move) {
                                self.dragging_from = Some(sq);
                                self.selected_sq = Some(sq);
                            }
                        }
                    }
                }

                if resp.drag_stopped() {
                    if let Some(from) = self.dragging_from.take() {
                        if let Some(pos) = ui.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.latest_pos())) {
                            if let Some(to_sq) = self.square_at(board_rect, pos) {
                                if to_sq != from {
                                    self.try_user_move(from, to_sq, time_secs, ctx);
                                }
                            }
                        }
                    }
                }

                if resp.clicked() {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        if let Some(sq) = self.square_at(board_rect, pos) {
                            if let Some(sel) = self.selected_sq {
                                if sel == sq {
                                    self.selected_sq = None;
                                } else if self.board.color_on(sq) == Some(side_to_move) {
                                    // Clicking own rook while king selected castles if legal
                                    let is_castle_click = self.board.piece_on(sel) == Some(Piece::King)
                                        && self.board.piece_on(sq) == Some(Piece::Rook)
                                        && legal_moves(&self.board)
                                            .into_iter()
                                            .any(|m| m.from == sel && m.to == sq);
                                    if is_castle_click {
                                        self.try_user_move(sel, sq, time_secs, ctx);
                                    } else {
                                        self.selected_sq = Some(sq);
                                    }
                                } else {
                                    self.try_user_move(sel, sq, time_secs, ctx);
                                }
                            } else if self.board.color_on(sq) == Some(side_to_move) {
                                self.selected_sq = Some(sq);
                            }
                        }
                    }
                }
            } else {
                self.dragging_from = None;
            }

            // Floating dragged piece rendered cleanly on top
            if let Some(from) = self.dragging_from {
                if let (Some(piece), Some(color), Some(cursor)) = (
                    self.board.piece_on(from),
                    self.board.color_on(from),
                    ui.input(|i| i.pointer.latest_pos()),
                ) {
                    let fg = ui.ctx().layer_painter(egui::LayerId::new(
                        Order::Tooltip,
                        Id::new("chess_drag_piece"),
                    ));
                    let drag_r = Rect::from_center_size(cursor, Vec2::splat(sq_sz * 1.05));
                    draw_piece(&fg, drag_r, piece, color);
                }
            }
    }

    fn render_side_panel(
        &mut self,
        ui: &mut Ui,
        panel_h: f32,
        time_secs: f64,
        ctx: &mut ServiceContext,
    ) {
        let palette = active_palette(ui.ctx());
        let mood = self.current_mood(time_secs);
        let (white_caps, black_caps, mat_diff) = captured_material(&self.board);

        let top_is_black = !self.flipped;
        let top_label = match self.prefs.play_mode {
            PlayMode::VsOctopusWhite => format!("OctoKing ({})", self.prefs.difficulty.short_label()),
            PlayMode::VsOctopusBlack => {
                if top_is_black {
                    "You (Black)".to_string()
                } else {
                    format!("OctoKing ({})", self.prefs.difficulty.short_label())
                }
            }
            PlayMode::TwoPlayer => {
                if top_is_black {
                    "Black Player".to_string()
                } else {
                    "White Player".to_string()
                }
            }
        };
        let bot_label = match self.prefs.play_mode {
            PlayMode::VsOctopusWhite => "You (White)".to_string(),
            PlayMode::VsOctopusBlack => {
                if top_is_black {
                    format!("OctoKing ({})", self.prefs.difficulty.short_label())
                } else {
                    "You (Black)".to_string()
                }
            }
            PlayMode::TwoPlayer => {
                if top_is_black {
                    "White Player".to_string()
                } else {
                    "Black Player".to_string()
                }
            }
        };

        // Purple Octopus Opponent Card
        bevel_frame_sunken(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let portrait_h = 132.0;
            let (p_rect, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width().max(160.0), portrait_h),
                Sense::hover(),
            );
            draw_octopus_portrait(ui, p_rect, mood, time_secs);
            ui.add_space(4.0);
            ui.label(
                RichText::new("OctoKing — Purple Octopus AI")
                    .strong()
                    .color(palette.text_primary),
            );
            let quip = mood.quip(self.prefs.difficulty, self.quip_tick);
            egui::Frame::new()
                .fill(Color32::from_rgb(255, 252, 224))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(130, 120, 90)))
                .inner_margin(egui::Margin::symmetric(8, 5))
                .corner_radius(CornerRadius::same(4))
                .show(ui, |ui| {
                    ui.set_min_width((ui.available_width() - 4.0).max(120.0));
                    ui.label(RichText::new(quip).small().color(Color32::from_rgb(30, 26, 20)));
                });
        });

        ui.add_space(4.0);

        // Top side captured bar
        let (top_caps, top_adv) = if top_is_black {
            (&black_caps, (-mat_diff).max(0))
        } else {
            (&white_caps, mat_diff.max(0))
        };
        render_captured_strip(ui, &top_label, top_caps, !top_is_black, top_adv);

        ui.add_space(4.0);

        // Move History ScrollArea (fills remaining panel height cleanly)
        let hist_h = (panel_h - 368.0).max(96.0);
        ui.label(RichText::new("Move History").strong().small());
        bevel_frame_sunken(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ScrollArea::vertical()
                .id_salt("chess_move_history")
                .max_height(hist_h)
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if self.history.is_empty() {
                        ui.label(
                            RichText::new("No moves yet.")
                                .small()
                                .color(palette.text_muted),
                        );
                    } else {
                        for (pair_idx, chunk) in self.history.chunks(2).enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("{:>2}.", pair_idx + 1))
                                        .monospace()
                                        .small()
                                        .color(palette.text_muted),
                                );
                                ui.label(RichText::new(&chunk[0].san).monospace().small().strong());
                                if let Some(b_mv) = chunk.get(1) {
                                    ui.add_space(10.0);
                                    ui.label(RichText::new(&b_mv.san).monospace().small());
                                }
                            });
                        }
                    }
                });
        });

        ui.add_space(4.0);

        // Bottom side captured bar
        let (bot_caps, bot_adv) = if top_is_black {
            (&white_caps, mat_diff.max(0))
        } else {
            (&black_caps, (-mat_diff).max(0))
        };
        render_captured_strip(ui, &bot_label, bot_caps, top_is_black, bot_adv);

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if classic_button(ui, "Copy FEN").clicked() {
                let fen = self.board.to_string();
                match ctx.clipboard_set_text(&fen) {
                    Ok(()) => self.status_note = "Copied FEN to clipboard.".to_string(),
                    Err(e) => self.status_note = format!("Clipboard error: {e}"),
                }
            }
            if let Some(cp) = self.last_score_cp {
                let eval_str = if self.last_from_book {
                    "Book move".to_string()
                } else {
                    format!(
                        "Eval {:+.1} (d{}, {}n)",
                        cp as f32 / 100.0,
                        self.last_depth,
                        self.last_nodes
                    )
                };
                ui.label(RichText::new(eval_str).monospace().small().color(palette.text_muted));
            }
        });
    }

    fn render_modals(&mut self, egui_ctx: &egui::Context, base_id: Id, time_secs: f64, ctx: &mut ServiceContext) {
        // Pawn Promotion Modal
        if let Some(promo) = self.pending_promo.as_ref() {
            let from = promo.from;
            let to = promo.to;
            let color = self.board.side_to_move();
            let mut chosen: Option<Piece> = None;
            egui::Window::new("Promote Pawn")
                .id(base_id.with("chess_promo_dlg"))
                .collapsible(false)
                .resizable(false)
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(egui_ctx, |ui| {
                    ui.label("Choose a piece to promote to:");
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        for piece in [Piece::Queen, Piece::Rook, Piece::Bishop, Piece::Knight] {
                            let (r, resp) = ui.allocate_exact_size(Vec2::splat(58.0), Sense::click());
                            ui.painter().rect_filled(
                                r,
                                CornerRadius::same(3),
                                if resp.hovered() {
                                    Color32::from_rgb(225, 215, 245)
                                } else {
                                    Color32::from_rgb(236, 233, 216)
                                },
                            );
                            ui.painter().rect_stroke(
                                r,
                                CornerRadius::same(3),
                                Stroke::new(1.5_f32, Color32::from_rgb(80, 70, 95)),
                                StrokeKind::Inside,
                            );
                            draw_piece(ui.painter(), r.shrink(4.0), piece, color);
                            if resp.clicked() {
                                chosen = Some(piece);
                            }
                        }
                    });
                });
            if let Some(piece) = chosen {
                let mv = Move {
                    from,
                    to,
                    promotion: Some(piece),
                };
                self.pending_promo = None;
                self.apply_move(mv, time_secs, ctx);
            }
        }

        // Game Over Modal
        if self.gameover_open && self.outcome.is_over() {
            let mut open = self.gameover_open;
            let mut rematch = false;
            let msg = self.outcome_message();
            egui::Window::new("Game Over")
                .id(base_id.with("chess_gameover_dlg"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(egui_ctx, |ui| {
                    ui.set_min_width(280.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(&msg).strong().size(16.0));
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(self.current_mood(time_secs).quip(self.prefs.difficulty, self.quip_tick))
                                .italics(),
                        );
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if classic_button(ui, "Play Again (F2)").clicked() {
                                rematch = true;
                            }
                            if classic_button(ui, "Review Board").clicked() {
                                self.gameover_open = false;
                            }
                        });
                    });
                });
            if !open {
                self.gameover_open = false;
            }
            if rematch {
                self.new_game();
            }
        }

        // Statistics Modal
        if self.stats_open {
            let mut open = self.stats_open;
            let mut reset = false;
            egui::Window::new("OctoKing Chess Statistics")
                .id(base_id.with("chess_stats_dlg"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(egui_ctx, |ui| {
                    ui.set_min_width(360.0);
                    egui::Grid::new(base_id.with("chess_stats_grid"))
                        .striped(true)
                        .min_col_width(54.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new("Difficulty").strong());
                            ui.label(RichText::new("Wins").strong());
                            ui.label(RichText::new("Losses").strong());
                            ui.label(RichText::new("Draws").strong());
                            ui.end_row();
                            for diff in Difficulty::ALL {
                                let st = &self.prefs.stats[diff.index()];
                                ui.label(diff.short_label());
                                ui.label(format!("{}", st.wins));
                                ui.label(format!("{}", st.losses));
                                ui.label(format!("{}", st.draws));
                                ui.end_row();
                            }
                        });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if classic_button(ui, "Reset Stats").clicked() {
                            reset = true;
                        }
                        if classic_button(ui, "Close").clicked() {
                            self.stats_open = false;
                        }
                    });
                });
            if !open {
                self.stats_open = false;
            }
            if reset {
                self.prefs.stats = Default::default();
                self.save_prefs(ctx);
            }
        }

        // Engine Info / How to Play Modal
        if self.help_open {
            let mut open = self.help_open;
            egui::Window::new("How to Play & Engine Info")
                .id(base_id.with("chess_help_dlg"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(egui_ctx, |ui| {
                    ui.set_max_width(420.0);
                    ui.label(RichText::new("OctoKing Chess").strong());
                    ui.label("Click a piece and click its target square, OR drag and drop any piece. Full chess rules apply: castling, en passant, promotion, checkmate, stalemate, 50-move rule, insufficient material, and threefold repetition.");
                    ui.add_space(6.0);
                    ui.label(RichText::new("Shortcuts:").strong());
                    ui.label("  F2: New Game  |  Ctrl+Z: Undo  |  H: Smart Hint");
                    ui.add_space(6.0);
                    ui.label(RichText::new("Open-Source Chess Engine:").strong());
                    ui.label("Legal move generation and board representation are powered by cozy-chess (MIT License). AI search runs asynchronously on a background thread using tapered PeSTO evaluation, iterative deepening Negamax + Alpha-Beta pruning, Quiescence search, MVV-LVA ordering, Zobrist Transposition Table, and a classic opening book across 5 difficulty levels.");
                    ui.add_space(8.0);
                    if classic_button(ui, "Close").clicked() {
                        self.help_open = false;
                    }
                });
            if !open {
                self.help_open = false;
            }
        }
    }
}

fn render_captured_strip(
    ui: &mut Ui,
    label: &str,
    captured: &[Piece],
    captured_color_is_white: bool,
    advantage: i32,
) {
    let col = if captured_color_is_white {
        Color::White
    } else {
        Color::Black
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).strong().small());
        if advantage > 0 {
            ui.label(RichText::new(format!("+{advantage}")).small().strong());
        }
    });
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(120.0), 20.0), Sense::hover());
    let mut x = r.left();
    for piece in captured.iter().take(12) {
        let icon_r = Rect::from_min_size(Pos2::new(x, r.top()), Vec2::splat(18.0));
        draw_piece(ui.painter(), icon_r, *piece, col);
        x += 14.0;
    }
}

impl OctoModule for ChessModule {
    fn meta(&self) -> ModuleMeta {
        ModuleMeta {
            id: "chess",
            name: "OctoKing Chess",
            description: "Classic '98 chess powered by cozy-chess with 5 difficulties vs the Purple Octopus.",
            category: ModuleCategory::Games,
            icon: IconId::Chess,
            default_size: [920.0, 660.0],
            supported_extensions: &[],
        }
    }

    fn on_init(&mut self, ctx: &mut ServiceContext) {
        self.ensure_initialized(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut ServiceContext) {
        self.ensure_initialized(ctx);
        let time_secs = ui.input(|i| i.time);
        self.poll_engine(time_secs, ctx);

        if !ui.ctx().wants_keyboard_input() {
            let (new_g, undo, hint) = ui.ctx().input_mut(|i| {
                (
                    i.consume_key(Modifiers::NONE, Key::F2),
                    i.consume_key(Modifiers::COMMAND, Key::Z),
                    i.consume_key(Modifiers::NONE, Key::H),
                )
            });
            if new_g {
                self.new_game();
            }
            if undo {
                self.undo_move();
            }
            if hint && self.is_human_turn() && self.search.is_none() {
                self.spawn_search(Difficulty::RoyalOctoKing, true);
            }
        }

        let base_id = ui.id();
        let palette = active_palette(ui.ctx());

        egui::TopBottomPanel::top(base_id.with("chess_top"))
            .frame(egui::Frame::new().fill(palette.panel_bg).inner_margin(0))
            .show_inside(ui, |ui| {
                self.render_menu_and_toolbar(ui, ctx);
            });

        egui::TopBottomPanel::bottom(base_id.with("chess_bottom"))
            .frame(egui::Frame::new().fill(palette.panel_bg).inner_margin(0))
            .show_inside(ui, |ui| {
                let turn_lbl = if self.outcome.is_over() {
                    "Game Over"
                } else if self.board.side_to_move() == Color::White {
                    "Turn: White"
                } else {
                    "Turn: Black"
                };
                let mv_lbl = format!("Ply: {}", self.history.len());
                classic_status_bar(ui, |ui| {
                    classic_status_pane(ui, turn_lbl, 92.0);
                    classic_status_pane(ui, self.prefs.difficulty.short_label(), 126.0);
                    classic_status_pane(ui, &mv_lbl, 68.0);
                    let rem = (ui.available_width() - 4.0).max(80.0);
                    classic_status_pane(ui, &self.status_note, rem);
                });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(palette.panel_bg).inner_margin(egui::Margin::symmetric(8, 6)))
            .show_inside(ui, |ui| {
                let total_w = ui.available_width();
                let total_h = ui.available_height().max(320.0);
                let side_w = 278.0_f32.min((total_w * 0.34).max(230.0));
                let board_area_w = (total_w - side_w - 14.0).max(260.0);
                let max_board_side = board_area_w.min(total_h).max(260.0);
                let origin = ui.cursor().min;

                let board_col_rect = Rect::from_min_size(origin, Vec2::new(board_area_w, total_h));
                let mut board_col = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(board_col_rect)
                        .layout(egui::Layout::top_down(Align::Center)),
                );
                self.render_board(&mut board_col, max_board_side, time_secs, ctx);

                let side_col_rect = Rect::from_min_size(
                    Pos2::new(origin.x + board_area_w + 14.0, origin.y),
                    Vec2::new(side_w, total_h),
                );
                let mut side_col = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(side_col_rect)
                        .layout(egui::Layout::top_down(Align::LEFT)),
                );
                self.render_side_panel(&mut side_col, total_h, time_secs, ctx);

                ui.allocate_rect(
                    Rect::from_min_size(origin, Vec2::new(total_w, total_h)),
                    Sense::hover(),
                );
            });

        self.render_modals(&ctx.egui_ctx.clone(), base_id, time_secs, ctx);
    }

    fn on_shutdown(&mut self) {
        self.cancel_search();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chess_prefs_serde_round_trip() {
        let mut p = ChessPrefs {
            difficulty: Difficulty::DeepSeaMaster,
            play_mode: PlayMode::VsOctopusBlack,
            board_theme: BoardTheme::TournamentGreen,
            ..Default::default()
        };
        p.stats[4].wins = 3;
        p.stats[4].losses = 1;
        let json = serde_json::to_string(&p).unwrap();
        let back: ChessPrefs = serde_json::from_str(&json).unwrap();
        assert_eq!(back.difficulty, Difficulty::DeepSeaMaster);
        assert_eq!(back.play_mode, PlayMode::VsOctopusBlack);
        assert_eq!(back.board_theme, BoardTheme::TournamentGreen);
        assert_eq!(back.stats[4].wins, 3);
        assert_eq!(back.stats[4].losses, 1);
    }
}
