use std::collections::BTreeSet;

use egui::{Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use octoking_ui::theme::active_palette;
use octoking_ui::widgets::{
    bevel_frame_sunken, classic_button, classic_toggle_button, draw_bevel_rect,
};

use crate::rng::SimpleRng;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellState {
    Empty,
    Filled,
    MarkedX,
}

#[derive(Debug, Clone)]
pub struct NonogramPuzzleDef {
    pub id: &'static str,
    pub name: &'static str,
    pub size: usize,
    pub tagline: &'static str,
    pub art: &'static [&'static str],
    pub palette: &'static [(char, [u8; 3])],
}

impl NonogramPuzzleDef {
    pub fn is_filled(&self, r: usize, c: usize) -> bool {
        self.art[r].as_bytes()[c] != b'.'
    }

    pub fn color_at(&self, r: usize, c: usize) -> Color32 {
        let ch = self.art[r].as_bytes()[c] as char;
        for &(key, rgb) in self.palette {
            if key == ch {
                return Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
            }
        }
        Color32::from_rgb(0x1F, 0x3B, 0x82)
    }

    pub fn solution_grid(&self) -> Vec<Vec<bool>> {
        (0..self.size)
            .map(|r| (0..self.size).map(|c| self.is_filled(r, c)).collect())
            .collect()
    }
}

pub const HANDCRAFTED_PUZZLES: &[NonogramPuzzleDef] = &[
    // 1. Heart (5x5)
    NonogramPuzzleDef {
        id: "heart",
        name: "Heart",
        size: 5,
        tagline: "A classic little heart, specially for Tim!",
        art: &[
            ".R.R.",
            "RHRRR",
            "RRRRR",
            ".RRR.",
            "..R..",
        ],
        palette: &[('R', [0xD6, 0x28, 0x28]), ('H', [0xFF, 0x7A, 0x7A])],
    },
    // 2. Crown (5x5)
    NonogramPuzzleDef {
        id: "crown",
        name: "Crown",
        size: 5,
        tagline: "Fit for an OctoKing!",
        art: &[
            "..G..",
            "G.G.G",
            "GGGGG",
            "GRGBG",
            "GGGGG",
        ],
        palette: &[
            ('G', [0xE5, 0xA9, 0x10]),
            ('R', [0xD6, 0x28, 0x28]),
            ('B', [0x1D, 0x5E, 0xC4]),
        ],
    },
    // 3. Smiling Face (5x5)
    NonogramPuzzleDef {
        id: "smile",
        name: "Smiling Face",
        size: 5,
        tagline: "Keep smiling and puzzle on!",
        art: &[
            ".K.K.",
            ".K.K.",
            "..O..",
            "K...K",
            ".KKK.",
        ],
        palette: &[('K', [0x1E, 0x24, 0x2B]), ('O', [0xEB, 0x8A, 0x24])],
    },
    // 4. Coffee Mug (5x5)
    NonogramPuzzleDef {
        id: "mug",
        name: "Coffee Mug",
        size: 5,
        tagline: "Freshly brewed brain fuel.",
        art: &[
            ".S.S.",
            "CCC..",
            "CCCCC",
            "CCC.C",
            "CCCC.",
        ],
        palette: &[('S', [0xA8, 0xB5, 0xC2]), ('C', [0x3B, 0x73, 0x9C])],
    },
    // 5. Octopus (10x10)
    NonogramPuzzleDef {
        id: "octopus",
        name: "Octopus",
        size: 10,
        tagline: "Eight tentacles, one sharp mind!",
        art: &[
            "...PPPP...",
            "..PPLPPP..",
            ".PPPPPPPP.",
            ".PP.PP.PP.",
            ".PPPPPPPP.",
            "..PPLPPP..",
            ".P.PPPP.P.",
            "P.PP..PP.P",
            "P.P.PP.P.P",
            "PP..PP..PP",
        ],
        palette: &[('P', [0x6D, 0x3E, 0xC9]), ('L', [0xA2, 0x7B, 0xEA])],
    },
    // 6. Floppy Disk (10x10)
    NonogramPuzzleDef {
        id: "floppy",
        name: "Floppy Disk",
        size: 10,
        tagline: "Don't forget to save your progress!",
        art: &[
            "BBBBBBBBB.",
            "BS....S.BB",
            "BS....S.BB",
            "BBBBBBBBBB",
            "B........B",
            "B.RRRRRR.B",
            "B........B",
            "B.LLLLLL.B",
            "B........B",
            "BBBBBBBBBB",
        ],
        palette: &[
            ('B', [0x1F, 0x3B, 0x82]),
            ('S', [0xB8, 0xC2, 0xCC]),
            ('R', [0xD6, 0x28, 0x28]),
            ('L', [0x6A, 0x76, 0x86]),
        ],
    },
    // 7. Rocket (10x10)
    NonogramPuzzleDef {
        id: "rocket",
        name: "Rocket",
        size: 10,
        tagline: "3... 2... 1... Liftoff!",
        art: &[
            "....RR....",
            "...RRRR...",
            "..SSSSSS..",
            "..SS..SS..",
            "..SS..SS..",
            "..SSSSSS..",
            ".RSSSSSSR.",
            "RR.SSSS.RR",
            "R...OO...R",
            "....YY....",
        ],
        palette: &[
            ('R', [0xD6, 0x28, 0x28]),
            ('S', [0xA8, 0xB8, 0xCC]),
            ('O', [0xF2, 0x8C, 0x28]),
            ('Y', [0xF5, 0xC7, 0x1A]),
        ],
    },
    // 8. Cat (10x10)
    NonogramPuzzleDef {
        id: "cat",
        name: "Cat",
        size: 10,
        tagline: "Purr-fect deduction!",
        art: &[
            "O.O.......",
            "OOOO....OO",
            "O.OO.....O",
            ".OOO.....O",
            ".OOOOO...O",
            ".OOOOOO.OO",
            ".OOOOOOOO.",
            ".OOOOOOO..",
            ".OO...OO..",
            ".DD...DD..",
        ],
        palette: &[('O', [0xE0, 0x7A, 0x2F]), ('D', [0x9C, 0x4A, 0x1A])],
    },
    // 9. Castle (10x10)
    NonogramPuzzleDef {
        id: "castle",
        name: "Castle",
        size: 10,
        tagline: "A fortress worthy of a master solver.",
        art: &[
            "R.G.GG.G.G",
            "GGGGGGGGGG",
            ".DDDDDDDD.",
            ".D.DDDD.D.",
            ".DDDDDDDD.",
            "GGGGGGGGGG",
            "GGGG..GGGG",
            "GGG....GGG",
            "GGG....GGG",
            "DDDDDDDDDD",
        ],
        palette: &[
            ('G', [0x8A, 0x94, 0xA2]),
            ('D', [0x58, 0x62, 0x70]),
            ('R', [0xC9, 0x2A, 0x2A]),
        ],
    },
    // 10. Music Note (10x10)
    NonogramPuzzleDef {
        id: "music_note",
        name: "Music Note",
        size: 10,
        tagline: "Solving in perfect harmony!",
        art: &[
            "....BBBBBB",
            "...BBBBBBB",
            "...B.....B",
            "...B.....B",
            "...B.....B",
            "...B...PPP",
            ".PPP..PPPP",
            "PPPP..PPPP",
            "PPP....PP.",
            ".P........",
        ],
        palette: &[('B', [0x26, 0x4E, 0xB8]), ('P', [0x6D, 0x3E, 0xC9])],
    },
    // 11. Lightbulb (10x10)
    NonogramPuzzleDef {
        id: "lightbulb",
        name: "Lightbulb",
        size: 10,
        tagline: "A bright idea hits the grid!",
        art: &[
            "...YYYY...",
            "..YYYYYY..",
            ".YY....YY.",
            "YYY.OO.YYY",
            "YYYYYYYYYY",
            ".YYYYYYYY.",
            "...SSSS...",
            "...S..S...",
            "...SSSS...",
            "....DD....",
        ],
        palette: &[
            ('Y', [0xF5, 0xC7, 0x1A]),
            ('O', [0xE8, 0x6F, 0x14]),
            ('S', [0x92, 0x9E, 0xAE]),
            ('D', [0x4A, 0x52, 0x5E]),
        ],
    },
    // 12. Trophy (10x10)
    NonogramPuzzleDef {
        id: "trophy",
        name: "Trophy",
        size: 10,
        tagline: "Champion puzzle solver!",
        art: &[
            "..GGLLGG..",
            "GGGLGGGGGG",
            "G.GLGGGG.G",
            "G.GGGGGG.G",
            ".GGGLGGGG.",
            "..GGGGGG..",
            "...GGGG...",
            "....GG....",
            "...BBBB...",
            "..BBBBBB..",
        ],
        palette: &[
            ('G', [0xE5, 0xA9, 0x10]),
            ('L', [0xFF, 0xDF, 0x5A]),
            ('B', [0x6B, 0x3E, 0x26]),
        ],
    },
];

