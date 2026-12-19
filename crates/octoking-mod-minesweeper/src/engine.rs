use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::prefs::DifficultyPreset;

pub const MIN_WIDTH: usize = 9;
pub const MAX_WIDTH: usize = 30;
pub const MIN_HEIGHT: usize = 9;
pub const MAX_HEIGHT: usize = 24;
pub const MIN_MINES: usize = 10;

static SEED_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoardConfig {
    pub width: usize,
    pub height: usize,
    pub mines: usize,
}

impl BoardConfig {
    pub fn beginner() -> Self {
        Self {
            width: 9,
            height: 9,
            mines: 10,
        }
    }

    pub fn intermediate() -> Self {
        Self {
            width: 16,
            height: 16,
            mines: 40,
        }
    }

    pub fn expert() -> Self {
        Self {
            width: 30,
            height: 16,
            mines: 99,
        }
    }

    pub fn max_mines(width: usize, height: usize) -> usize {
        width.saturating_sub(1).saturating_mul(height.saturating_sub(1))
    }

    pub fn clamped(width: usize, height: usize, mines: usize) -> Self {
        let w = width.clamp(MIN_WIDTH, MAX_WIDTH);
        let h = height.clamp(MIN_HEIGHT, MAX_HEIGHT);
        let max_m = Self::max_mines(w, h).max(MIN_MINES);
        let m = mines.clamp(MIN_MINES, max_m);
        Self {
            width: w,
            height: h,
            mines: m,
        }
    }