pub fn compute_clues(line: &[bool]) -> Vec<usize> {
    let mut clues = Vec::new();
    let mut run = 0usize;
    for &cell in line {
        if cell {
            run += 1;
        } else if run > 0 {
            clues.push(run);
            run = 0;
        }
    }
    if run > 0 {
        clues.push(run);
    }
    if clues.is_empty() {
        clues.push(0);
    }
    clues
}

pub fn compute_row_clues(grid: &[Vec<bool>]) -> Vec<Vec<usize>> {
    grid.iter().map(|row| compute_clues(row)).collect()
}

pub fn compute_col_clues(grid: &[Vec<bool>]) -> Vec<Vec<usize>> {
    if grid.is_empty() {
        return Vec::new();
    }
    let cols = grid[0].len();
    (0..cols)
        .map(|c| {
            let col: Vec<bool> = grid.iter().map(|r| r[c]).collect();
            compute_clues(&col)
        })
        .collect()
}

pub fn is_line_satisfied(clue: &[usize], player_line: &[CellState]) -> bool {
    let actual: Vec<bool> = player_line
        .iter()
        .map(|&s| s == CellState::Filled)
        .collect();
    compute_clues(&actual) == clue
}

#[derive(Debug, Clone)]
pub struct ActivePuzzle {
    pub id: Option<&'static str>,
    pub name: String,
    pub tagline: String,
    pub size: usize,
    pub solution: Vec<Vec<bool>>,
    pub colors: Vec<Vec<Color32>>,
    pub row_clues: Vec<Vec<usize>>,
    pub col_clues: Vec<Vec<usize>>,
    pub is_random: bool,
}

impl ActivePuzzle {
    pub fn from_handcrafted(def: &NonogramPuzzleDef) -> Self {
        let solution = def.solution_grid();
        let colors = (0..def.size)
            .map(|r| (0..def.size).map(|c| def.color_at(r, c)).collect())
            .collect();
        let row_clues = compute_row_clues(&solution);
        let col_clues = compute_col_clues(&solution);
        Self {
            id: Some(def.id),
            name: def.name.to_string(),
            tagline: def.tagline.to_string(),
            size: def.size,
            solution,
            colors,
            row_clues,
            col_clues,
            is_random: false,
        }
    }

    pub fn generate_random(size: usize, rng: &mut SimpleRng, serial: u32) -> Self {
        let clamped = if size >= 8 { 10 } else { 5 };
        let random_colors = [
            Color32::from_rgb(0x1F, 0x3B, 0x82),
            Color32::from_rgb(0x2E, 0x7D, 0x5B),
            Color32::from_rgb(0x6D, 0x3E, 0xC9),
            Color32::from_rgb(0xB8, 0x4A, 0x27),
            Color32::from_rgb(0x20, 0x6F, 0x8C),
        ];
        let base_color = random_colors[rng.gen_range(random_colors.len())];
        let alt_color = Color32::from_rgb(
            base_color.r().saturating_add(36),
            base_color.g().saturating_add(36),
            base_color.b().saturating_add(36),
        );

        let mut solution = vec![vec![false; clamped]; clamped];
        // Retry briefly to guarantee every row and column has at least 1 filled cell
        // and total density sits in a fun ~48%-66% range.
        for _ in 0..40 {
            let density_pct = 48 + rng.gen_range(19);
            let mut filled_count = 0usize;
            for row in &mut solution {
                for cell in row.iter_mut() {
                    let on = rng.gen_range(100) < density_pct;
                    *cell = on;
                    if on {
                        filled_count += 1;
                    }
                }
            }
            let total = clamped * clamped;
            let min_fill = total * 4 / 10;
            let max_fill = total * 75 / 100;
            let all_rows_ok = solution.iter().all(|r| r.iter().any(|&v| v));
            let all_cols_ok = (0..clamped).all(|c| solution.iter().any(|r| r[c]));
            if all_rows_ok && all_cols_ok && filled_count >= min_fill && filled_count <= max_fill {
                break;
            }
        }
        // Guarantee no empty row or column even in the extreme case.
        for row in solution.iter_mut().take(clamped) {
            if !row.iter().any(|&v| v) {
                let c = rng.gen_range(clamped);
                row[c] = true;
            }
        }
        for c in 0..clamped {
            if !solution.iter().any(|r| r[c]) {
                let r = rng.gen_range(clamped);
                solution[r][c] = true;
            }
        }

        let colors = (0..clamped)
            .map(|r| {
                (0..clamped)
                    .map(|c| {
                        if (r + c) % 2 == 0 {
                            base_color
                        } else {
                            alt_color
                        }
                    })
                    .collect()
            })
            .collect();
        let row_clues = compute_row_clues(&solution);
        let col_clues = compute_col_clues(&solution);
        Self {
            id: None,
            name: format!("Random {}x{} #{}", clamped, clamped, serial),
            tagline: "Freshly generated classic logic puzzle!".to_string(),
            size: clamped,
            solution,
            colors,
            row_clues,
            col_clues,
            is_random: true,
        }
    }
}

pub struct NonogramState {
    pub current_index: usize,
    pub puzzle: ActivePuzzle,
    pub board: Vec<Vec<CellState>>,
    pub undo_stack: Vec<Vec<Vec<CellState>>>,
    pub solved: bool,
    pub hints_used: usize,
    pub status_message: String,
    pub show_picker: bool,
    random_serial: u32,
    drag_mode: Option<(bool, CellState)>, // (is_right_click, target_state)
    drag_snapshot_saved: bool,
    hover_cell: Option<(usize, usize)>,
}

impl Default for NonogramState {
    fn default() -> Self {
        Self::new()
    }
}

impl NonogramState {
    pub fn new() -> Self {
        let puzzle = ActivePuzzle::from_handcrafted(&HANDCRAFTED_PUZZLES[0]);
        let size = puzzle.size;
        Self {
            current_index: 0,
            puzzle,
            board: vec![vec![CellState::Empty; size]; size],
            undo_stack: Vec::new(),
            solved: false,
            hints_used: 0,
            status_message: "Left-drag fills blocks. Right-drag marks X.".to_string(),
            show_picker: false,
            random_serial: 1,
            drag_mode: None,
            drag_snapshot_saved: false,
            hover_cell: None,
        }
    }

    pub fn load_handcrafted(&mut self, index: usize) {
        let idx = index % HANDCRAFTED_PUZZLES.len();
        self.current_index = idx;
        self.puzzle = ActivePuzzle::from_handcrafted(&HANDCRAFTED_PUZZLES[idx]);
        self.reset_board_internal();
        self.status_message = format!("Loaded '{}' ({}x{}).", self.puzzle.name, self.puzzle.size, self.puzzle.size);
    }

    pub fn load_random(&mut self, size: usize) {
        let mut rng = SimpleRng::from_clock(self.random_serial as u64 + 77);
        let serial = self.random_serial;
        self.random_serial = self.random_serial.wrapping_add(1);
        self.puzzle = ActivePuzzle::generate_random(size, &mut rng, serial);
        self.reset_board_internal();
        self.status_message = format!("Generated {} — have fun!", self.puzzle.name);
    }