    pub fn total_cells(&self) -> usize {
        self.width * self.height
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CellMark {
    #[default]
    None,
    Flag,
    Question,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Cell {
    pub is_mine: bool,
    pub adjacent_mines: u8,
    pub revealed: bool,
    pub mark: CellMark,
    pub exploded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameStatus {
    Ready,
    Playing,
    Won,
    Lost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmileyMood {
    Happy,
    Nervous,
    Cool,
    Dead,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevealResult {
    Ignored,
    Safe(usize),
    HitMine,
    Won,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HintReason {
    SatisfiedNeighbor,
    SafeUnrevealed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HintResult {
    pub x: usize,
    pub y: usize,
    pub reason: HintReason,
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn gen_range(&mut self, upper: usize) -> usize {
        if upper <= 1 {
            return 0;
        }
        (self.next_u64() as usize) % upper
    }
}

pub fn fresh_seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0xA5A5_5A5A_1234_5678);
    let seq = SEED_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u64(nanos);
    hasher.write_u64(seq);
    hasher.finish() ^ nanos.rotate_left(17)
}

pub struct GameEngine {
    pub preset: DifficultyPreset,
    pub config: BoardConfig,
    pub cells: Vec<Cell>,
    pub status: GameStatus,
    pub mines_generated: bool,
    pub revealed_safe_count: usize,
    pub flagged_count: usize,
    pub used_hint: bool,
    pub hint_cell: Option<(usize, usize)>,
    pub hint_set_at: Option<Instant>,
    pub start_time: Option<Instant>,
    pub elapsed_frozen_secs: f64,
    pub status_message: String,
}

impl GameEngine {
    pub fn new(preset: DifficultyPreset, config: BoardConfig) -> Self {
        let clamped = BoardConfig::clamped(config.width, config.height, config.mines);
        let total = clamped.total_cells();
        Self {
            preset,
            config: clamped,
            cells: vec![Cell::default(); total],
            status: GameStatus::Ready,
            mines_generated: false,
            revealed_safe_count: 0,
            flagged_count: 0,
            used_hint: false,
            hint_cell: None,
            hint_set_at: None,
            start_time: None,
            elapsed_frozen_secs: 0.0,
            status_message: "Click any tile to start.".to_string(),
        }
    }

    pub fn restart(&mut self) {
        *self = Self::new(self.preset, self.config);
    }

    #[inline]
    pub fn in_bounds(&self, x: isize, y: isize) -> bool {
        x >= 0 && y >= 0 && (x as usize) < self.config.width && (y as usize) < self.config.height
    }

    #[inline]
    pub fn idx(&self, x: usize, y: usize) -> usize {
        y * self.config.width + x
    }

    pub fn cell(&self, x: usize, y: usize) -> &Cell {
        &self.cells[self.idx(x, y)]
    }

    pub fn for_each_neighbor(&self, x: usize, y: usize, mut f: impl FnMut(usize, usize)) {
        for dy in -1..=1_isize {
            for dx in -1..=1_isize {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let nx = x as isize + dx;
                let ny = y as isize + dy;
                if self.in_bounds(nx, ny) {
                    f(nx as usize, ny as usize);
                }
            }
        }
    }

    pub fn generate_mines_with_seed(&mut self, safe_x: usize, safe_y: usize, seed: u64) {
        for c in &mut self.cells {
            c.is_mine = false;
            c.adjacent_mines = 0;
            c.exploded = false;
        }

        let w = self.config.width;
        let h = self.config.height;
        let total = w * h;
        let target_mines = self.config.mines.min(total.saturating_sub(1));

        // Prefer excluding the full 3x3 neighborhood around the first click.
        let mut candidates: Vec<usize> = Vec::with_capacity(total);
        for y in 0..h {
            for x in 0..w {
                let in_safe_zone =
                    x.abs_diff(safe_x) <= 1 && y.abs_diff(safe_y) <= 1;
                if !in_safe_zone {
                    candidates.push(self.idx(x, y));
                }
            }
        }

        // If custom mine density leaves fewer slots than target outside 3x3, exclude only clicked cell.
        if candidates.len() < target_mines {
            candidates.clear();
            let clicked = self.idx(safe_x, safe_y);
            for i in 0..total {
                if i != clicked {
                    candidates.push(i);
                }
            }
        }

        let mut rng = SplitMix64(seed);
        for i in (1..candidates.len()).rev() {
            let j = rng.gen_range(i + 1);
            candidates.swap(i, j);
        }

        for &mine_idx in candidates.iter().take(target_mines) {
            self.cells[mine_idx].is_mine = true;
        }

        self.recompute_adjacencies();
        self.mines_generated = true;
    }

    pub fn recompute_adjacencies(&mut self) {
        let w = self.config.width;
        let h = self.config.height;
        for y in 0..h {
            for x in 0..w {
                let idx = self.idx(x, y);
                if self.cells[idx].is_mine {
                    self.cells[idx].adjacent_mines = 0;
                    continue;
                }
                let mut count = 0u8;
                for dy in -1..=1_isize {
                    for dx in -1..=1_isize {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let nx = x as isize + dx;
                        let ny = y as isize + dy;
                        if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                            let nidx = ny as usize * w + nx as usize;
                            if self.cells[nidx].is_mine {
                                count += 1;
                            }
                        }
                    }
                }
                self.cells[idx].adjacent_mines = count;
            }
        }
    }

    pub fn reveal(&mut self, x: usize, y: usize) -> RevealResult {
        self.reveal_with_seed(x, y, fresh_seed())
    }

    pub fn reveal_with_seed(&mut self, x: usize, y: usize, seed: u64) -> RevealResult {
        if !matches!(self.status, GameStatus::Ready | GameStatus::Playing) {
            return RevealResult::Ignored;
        }
        if x >= self.config.width || y >= self.config.height {
            return RevealResult::Ignored;
        }

        let idx = self.idx(x, y);
        if self.cells[idx].revealed || self.cells[idx].mark == CellMark::Flag {
            return RevealResult::Ignored;
        }

        if !self.mines_generated {
            self.generate_mines_with_seed(x, y, seed);
            self.status = GameStatus::Playing;
            self.start_time = Some(Instant::now());
            self.status_message = "Clear all safe tiles!".to_string();
        }

        self.hint_cell = None;
        self.hint_set_at = None;

        if self.cells[idx].is_mine {
            self.cells[idx].mark = CellMark::None;
            self.cells[idx].exploded = true;
            self.cells[idx].revealed = true;
            self.trigger_loss();
            return RevealResult::HitMine;
        }

        let opened = self.flood_reveal_from(x, y);
        if self.check_win() {
            RevealResult::Won
        } else {
            RevealResult::Safe(opened)
        }
    }

    /// Iterative flood-fill so large empty boards never risk stack overflow.
    fn flood_reveal_from(&mut self, start_x: usize, start_y: usize) -> usize {
        let mut stack = vec![(start_x, start_y)];
        let mut opened = 0usize;
        let w = self.config.width;
        let h = self.config.height;

        while let Some((cx, cy)) = stack.pop() {
            let idx = cy * w + cx;
            if self.cells[idx].revealed || self.cells[idx].mark == CellMark::Flag || self.cells[idx].is_mine {
                continue;
            }
            self.cells[idx].revealed = true;
            self.cells[idx].mark = CellMark::None;
            self.revealed_safe_count += 1;
            opened += 1;

            if self.cells[idx].adjacent_mines == 0 {
                for dy in -1..=1_isize {
                    for dx in -1..=1_isize {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let nx = cx as isize + dx;
                        let ny = cy as isize + dy;
                        if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                            let nidx = ny as usize * w + nx as usize;
                            if !self.cells[nidx].revealed
                                && self.cells[nidx].mark != CellMark::Flag
                                && !self.cells[nidx].is_mine
                            {
                                stack.push((nx as usize, ny as usize));
                            }
                        }
                    }
                }
            }
        }

        opened
    }

    pub fn toggle_mark(&mut self, x: usize, y: usize, marks_enabled: bool) {
        if !matches!(self.status, GameStatus::Ready | GameStatus::Playing) {
            return;
        }
        if x >= self.config.width || y >= self.config.height {
            return;
        }
        let idx = self.idx(x, y);
        if self.cells[idx].revealed {
            return;
        }

        let next = match (self.cells[idx].mark, marks_enabled) {
            (CellMark::None, _) => {
                self.flagged_count += 1;
                CellMark::Flag
            }
            (CellMark::Flag, true) => {
                self.flagged_count = self.flagged_count.saturating_sub(1);
                CellMark::Question
            }
            (CellMark::Flag, false) => {
                self.flagged_count = self.flagged_count.saturating_sub(1);
                CellMark::None
            }
            (CellMark::Question, _) => CellMark::None,
        };
        self.cells[idx].mark = next;
    }

    pub fn is_satisfied_number(&self, x: usize, y: usize) -> bool {
        if x >= self.config.width || y >= self.config.height {
            return false;
        }
        let cell = self.cell(x, y);
        if !cell.revealed || cell.adjacent_mines == 0 {
            return false;
        }
        let mut flags = 0u8;
        self.for_each_neighbor(x, y, |nx, ny| {
            if self.cell(nx, ny).mark == CellMark::Flag {
                flags = flags.saturating_add(1);
            }
        });
        flags == cell.adjacent_mines
    }

    pub fn chord(&mut self, x: usize, y: usize) -> RevealResult {
        if self.status != GameStatus::Playing {
            return RevealResult::Ignored;
        }
        if !self.is_satisfied_number(x, y) {
            return RevealResult::Ignored;
        }

        let mut targets = Vec::new();
        self.for_each_neighbor(x, y, |nx, ny| {
            let n = self.cell(nx, ny);
            if !n.revealed && n.mark != CellMark::Flag {
                targets.push((nx, ny));
            }
        });

        if targets.is_empty() {
            return RevealResult::Ignored;
        }

        self.hint_cell = None;
        self.hint_set_at = None;

        // Check for any mine among unflagged neighbors first so wrong-flag chord reveals hit mine(s).
        let mut hit_mine = false;
        for &(tx, ty) in &targets {
            let idx = self.idx(tx, ty);
            if self.cells[idx].is_mine {
                self.cells[idx].mark = CellMark::None;
                self.cells[idx].exploded = true;
                self.cells[idx].revealed = true;
                hit_mine = true;
            }
        }

        if hit_mine {
            self.trigger_loss();
            return RevealResult::HitMine;
        }

        let mut total_opened = 0usize;
        for (tx, ty) in targets {
            total_opened += self.flood_reveal_from(tx, ty);
        }

        if self.check_win() {
            RevealResult::Won
        } else {
            RevealResult::Safe(total_opened)
        }
    }

    fn trigger_loss(&mut self) {
        self.status = GameStatus::Lost;
        self.freeze_timer();
        for c in &mut self.cells {
            if c.is_mine && c.mark != CellMark::Flag {
                c.revealed = true;
            }
        }
        self.status_message = "Boom! Press F2 or click the smiley to play again.".to_string();
    }

    fn check_win(&mut self) -> bool {
        let safe_total = self.config.total_cells().saturating_sub(self.config.mines);
        if self.revealed_safe_count >= safe_total {
            self.status = GameStatus::Won;
            self.freeze_timer();
            for c in &mut self.cells {
                if c.is_mine && c.mark != CellMark::Flag {
                    c.mark = CellMark::Flag;
                }
            }
            self.flagged_count = self.config.mines;
            let secs = self.elapsed_seconds();
            let suffix = if self.used_hint { " (hint used)" } else { "" };
            self.status_message = format!("You win in {secs}s!{suffix}");
            true
        } else {
            false
        }
    }

    fn freeze_timer(&mut self) {
        if let Some(start) = self.start_time.take() {
            self.elapsed_frozen_secs = start.elapsed().as_secs_f64();
        }
    }

    pub fn remaining_mines(&self) -> i32 {
        self.config.mines as i32 - self.flagged_count as i32
    }

    pub fn elapsed_seconds(&self) -> u32 {
        let raw = match self.status {
            GameStatus::Ready => 0.0,
            GameStatus::Playing => self
                .start_time
                .map_or(self.elapsed_frozen_secs, |s| s.elapsed().as_secs_f64()),
            GameStatus::Won | GameStatus::Lost => self.elapsed_frozen_secs,
        };
        raw.floor().clamp(0.0, 999.0) as u32
    }

    pub fn smiley_mood(&self, holding_tile: bool) -> SmileyMood {
        match self.status {
            GameStatus::Won => SmileyMood::Cool,
            GameStatus::Lost => SmileyMood::Dead,
            GameStatus::Ready | GameStatus::Playing => {
                if holding_tile {
                    SmileyMood::Nervous
                } else {
                    SmileyMood::Happy
                }
            }
        }
    }

    /// Finds a safe cell to highlight for the player. Calling again with the same hint
    /// stays deterministic; caller may choose to reveal on second press.
    pub fn find_hint(&mut self) -> Option<HintResult> {
        if !matches!(self.status, GameStatus::Ready | GameStatus::Playing) {
            return None;
        }

        let result = if !self.mines_generated {
            HintResult {
                x: self.config.width / 2,
                y: self.config.height / 2,
                reason: HintReason::SafeUnrevealed,
            }
        } else {
            self.find_satisfied_hint().or_else(|| self.find_safe_frontier_hint())?
        };

        self.used_hint = true;
        self.hint_cell = Some((result.x, result.y));
        self.hint_set_at = Some(Instant::now());
        self.status_message = match result.reason {
            HintReason::SatisfiedNeighbor => format!(
                "Hint: safe tile at ({}, {}) from satisfied neighbor.",
                result.x + 1,
                result.y + 1
            ),
            HintReason::SafeUnrevealed => {
                format!("Hint: safe tile at ({}, {}).", result.x + 1, result.y + 1)
            }
        };
        Some(result)
    }

    fn find_satisfied_hint(&self) -> Option<HintResult> {
        for y in 0..self.config.height {
            for x in 0..self.config.width {
                if self.is_satisfied_number(x, y) {
                    let mut candidate = None;
                    self.for_each_neighbor(x, y, |nx, ny| {
                        let n = self.cell(nx, ny);
                        if candidate.is_none()
                            && !n.revealed
                            && n.mark != CellMark::Flag
                            && !n.is_mine
                        {
                            candidate = Some((nx, ny));
                        }
                    });
                    if let Some((hx, hy)) = candidate {
                        return Some(HintResult {
                            x: hx,
                            y: hy,
                            reason: HintReason::SatisfiedNeighbor,
                        });
                    }
                }
            }
        }
        None
    }

    fn find_safe_frontier_hint(&self) -> Option<HintResult> {
        let mut fallback = None;
        for y in 0..self.config.height {
            for x in 0..self.config.width {
                let c = self.cell(x, y);
                if c.revealed || c.is_mine || c.mark == CellMark::Flag {
                    continue;
                }
                let mut touches_revealed = false;
                self.for_each_neighbor(x, y, |nx, ny| {
                    if self.cell(nx, ny).revealed {
                        touches_revealed = true;
                    }
                });
                if touches_revealed {
                    return Some(HintResult {
                        x,
                        y,
                        reason: HintReason::SafeUnrevealed,
                    });
                }
                if fallback.is_none() {
                    fallback = Some((x, y));
                }
            }
        }
        fallback.map(|(x, y)| HintResult {
            x,
            y,
            reason: HintReason::SafeUnrevealed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_engine(w: usize, h: usize, mines: usize) -> GameEngine {
        GameEngine::new(DifficultyPreset::Custom, BoardConfig { width: w, height: h, mines })
    }

    #[test]
    fn custom_board_clamping_is_safe() {
        let low = BoardConfig::clamped(1, 2, 0);
        assert_eq!(low.width, MIN_WIDTH);
        assert_eq!(low.height, MIN_HEIGHT);
        assert_eq!(low.mines, MIN_MINES);

        let high = BoardConfig::clamped(100, 99, 9999);
        assert_eq!(high.width, MAX_WIDTH);
        assert_eq!(high.height, MAX_HEIGHT);
        assert_eq!(high.mines, (MAX_WIDTH - 1) * (MAX_HEIGHT - 1));
    }

    #[test]
    fn first_click_3x3_safety_and_exact_mine_count() {
        for seed in [1u64, 42, 1337, 999_999] {
            let mut engine = GameEngine::new(DifficultyPreset::Beginner, BoardConfig::beginner());
            engine.reveal_with_seed(4, 4, seed);

            let actual_mines = engine.cells.iter().filter(|c| c.is_mine).count();
            assert_eq!(actual_mines, 10);

            for dy in -1..=1_isize {
                for dx in -1..=1_isize {
                    let nx = (4 + dx) as usize;
                    let ny = (4 + dy) as usize;
                    assert!(
                        !engine.cell(nx, ny).is_mine,
                        "mine spawned in 3x3 safe zone at ({nx}, {ny}) for seed {seed}"
                    );
                }
            }
            assert_eq!(engine.cell(4, 4).adjacent_mines, 0);
            assert!(engine.cell(4, 4).revealed);
        }
    }

    #[test]
    fn high_density_custom_still_places_exact_mine_count_safely() {
        let cfg = BoardConfig::clamped(9, 9, 64);
        let mut engine = GameEngine::new(DifficultyPreset::Custom, cfg);
        engine.reveal_with_seed(4, 4, 7);
        assert!(!engine.cell(4, 4).is_mine);
        assert_eq!(engine.cells.iter().filter(|c| c.is_mine).count(), 64);
        assert_eq!(engine.status, GameStatus::Playing);
    }

    #[test]
    fn iterative_flood_fill_opens_entire_empty_region_and_detects_win() {
        // Build a 10x10 board with 10 mines packed cleanly in the bottom-right corner.
        let mut engine = empty_engine(10, 10, 10);
        for x in 0..10 {
            let idx = engine.idx(x, 9);
            engine.cells[idx].is_mine = true;
        }
        engine.recompute_adjacencies();
        engine.mines_generated = true;
        engine.status = GameStatus::Playing;

        let res = engine.reveal(0, 0);
        assert_eq!(res, RevealResult::Won);
        assert_eq!(engine.status, GameStatus::Won);
        assert_eq!(engine.revealed_safe_count, 90);
        // All 10 mines auto-flagged on victory.
        assert_eq!(engine.flagged_count, 10);
        assert_eq!(engine.remaining_mines(), 0);
    }

    #[test]
    fn right_click_mark_cycle_respects_setting() {
        let mut engine = GameEngine::new(DifficultyPreset::Beginner, BoardConfig::beginner());
        engine.toggle_mark(0, 0, true);
        assert_eq!(engine.cell(0, 0).mark, CellMark::Flag);
        assert_eq!(engine.remaining_mines(), 9);
        engine.toggle_mark(0, 0, true);
        assert_eq!(engine.cell(0, 0).mark, CellMark::Question);
        assert_eq!(engine.remaining_mines(), 10);
        engine.toggle_mark(0, 0, true);
        assert_eq!(engine.cell(0, 0).mark, CellMark::None);

        engine.toggle_mark(1, 1, false);
        assert_eq!(engine.cell(1, 1).mark, CellMark::Flag);
        engine.toggle_mark(1, 1, false);
        assert_eq!(engine.cell(1, 1).mark, CellMark::None);
    }

    #[test]
    fn chord_success_and_wrong_flag_loss() {
        // Case 1: Correct flag allows chording safe neighbors.
        let mut engine = empty_engine(9, 9, 10);
        let mine_idx = engine.idx(0, 0);
        engine.cells[mine_idx].is_mine = true;
        engine.recompute_adjacencies();
        engine.mines_generated = true;
        engine.status = GameStatus::Playing;

        assert_eq!(engine.reveal(1, 1), RevealResult::Safe(1));
        assert_eq!(engine.cell(1, 1).adjacent_mines, 1);
        engine.toggle_mark(0, 0, true);

        let chord_res = engine.chord(1, 1);
        assert!(matches!(chord_res, RevealResult::Safe(_) | RevealResult::Won));
        assert!(engine.cell(2, 2).revealed);
        assert!(engine.cell(0, 1).revealed);
        assert!(engine.cell(1, 0).revealed);

        // Case 2: Wrong flag causes chord to hit the unflagged mine and lose.
        let mut wrong = empty_engine(9, 9, 10);
        let mine_idx = wrong.idx(0, 0);
        wrong.cells[mine_idx].is_mine = true;
        wrong.recompute_adjacencies();
        wrong.mines_generated = true;
        wrong.status = GameStatus::Playing;

        assert_eq!(wrong.reveal(1, 1), RevealResult::Safe(1));
        wrong.toggle_mark(0, 1, true); // wrong flag!
        assert_eq!(wrong.chord(1, 1), RevealResult::HitMine);
        assert_eq!(wrong.status, GameStatus::Lost);
        assert!(wrong.cell(0, 0).exploded);
        assert!(wrong.cell(0, 0).revealed);
    }

    #[test]
    fn hint_finds_safe_cell_and_marks_used_hint() {
        let mut engine = GameEngine::new(DifficultyPreset::Beginner, BoardConfig::beginner());
        engine.reveal_with_seed(0, 0, 123);
        let hint = engine.find_hint().expect("should find safe hint");
        assert!(engine.used_hint);
        assert!(!engine.cell(hint.x, hint.y).is_mine);
        assert!(!engine.cell(hint.x, hint.y).revealed);
    }
}