    fn reset_board_internal(&mut self) {
        let size = self.puzzle.size;
        self.board = vec![vec![CellState::Empty; size]; size];
        self.undo_stack.clear();
        self.solved = false;
        self.hints_used = 0;
        self.drag_mode = None;
        self.drag_snapshot_saved = false;
    }

    pub fn clear_board(&mut self) {
        if self.solved {
            self.reset_board_internal();
            self.status_message = "Puzzle reset.".to_string();
            return;
        }
        let any_set = self
            .board
            .iter()
            .any(|row| row.iter().any(|&c| c != CellState::Empty));
        if any_set {
            self.push_undo();
            for row in &mut self.board {
                row.fill(CellState::Empty);
            }
            self.status_message = "Board cleared.".to_string();
        }
    }

    fn push_undo(&mut self) {
        self.undo_stack.push(self.board.clone());
        if self.undo_stack.len() > 64 {
            self.undo_stack.remove(0);
        }
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.board = prev;
            self.solved = self.check_all_clues_satisfied();
            self.status_message = "Undid last stroke.".to_string();
            true
        } else {
            self.status_message = "Nothing to undo.".to_string();
            false
        }
    }

    pub fn apply_hint(&mut self, solved_ids: &mut BTreeSet<String>) -> bool {
        if self.solved {
            self.status_message = "Puzzle already solved!".to_string();
            return false;
        }
        let n = self.puzzle.size;
        // First clear a wrongly filled cell or wrong X mark if present.
        for r in 0..n {
            for c in 0..n {
                let truth = self.puzzle.solution[r][c];
                let cell = self.board[r][c];
                if !truth && cell == CellState::Filled {
                    self.push_undo();
                    self.board[r][c] = CellState::MarkedX;
                    self.hints_used += 1;
                    self.status_message = format!("Hint: Row {}, Col {} is empty (marked X).", r + 1, c + 1);
                    return self.check_win(solved_ids);
                }
            }
        }
        // Otherwise fill the first unsolved true cell (prefer rows closer to completion).
        let mut best: Option<(usize, usize, usize)> = None;
        for r in 0..n {
            let mut missing = 0usize;
            for c in 0..n {
                if self.puzzle.solution[r][c] && self.board[r][c] != CellState::Filled {
                    missing += 1;
                }
            }
            if missing > 0 {
                for c in 0..n {
                    if self.puzzle.solution[r][c] && self.board[r][c] != CellState::Filled {
                        if best.is_none_or(|(_, _, m)| missing < m) {
                            best = Some((r, c, missing));
                        }
                        break;
                    }
                }
            }
        }
        if let Some((r, c, _)) = best {
            self.push_undo();
            self.board[r][c] = CellState::Filled;
            self.hints_used += 1;
            self.status_message = format!("Hint: Filled Row {}, Col {}.", r + 1, c + 1);
            return self.check_win(solved_ids);
        }
        // Fallback: clear any remaining wrong X on a true cell.
        for r in 0..n {
            for c in 0..n {
                if self.puzzle.solution[r][c] && self.board[r][c] == CellState::MarkedX {
                    self.push_undo();
                    self.board[r][c] = CellState::Filled;
                    self.hints_used += 1;
                    return self.check_win(solved_ids);
                }
            }
        }
        false
    }

    pub fn check_all_clues_satisfied(&self) -> bool {
        let n = self.puzzle.size;
        for r in 0..n {
            if !is_line_satisfied(&self.puzzle.row_clues[r], &self.board[r]) {
                return false;
            }
        }
        for c in 0..n {
            let col: Vec<CellState> = (0..n).map(|r| self.board[r][c]).collect();
            if !is_line_satisfied(&self.puzzle.col_clues[c], &col) {
                return false;
            }
        }
        true
    }

    fn check_win(&mut self, solved_ids: &mut BTreeSet<String>) -> bool {
        if !self.solved && self.check_all_clues_satisfied() {
            self.solved = true;
            // Mark remaining empty cells cleanly as empty (no stray X needed)
            self.status_message = format!("Solved '{}'!", self.puzzle.name);
            if let Some(id) = self.puzzle.id {
                let inserted = solved_ids.insert(id.to_string());
                return inserted;
            }
        }
        false
    }

    pub fn filled_progress(&self) -> (usize, usize) {
        let mut total = 0usize;
        let mut matched = 0usize;
        for r in 0..self.puzzle.size {
            for c in 0..self.puzzle.size {
                if self.puzzle.solution[r][c] {
                    total += 1;
                    if self.board[r][c] == CellState::Filled {
                        matched += 1;
                    }
                }
            }
        }
        (matched, total)
    }

    /// Renders the Picross tab. Returns `true` if persisted settings changed.
    pub fn ui(&mut self, ui: &mut egui::Ui, solved_ids: &mut BTreeSet<String>) -> bool {
        let mut changed = false;
        let palette = active_palette(ui.ctx());

        // Keyboard shortcut Ctrl+Z for Undo
        if ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Z)) {
            self.undo();
        }

        // Toolbar row
        ui.horizontal_wrapped(|ui| {
            if classic_button(ui, "Puzzle Picker...").clicked() {
                self.show_picker = true;
            }
            if classic_button(ui, "< Prev").clicked() {
                let prev = if self.current_index == 0 {
                    HANDCRAFTED_PUZZLES.len() - 1
                } else {
                    self.current_index - 1
                };
                self.load_handcrafted(prev);
            }
            if classic_button(ui, "Next >").clicked() {
                self.load_handcrafted((self.current_index + 1) % HANDCRAFTED_PUZZLES.len());
            }
            if classic_button(ui, "Rand 5x5").clicked() {
                self.load_random(5);
            }
            if classic_button(ui, "Rand 10x10").clicked() {
                self.load_random(10);
            }
            if classic_button(ui, "Undo").clicked() {
                self.undo();
            }
            if classic_button(ui, "Hint").clicked() && self.apply_hint(solved_ids) {
                changed = true;
            }
            if classic_button(ui, "Clear").clicked() {
                self.clear_board();
            }
        });

        ui.add_space(4.0);

        // Title / Celebration Banner
        if self.solved {
            egui::Frame::new()
                .fill(Color32::from_rgb(0xE8, 0xF5, 0xE9))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x2E, 0x7D, 0x32)))
                .inner_margin(egui::Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_star_icon(ui, 16.0, Color32::from_rgb(0xE5, 0xA9, 0x10));
                        ui.label(
                            egui::RichText::new(format!(
                                "SOLVED: {} ({}x{}) -- {}",
                                self.puzzle.name,
                                self.puzzle.size,
                                self.puzzle.size,
                                self.puzzle.tagline
                            ))
                            .strong()
                            .color(Color32::from_rgb(0x1B, 0x5E, 0x20)),
                        );
                        draw_star_icon(ui, 16.0, Color32::from_rgb(0xE5, 0xA9, 0x10));
                        if classic_button(ui, "Next Puzzle").clicked() {
                            self.load_handcrafted(
                                (self.current_index + 1) % HANDCRAFTED_PUZZLES.len(),
                            );
                        }
                    });
                });
        } else {
            ui.horizontal(|ui| {
                let badge = if self.puzzle.is_random {
                    "Random".to_string()
                } else {
                    format!("#{} of {}", self.current_index + 1, HANDCRAFTED_PUZZLES.len())
                };
                ui.label(
                    egui::RichText::new(format!(
                        "Puzzle {} ({}x{})",
                        badge, self.puzzle.size, self.puzzle.size
                    ))
                    .strong(),
                );
                if let Some(id) = self.puzzle.id {
                    if solved_ids.contains(id) {
                        draw_check_icon(ui, 13.0, Color32::from_rgb(0x2E, 0x8B, 0x57));
                        ui.label(
                            egui::RichText::new(format!("Solved before ({})", self.puzzle.name))
                                .small()
                                .color(palette.text_muted),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new("Solve the clues to reveal the pixel art!")
                                .small()
                                .color(palette.text_muted),
                        );
                    }
                } else {
                    ui.label(
                        egui::RichText::new(self.puzzle.name.as_str())
                            .small()
                            .color(palette.text_muted),
                    );
                }
            });
        }

        ui.add_space(4.0);

        // Main grid inside sunken bevel frame, centered nicely.
        let avail = ui.available_size();
        let n = self.puzzle.size;
        let max_row_clues = self.puzzle.row_clues.iter().map(|v| v.len()).max().unwrap_or(1);
        let max_col_clues = self.puzzle.col_clues.iter().map(|v| v.len()).max().unwrap_or(1);

        let left_clue_w = (max_row_clues as f32 * 18.0 + 14.0).max(52.0);
        let top_clue_h = (max_col_clues as f32 * 15.0 + 12.0).max(46.0);

        let max_grid_w = (avail.x - left_clue_w - 36.0).max(160.0);
        let max_grid_h = (avail.y - top_clue_h - 32.0).max(160.0);
        let cell_size = (max_grid_w.min(max_grid_h) / n as f32).clamp(18.0, if n == 5 { 46.0 } else { 32.0 });

        let total_w = left_clue_w + n as f32 * cell_size;
        let total_h = top_clue_h + n as f32 * cell_size;

        ui.horizontal(|ui| {
            let pad_left = ((avail.x - total_w - 16.0) * 0.5).max(0.0);
            if pad_left > 0.0 {
                ui.add_space(pad_left);
            }

            bevel_frame_sunken(ui, |ui| {
                let (canvas_rect, resp) =
                    ui.allocate_exact_size(Vec2::new(total_w, total_h), Sense::click_and_drag());
                let painter = ui.painter_at(canvas_rect);

                // Background
                painter.rect_filled(canvas_rect, CornerRadius::ZERO, palette.surface_bg);

                let grid_origin = Pos2::new(
                    canvas_rect.left() + left_clue_w,
                    canvas_rect.top() + top_clue_h,
                );

                // Determine hover cell
                let pointer_pos = ui.input(|i| i.pointer.hover_pos().or(i.pointer.interact_pos()));
                self.hover_cell = pointer_pos.and_then(|pos| {
                    let grid_rect = Rect::from_min_size(
                        grid_origin,
                        Vec2::splat(n as f32 * cell_size),
                    );
                    if grid_rect.contains(pos) {
                        let c = ((pos.x - grid_origin.x) / cell_size).floor() as usize;
                        let r = ((pos.y - grid_origin.y) / cell_size).floor() as usize;
                        if r < n && c < n {
                            Some((r, c))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                });

                // Handle click & drag input
                let left_down = ui.input(|i| i.pointer.primary_down());
                let right_down = ui.input(|i| i.pointer.secondary_down());
                let left_pressed = ui.input(|i| i.pointer.primary_pressed());
                let right_pressed = ui.input(|i| i.pointer.secondary_pressed());

                if !self.solved && (resp.hovered() || self.drag_mode.is_some()) {
                    if let Some((r, c)) = self.hover_cell {
                        if left_pressed {
                            let target = if self.board[r][c] == CellState::Filled {
                                CellState::Empty
                            } else {
                                CellState::Filled
                            };
                            self.drag_mode = Some((false, target));
                            self.drag_snapshot_saved = false;
                        } else if right_pressed {
                            let target = if self.board[r][c] == CellState::MarkedX {
                                CellState::Empty
                            } else {
                                CellState::MarkedX
                            };
                            self.drag_mode = Some((true, target));
                            self.drag_snapshot_saved = false;
                        }

                        if let Some((is_right, target)) = self.drag_mode {
                            let held = if is_right { right_down } else { left_down };
                            if held && self.board[r][c] != target {
                                if !self.drag_snapshot_saved {
                                    self.push_undo();
                                    self.drag_snapshot_saved = true;
                                }
                                self.board[r][c] = target;
                                if self.check_win(solved_ids) {
                                    changed = true;
                                }
                            }
                        }
                    }
                }
                if !left_down && !right_down {
                    self.drag_mode = None;
                    self.drag_snapshot_saved = false;
                }

                // Corner header box
                let corner_rect = Rect::from_min_size(
                    canvas_rect.min,
                    Vec2::new(left_clue_w, top_clue_h),
                );
                painter.rect_filled(corner_rect, CornerRadius::ZERO, palette.panel_bg);
                let (matched, total) = self.filled_progress();
                let progress_label = format!("{}/{}", matched, total);
                painter.text(
                    corner_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    progress_label,
                    egui::FontId::proportional(11.0),
                    palette.text_muted,
                );

                // Colors for clue states
                let is_dark = matches!(palette.preset, octoking_ui::theme::ThemePreset::RetroDark);
                let crosshair_bg = if is_dark {
                    Color32::from_rgb(0x2C, 0x35, 0x45)
                } else {
                    Color32::from_rgb(0xE8, 0xEE, 0xF8)
                };
                let clue_hover_bg = if is_dark {
                    Color32::from_rgb(0x4E, 0x56, 0x66)
                } else {
                    Color32::from_rgb(0xD8, 0xE4, 0xF4)
                };
                let satisfied_color = if is_dark {
                    Color32::from_rgb(0x6E, 0xB8, 0x7A)
                } else {
                    Color32::from_rgb(0x3D, 0x7D, 0x48)
                };
                let fill_block_color = if is_dark {
                    Color32::from_rgb(0x74, 0xB0, 0xF0)
                } else {
                    Color32::from_rgb(0x16, 0x2C, 0x5B)
                };
                let grid_line_thin = if is_dark {
                    Color32::from_rgb(0x4A, 0x50, 0x5A)
                } else {
                    Color32::from_rgb(0xB8, 0xBC, 0xC4)
                };
                let grid_line_bold = if is_dark {
                    Color32::from_rgb(0x9A, 0xA4, 0xB4)
                } else {
                    Color32::from_rgb(0x18, 0x1E, 0x28)
                };
                let x_color = Color32::from_rgb(0xB8, 0x32, 0x32);

                // Draw column clue headers
                for c in 0..n {
                    let col_states: Vec<CellState> = (0..n).map(|r| self.board[r][c]).collect();
                    let sat = is_line_satisfied(&self.puzzle.col_clues[c], &col_states);
                    let x = grid_origin.x + c as f32 * cell_size;
                    let rect = Rect::from_min_size(
                        Pos2::new(x, canvas_rect.top()),
                        Vec2::new(cell_size, top_clue_h),
                    );
                    let is_hov = self.hover_cell.is_some_and(|(_, hc)| hc == c);
                    let bg = if is_hov {
                        clue_hover_bg
                    } else if sat {
                        if is_dark {
                            Color32::from_rgb(0x28, 0x36, 0x2B)
                        } else {
                            Color32::from_rgb(0xE6, 0xF2, 0xE8)
                        }
                    } else {
                        palette.panel_bg_alt
                    };
                    painter.rect_filled(rect, CornerRadius::ZERO, bg);
                    let clues = &self.puzzle.col_clues[c];
                    let text_col = if sat { satisfied_color } else { palette.text_primary };
                    for (idx, &val) in clues.iter().rev().enumerate() {
                        let y = rect.bottom() - 8.0 - idx as f32 * 14.0;
                        painter.text(
                            Pos2::new(rect.center().x, y),
                            egui::Align2::CENTER_CENTER,
                            val.to_string(),
                            egui::FontId::proportional(11.5),
                            text_col,
                        );
                    }
                }

                // Draw row clue headers
                for r in 0..n {
                    let sat = is_line_satisfied(&self.puzzle.row_clues[r], &self.board[r]);
                    let y = grid_origin.y + r as f32 * cell_size;
                    let rect = Rect::from_min_size(
                        Pos2::new(canvas_rect.left(), y),
                        Vec2::new(left_clue_w, cell_size),
                    );
                    let is_hov = self.hover_cell.is_some_and(|(hr, _)| hr == r);
                    let bg = if is_hov {
                        clue_hover_bg
                    } else if sat {
                        if is_dark {
                            Color32::from_rgb(0x28, 0x36, 0x2B)
                        } else {
                            Color32::from_rgb(0xE6, 0xF2, 0xE8)
                        }
                    } else {
                        palette.panel_bg_alt
                    };
                    painter.rect_filled(rect, CornerRadius::ZERO, bg);
                    let clues = &self.puzzle.row_clues[r];
                    let text_col = if sat { satisfied_color } else { palette.text_primary };
                    for (idx, &val) in clues.iter().rev().enumerate() {
                        let x = rect.right() - 10.0 - idx as f32 * 17.0;
                        painter.text(
                            Pos2::new(x, rect.center().y),
                            egui::Align2::CENTER_CENTER,
                            val.to_string(),
                            egui::FontId::proportional(11.5),
                            text_col,
                        );
                    }
                }

                // Draw cells
                for r in 0..n {
                    for c in 0..n {
                        let rect = Rect::from_min_size(
                            Pos2::new(
                                grid_origin.x + c as f32 * cell_size,
                                grid_origin.y + r as f32 * cell_size,
                            ),
                            Vec2::splat(cell_size),
                        );
                        let is_hov_line = !self.solved
                            && self
                                .hover_cell
                                .is_some_and(|(hr, hc)| hr == r || hc == c);

                        if self.solved {
                            if self.puzzle.solution[r][c] {
                                let col = self.puzzle.colors[r][c];
                                painter.rect_filled(rect, CornerRadius::ZERO, col);
                                // Subtle glossy pixel highlight on revealed art
                                painter.rect_stroke(
                                    rect.shrink(0.5),
                                    CornerRadius::ZERO,
                                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 45)),
                                    StrokeKind::Inside,
                                );
                            } else {
                                let bg = if is_dark {
                                    Color32::from_rgb(0x28, 0x2C, 0x34)
                                } else {
                                    Color32::from_rgb(0xF8, 0xF9, 0xFA)
                                };
                                painter.rect_filled(rect, CornerRadius::ZERO, bg);
                            }
                        } else {
                            let bg = if is_hov_line {
                                crosshair_bg
                            } else {
                                palette.surface_bg
                            };
                            painter.rect_filled(rect, CornerRadius::ZERO, bg);

                            match self.board[r][c] {
                                CellState::Empty => {}
                                CellState::Filled => {
                                    let inner = rect.shrink(1.5);
                                    painter.rect_filled(inner, CornerRadius::ZERO, fill_block_color);
                                    // Tiny inner top-left highlight for retro crispness
                                    painter.line_segment(
                                        [inner.left_top(), inner.right_top()],
                                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 75)),
                                    );
                                    painter.line_segment(
                                        [inner.left_top(), inner.left_bottom()],
                                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 75)),
                                    );
                                }
                                CellState::MarkedX => {
                                    let pad = (cell_size * 0.24).max(4.0);
                                    let r_in = rect.shrink(pad);
                                    let stroke = Stroke::new(2.0_f32, x_color);
                                    painter.line_segment([r_in.left_top(), r_in.right_bottom()], stroke);
                                    painter.line_segment([r_in.right_top(), r_in.left_bottom()], stroke);
                                }
                            }
                        }
                    }
                }

                // Grid lines & bold 5-cell dividers
                let grid_right = grid_origin.x + n as f32 * cell_size;
                let grid_bottom = grid_origin.y + n as f32 * cell_size;
                for i in 0..=n {
                    let is_bold = i == 0 || i == n || (n >= 10 && i % 5 == 0);
                    let stroke = Stroke::new(
                        if is_bold { 2.0_f32 } else { 1.0_f32 },
                        if is_bold { grid_line_bold } else { grid_line_thin },
                    );
                    let x = grid_origin.x + i as f32 * cell_size;
                    let y = grid_origin.y + i as f32 * cell_size;
                    // Vertical grid line
                    let v_top = if is_bold { canvas_rect.top() } else { grid_origin.y };
                    painter.line_segment([Pos2::new(x, v_top), Pos2::new(x, grid_bottom)], stroke);
                    // Horizontal grid line
                    let h_left = if is_bold { canvas_rect.left() } else { grid_origin.x };
                    painter.line_segment([Pos2::new(h_left, y), Pos2::new(grid_right, y)], stroke);
                }

                // Outer border around clue headers
                painter.rect_stroke(
                    canvas_rect,
                    CornerRadius::ZERO,
                    Stroke::new(1.0_f32, grid_line_bold),
                    StrokeKind::Inside,
                );
                // Hover cell outline
                if !self.solved {
                    if let Some((hr, hc)) = self.hover_cell {
                        let cell_rect = Rect::from_min_size(
                            Pos2::new(
                                grid_origin.x + hc as f32 * cell_size,
                                grid_origin.y + hr as f32 * cell_size,
                            ),
                            Vec2::splat(cell_size),
                        );
                        painter.rect_stroke(
                            cell_rect.shrink(0.5),
                            CornerRadius::ZERO,
                            Stroke::new(2.0_f32, palette.selection_bg),
                            StrokeKind::Inside,
                        );
                    }
                }
            });
        });

        // Modal Puzzle Picker Dialog (always Order::Foreground + clean centering!)
        if self.show_picker {
            let mut open = self.show_picker;
            let mut close_clicked = false;
            let mut pick_idx: Option<usize> = None;
            egui::Window::new("Picross Puzzle Picker")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .default_width(480.0)
                .show(ui.ctx(), |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "Solved {} / {} handcrafted puzzles",
                            solved_ids.len(),
                            HANDCRAFTED_PUZZLES.len()
                        ))
                        .strong(),
                    );
                    ui.add_space(6.0);
                    egui::Grid::new("picross_picker_grid")
                        .num_columns(3)
                        .spacing(Vec2::new(8.0, 8.0))
                        .show(ui, |ui| {
                            for (idx, def) in HANDCRAFTED_PUZZLES.iter().enumerate() {
                                let is_solved = solved_ids.contains(def.id);
                                let is_current = !self.puzzle.is_random && self.current_index == idx;
                                let (rect, resp) = ui.allocate_exact_size(
                                    Vec2::new(146.0, 54.0),
                                    Sense::click(),
                                );
                                let bg = if is_current || resp.hovered() {
                                    palette.panel_bg_alt
                                } else {
                                    palette.panel_bg
                                };
                                ui.painter().rect_filled(rect, CornerRadius::ZERO, bg);
                                draw_bevel_rect(ui.painter(), rect, !is_current, &palette);

                                // Miniature preview box
                                let prev_rect = Rect::from_min_size(
                                    Pos2::new(rect.left() + 8.0, rect.center().y - 18.0),
                                    Vec2::splat(36.0),
                                );
                                ui.painter().rect_filled(
                                    prev_rect,
                                    CornerRadius::ZERO,
                                    palette.surface_bg,
                                );
                                if is_solved {
                                    let px = prev_rect.width() / def.size as f32;
                                    for r in 0..def.size {
                                        for c in 0..def.size {
                                            if def.is_filled(r, c) {
                                                let pr = Rect::from_min_size(
                                                    Pos2::new(
                                                        prev_rect.left() + c as f32 * px,
                                                        prev_rect.top() + r as f32 * px,
                                                    ),
                                                    Vec2::splat(px + 0.3),
                                                );
                                                ui.painter().rect_filled(
                                                    pr,
                                                    CornerRadius::ZERO,
                                                    def.color_at(r, c),
                                                );
                                            }
                                        }
                                    }
                                } else {
                                    ui.painter().text(
                                        prev_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        "?",
                                        egui::FontId::proportional(20.0),
                                        palette.text_muted,
                                    );
                                }
                                ui.painter().rect_stroke(
                                    prev_rect,
                                    CornerRadius::ZERO,
                                    Stroke::new(1.0_f32, palette.bevel_shadow),
                                    StrokeKind::Inside,
                                );

                                // Text label
                                let title = if is_solved {
                                    format!("{}. {}", idx + 1, def.name)
                                } else {
                                    format!("{}. Mystery #{}", idx + 1, idx + 1)
                                };
                                ui.painter().text(
                                    Pos2::new(prev_rect.right() + 8.0, rect.top() + 18.0),
                                    egui::Align2::LEFT_CENTER,
                                    title,
                                    egui::FontId::proportional(11.5),
                                    palette.text_primary,
                                );
                                let sub = if is_solved {
                                    format!("{}x{} [SOLVED]", def.size, def.size)
                                } else {
                                    format!("{}x{}", def.size, def.size)
                                };
                                ui.painter().text(
                                    Pos2::new(prev_rect.right() + 8.0, rect.top() + 36.0),
                                    egui::Align2::LEFT_CENTER,
                                    sub,
                                    egui::FontId::proportional(10.5),
                                    if is_solved {
                                        Color32::from_rgb(0x2E, 0x7D, 0x32)
                                    } else {
                                        palette.text_muted
                                    },
                                );
                                if resp.clicked() {
                                    pick_idx = Some(idx);
                                }
                                if (idx + 1) % 3 == 0 {
                                    ui.end_row();
                                }
                            }
                        });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if classic_toggle_button(ui, "Close", false).clicked() {
                            close_clicked = true;
                        }
                    });
                });
            if close_clicked {
                open = false;
            }
            if let Some(idx) = pick_idx {
                self.load_handcrafted(idx);
                open = false;
            }
            self.show_picker = open;
        }

        changed
    }
}

pub fn draw_star_icon(ui: &mut egui::Ui, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let c = rect.center();
    let r_out = size * 0.45;
    let r_in = size * 0.2;
    let mut pts = Vec::with_capacity(10);
    for i in 0..10 {
        let angle = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        let r = if i % 2 == 0 { r_out } else { r_in };
        pts.push(Pos2::new(c.x + r * angle.cos(), c.y + r * angle.sin()));
    }
    for i in 0..10 {
        ui.painter().add(egui::Shape::convex_polygon(
            vec![c, pts[i], pts[(i + 1) % 10]],
            color,
            Stroke::NONE,
        ));
    }
    let stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x8C, 0x5E, 0x00));
    for i in 0..10 {
        ui.painter().line_segment([pts[i], pts[(i + 1) % 10]], stroke);
    }
}

pub fn draw_check_icon(ui: &mut egui::Ui, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p1 = Pos2::new(rect.left() + size * 0.16, rect.top() + size * 0.54);
    let p2 = Pos2::new(rect.left() + size * 0.40, rect.top() + size * 0.78);
    let p3 = Pos2::new(rect.left() + size * 0.84, rect.top() + size * 0.22);
    let stroke = Stroke::new(2.0_f32, color);
    ui.painter().line_segment([p1, p2], stroke);
    ui.painter().line_segment([p2, p3], stroke);
}
