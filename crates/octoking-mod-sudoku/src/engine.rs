use chrono::{Datelike, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};

pub const GRID_SIZE: usize = 9;
pub const CELL_COUNT: usize = 81;
const ALL_DIGITS: u16 = 0b11_1111_1110; // bits 1..=9

#[inline]
pub const fn idx(row: usize, col: usize) -> usize {
    row * GRID_SIZE + col
}

#[inline]
pub const fn row_col(index: usize) -> (usize, usize) {
    (index / GRID_SIZE, index % GRID_SIZE)
}

#[inline]
pub const fn box_of(row: usize, col: usize) -> usize {
    (row / 3) * 3 + (col / 3)
}

#[inline]
pub const fn digit_bit(digit: u8) -> u16 {
    1u16 << digit
}

/// Fast deterministic SplitMix64 PRNG (zero external dependencies).
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn from_seed(seed: u64) -> Self {
        Self(seed)
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[inline]
    pub fn gen_range(&mut self, upper_exclusive: usize) -> usize {
        if upper_exclusive <= 1 {
            return 0;
        }
        (self.next_u64() as usize) % upper_exclusive
    }

    pub fn shuffle<T>(&mut self, slice: &mut [T]) {
        for i in (1..slice.len()).rev() {
            let j = self.gen_range(i + 1);
            slice.swap(i, j);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Difficulty {
    Easy,
    #[default]
    Medium,
    Hard,
    Expert,
}

impl Difficulty {
    pub const ALL: [Difficulty; 4] = [
        Difficulty::Easy,
        Difficulty::Medium,
        Difficulty::Hard,
        Difficulty::Expert,
    ];

    pub fn index(self) -> usize {
        match self {
            Difficulty::Easy => 0,
            Difficulty::Medium => 1,
            Difficulty::Hard => 2,
            Difficulty::Expert => 3,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Difficulty::Easy => "Easy",
            Difficulty::Medium => "Medium",
            Difficulty::Hard => "Hard",
            Difficulty::Expert => "Expert",
        }
    }

    /// Inclusive `(min_clues, max_clues)` target range.
    pub fn clue_range(self) -> (usize, usize) {
        match self {
            Difficulty::Easy => (38, 42),
            Difficulty::Medium => (32, 36),
            Difficulty::Hard => (27, 31),
            Difficulty::Expert => (22, 26),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameMode {
    Standard(Difficulty),
    Daily {
        date: NaiveDate,
        difficulty: Difficulty,
    },
    Custom,
}

impl GameMode {
    pub fn status_label(&self) -> String {
        match self {
            GameMode::Standard(d) => d.label().to_string(),
            GameMode::Daily { date, difficulty } => {
                format!("Daily {} ({})", date.format("%Y-%m-%d"), difficulty.label())
            }
            GameMode::Custom => "Custom".to_string(),
        }
    }

    pub fn difficulty_opt(&self) -> Option<Difficulty> {
        match self {
            GameMode::Standard(d) => Some(*d),
            GameMode::Daily { difficulty, .. } => Some(*difficulty),
            GameMode::Custom => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct GeneratedPuzzle {
    pub puzzle: [u8; CELL_COUNT],
    pub solution: [u8; CELL_COUNT],
    pub clue_count: usize,
    pub difficulty: Difficulty,
    pub seed: u64,
}

/// Bitmask constraint tracker for fast Sudoku solving and counting.
#[derive(Debug, Clone)]
struct BoardMasks {
    grid: [u8; CELL_COUNT],
    rows: [u16; GRID_SIZE],
    cols: [u16; GRID_SIZE],
    boxes: [u16; GRID_SIZE],
    empty_count: usize,
}

impl BoardMasks {
    fn from_grid(grid: &[u8; CELL_COUNT]) -> Option<Self> {
        let mut state = Self {
            grid: *grid,
            rows: [0; GRID_SIZE],
            cols: [0; GRID_SIZE],
            boxes: [0; GRID_SIZE],
            empty_count: 0,
        };
        for (i, &val) in grid.iter().enumerate() {
            if val == 0 {
                state.empty_count += 1;
            } else if (1..=9).contains(&val) {
                let (r, c) = row_col(i);
                let b = box_of(r, c);
                let bit = digit_bit(val);
                if (state.rows[r] & bit) != 0
                    || (state.cols[c] & bit) != 0
                    || (state.boxes[b] & bit) != 0
                {
                    return None;
                }
                state.rows[r] |= bit;
                state.cols[c] |= bit;
                state.boxes[b] |= bit;
            } else {
                return None;
            }
        }
        Some(state)
    }

    #[inline]
    fn candidates(&self, index: usize) -> u16 {
        let (r, c) = row_col(index);
        let b = box_of(r, c);
        ALL_DIGITS & !(self.rows[r] | self.cols[c] | self.boxes[b])
    }

    #[inline]
    fn place(&mut self, index: usize, digit: u8) {
        let (r, c) = row_col(index);
        let b = box_of(r, c);
        let bit = digit_bit(digit);
        self.grid[index] = digit;
        self.rows[r] |= bit;
        self.cols[c] |= bit;
        self.boxes[b] |= bit;
        self.empty_count -= 1;
    }

    #[inline]
    fn remove(&mut self, index: usize, digit: u8) {
        let (r, c) = row_col(index);
        let b = box_of(r, c);
        let bit = digit_bit(digit);
        self.grid[index] = 0;
        self.rows[r] &= !bit;
        self.cols[c] &= !bit;
        self.boxes[b] &= !bit;
        self.empty_count += 1;
    }

    /// Pick the empty cell with Minimum Remaining Values (MRV).
    /// Returns `None` if an empty cell has zero candidates (dead end).
    #[inline]
    fn select_mrv_cell(&self) -> Option<(usize, u16)> {
        let mut best_idx = 0;
        let mut best_mask = 0u16;
        let mut best_count = 10u32;

        for i in 0..CELL_COUNT {
            if self.grid[i] == 0 {
                let mask = self.candidates(i);
                let count = mask.count_ones();
                if count == 0 {
                    return None;
                }
                if count < best_count {
                    best_count = count;
                    best_idx = i;
                    best_mask = mask;
                    if count == 1 {
                        return Some((best_idx, best_mask));
                    }
                }
            }
        }
        Some((best_idx, best_mask))
    }
}

/// Solves a Sudoku grid using bitmask backtracking with MRV heuristic.
pub fn solve_grid(grid: &[u8; CELL_COUNT]) -> Option<[u8; CELL_COUNT]> {
    let mut state = BoardMasks::from_grid(grid)?;
    if solve_mrv(&mut state) {
        Some(state.grid)
    } else {
        None
    }
}

fn solve_mrv(state: &mut BoardMasks) -> bool {
    if state.empty_count == 0 {
        return true;
    }
    let Some((cell, mut mask)) = state.select_mrv_cell() else {
        return false;
    };
    while mask != 0 {
        let bit = mask.isolate_lowest_one();
        let digit = bit.trailing_zeros() as u8;
        mask ^= bit;

        state.place(cell, digit);
        if solve_mrv(state) {
            return true;
        }
        state.remove(cell, digit);
    }
    false
}

/// Counts solutions up to `limit` using bitmask backtracking with MRV.
/// Returns `0` immediately if the starting grid has any duplicate clue conflict.
pub fn count_solutions(grid: &[u8; CELL_COUNT], limit: usize) -> usize {
    if limit == 0 {
        return 0;
    }
    let Some(mut state) = BoardMasks::from_grid(grid) else {
        return 0;
    };
    let mut count = 0usize;
    count_mrv(&mut state, limit, &mut count);
    count
}

fn count_mrv(state: &mut BoardMasks, limit: usize, count: &mut usize) {
    if *count >= limit {
        return;
    }
    if state.empty_count == 0 {
        *count += 1;
        return;
    }
    let Some((cell, mut mask)) = state.select_mrv_cell() else {
        return;
    };
    while mask != 0 {
        let bit = mask.isolate_lowest_one();
        let digit = bit.trailing_zeros() as u8;
        mask ^= bit;

        state.place(cell, digit);
        count_mrv(state, limit, count);
        state.remove(cell, digit);
        if *count >= limit {
            return;
        }
    }
}

/// Generates a random valid solved 9x9 grid using `rng`.
pub fn generate_full_grid(rng: &mut Rng) -> [u8; CELL_COUNT] {
    let mut state = BoardMasks::from_grid(&[0; CELL_COUNT]).expect("empty board is valid");
    // Seed the 3 independent diagonal 3x3 boxes randomly for instant variety and speed.
    let mut digits = [1u8, 2, 3, 4, 5, 6, 7, 8, 9];
    for box_diag in 0..3 {
        rng.shuffle(&mut digits);
        let base_r = box_diag * 3;
        let base_c = box_diag * 3;
        for (k, &d) in digits.iter().enumerate() {
            state.place(idx(base_r + k / 3, base_c + k % 3), d);
        }
    }
    let solved = fill_randomized(&mut state, rng);
    debug_assert!(solved);
    state.grid
}

fn fill_randomized(state: &mut BoardMasks, rng: &mut Rng) -> bool {
    if state.empty_count == 0 {
        return true;
    }
    let Some((cell, mask)) = state.select_mrv_cell() else {
        return false;
    };
    let mut cands = [0u8; 9];
    let mut len = 0usize;
    let mut m = mask;
    while m != 0 {
        let bit = m.isolate_lowest_one();
        cands[len] = bit.trailing_zeros() as u8;
        len += 1;
        m ^= bit;
    }
    rng.shuffle(&mut cands[..len]);
    for &digit in &cands[..len] {
        state.place(cell, digit);
        if fill_randomized(state, rng) {
            return true;
        }
        state.remove(cell, digit);
    }
    false
}

/// Generates a deterministic puzzle with a guaranteed UNIQUE solution (`count_solutions == 1`).
pub fn generate_puzzle(difficulty: Difficulty, seed: u64) -> GeneratedPuzzle {
    let mut rng = Rng::from_seed(seed);
    let (min_clues, max_clues) = difficulty.clue_range();
    let target_clues = min_clues + rng.gen_range(max_clues - min_clues + 1);

    let max_attempts = match difficulty {
        Difficulty::Easy | Difficulty::Medium => 4,
        Difficulty::Hard => 8,
        Difficulty::Expert => 18,
    };

    let mut best: Option<GeneratedPuzzle> = None;

    for attempt in 0..max_attempts {
        let attempt_seed = seed.wrapping_add((attempt as u64).wrapping_mul(0x517C_C1B7_2722_0A95));
        let mut arng = Rng::from_seed(attempt_seed);
        let solution = generate_full_grid(&mut arng);
        let mut puzzle = solution;
        let mut clues = CELL_COUNT;

        // First pass: remove rotationally symmetric pairs for classic newspaper aesthetics.
        let mut pair_order: Vec<usize> = (0..41).collect();
        arng.shuffle(&mut pair_order);

        for i in pair_order {
            if clues <= target_clues {
                break;
            }
            let j = CELL_COUNT - 1 - i;
            if i == j {
                if clues - 1 < min_clues {
                    continue;
                }
                let saved = puzzle[i];
                if saved == 0 {
                    continue;
                }
                puzzle[i] = 0;
                if count_solutions(&puzzle, 2) == 1 {
                    clues -= 1;
                } else {
                    puzzle[i] = saved;
                }
            } else {
                if clues < min_clues + 2 || puzzle[i] == 0 || puzzle[j] == 0 {
                    continue;
                }
                let saved_i = puzzle[i];
                let saved_j = puzzle[j];
                puzzle[i] = 0;
                puzzle[j] = 0;
                if count_solutions(&puzzle, 2) == 1 {
                    clues -= 2;
                } else {
                    puzzle[i] = saved_i;
                    puzzle[j] = saved_j;
                }
            }
        }

        // Second pass: if still above max_clues (or target_clues for Harder levels), remove singles.
        if clues > target_clues {
            let mut cell_order: Vec<usize> = (0..CELL_COUNT)
                .filter(|&i| puzzle[i] != 0)
                .collect();
            arng.shuffle(&mut cell_order);

            for i in cell_order {
                if clues <= target_clues {
                    break;
                }
                let saved = puzzle[i];
                puzzle[i] = 0;
                if count_solutions(&puzzle, 2) == 1 {
                    clues -= 1;
                } else {
                    puzzle[i] = saved;
                }
            }
        }

        let candidate = GeneratedPuzzle {
            puzzle,
            solution,
            clue_count: clues,
            difficulty,
            seed,
        };

        if clues >= min_clues && clues <= max_clues {
            return candidate;
        }

        let replace = match &best {
            None => true,
            Some(prev) => {
                let prev_dist = dist_to_range(prev.clue_count, min_clues, max_clues);
                let cur_dist = dist_to_range(clues, min_clues, max_clues);
                cur_dist < prev_dist
            }
        };
        if replace {
            best = Some(candidate);
        }
    }

    best.expect("at least one generation attempt runs")
}

fn dist_to_range(val: usize, min: usize, max: usize) -> usize {
    if val < min {
        min - val
    } else {
        val.saturating_sub(max)
    }
}

/// Deterministic seed derived from a calendar date (`YYYYMMDD`).
pub fn daily_seed_for_date(date: NaiveDate) -> u64 {
    let yyyymmdd = (date.year() as u64)
        .wrapping_mul(10_000)
        .wrapping_add((date.month() as u64).wrapping_mul(100))
        .wrapping_add(date.day() as u64);
    // Mix strongly with SplitMix64 finalizer so consecutive days yield unrelated puzzles.
    let mut z = yyyymmdd ^ 0x4F63_746F_4B69_6E67; // "OctoKing"
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Difficulty schedule for the Daily Puzzle.
pub fn daily_difficulty_for_date(date: NaiveDate) -> Difficulty {
    match date.weekday() {
        Weekday::Mon => Difficulty::Easy,
        Weekday::Tue | Weekday::Wed | Weekday::Sun => Difficulty::Medium,
        Weekday::Thu | Weekday::Fri => Difficulty::Hard,
        Weekday::Sat => Difficulty::Expert,
    }
}

/// Generates today's (or a given date's) deterministic Daily Puzzle.
pub fn generate_daily_puzzle(date: NaiveDate) -> GeneratedPuzzle {
    let difficulty = daily_difficulty_for_date(date);
    let seed = daily_seed_for_date(date);
    generate_puzzle(difficulty, seed)
}

/// Returns a bitmask of valid Sudoku candidates (bits `1..=9`) for every empty cell.
/// Conflicting filled cells simply contribute their digits; empty cells get `0` for blocked digits.
pub fn compute_all_candidates(board: &[u8; CELL_COUNT]) -> [u16; CELL_COUNT] {
    let mut rows = [0u16; GRID_SIZE];
    let mut cols = [0u16; GRID_SIZE];
    let mut boxes = [0u16; GRID_SIZE];

    for (i, &val) in board.iter().enumerate() {
        if (1..=9).contains(&val) {
            let (r, c) = row_col(i);
            let bit = digit_bit(val);
            rows[r] |= bit;
            cols[c] |= bit;
            boxes[box_of(r, c)] |= bit;
        }
    }

    let mut out = [0u16; CELL_COUNT];
    for i in 0..CELL_COUNT {
        if board[i] == 0 {
            let (r, c) = row_col(i);
            out[i] = ALL_DIGITS & !(rows[r] | cols[c] | boxes[box_of(r, c)]);
        }
    }
    out
}

/// Removes `digit` from pencil notes in every peer (same row, col, 3x3 box) and clears the cell's own notes.
pub fn auto_prune_notes(notes: &mut [u16; CELL_COUNT], row: usize, col: usize, digit: u8) {
    notes[idx(row, col)] = 0;
    if !(1..=9).contains(&digit) {
        return;
    }
    let clear_mask = !digit_bit(digit);
    for c in 0..GRID_SIZE {
        notes[idx(row, c)] &= clear_mask;
    }
    for r in 0..GRID_SIZE {
        notes[idx(r, col)] &= clear_mask;
    }
    let br = (row / 3) * 3;
    let bc = (col / 3) * 3;
    for r in br..br + 3 {
        for c in bc..bc + 3 {
            notes[idx(r, c)] &= clear_mask;
        }
    }
}

/// Marks every cell whose non-zero value conflicts with another cell in its row, column, or 3x3 box.
pub fn compute_conflicts(board: &[u8; CELL_COUNT]) -> [bool; CELL_COUNT] {
    let mut conflicts = [false; CELL_COUNT];

    // Check rows
    for r in 0..GRID_SIZE {
        let mut counts = [0u8; 10];
        for c in 0..GRID_SIZE {
            let v = board[idx(r, c)];
            if (1..=9).contains(&v) {
                counts[v as usize] += 1;
            }
        }
        for c in 0..GRID_SIZE {
            let v = board[idx(r, c)];
            if (1..=9).contains(&v) && counts[v as usize] > 1 {
                conflicts[idx(r, c)] = true;
            }
        }
    }

    // Check columns
    for c in 0..GRID_SIZE {
        let mut counts = [0u8; 10];
        for r in 0..GRID_SIZE {
            let v = board[idx(r, c)];
            if (1..=9).contains(&v) {
                counts[v as usize] += 1;
            }
        }
        for r in 0..GRID_SIZE {
            let v = board[idx(r, c)];
            if (1..=9).contains(&v) && counts[v as usize] > 1 {
                conflicts[idx(r, c)] = true;
            }
        }
    }

    // Check 3x3 boxes
    for br in (0..GRID_SIZE).step_by(3) {
        for bc in (0..GRID_SIZE).step_by(3) {
            let mut counts = [0u8; 10];
            for r in br..br + 3 {
                for c in bc..bc + 3 {
                    let v = board[idx(r, c)];
                    if (1..=9).contains(&v) {
                        counts[v as usize] += 1;
                    }
                }
            }
            for r in br..br + 3 {
                for c in bc..bc + 3 {
                    let v = board[idx(r, c)];
                    if (1..=9).contains(&v) && counts[v as usize] > 1 {
                        conflicts[idx(r, c)] = true;
                    }
                }
            }
        }
    }

    conflicts
}

/// Counts how many times each digit `1..=9` appears on the board (index 0 unused).
pub fn count_digits(board: &[u8; CELL_COUNT]) -> [usize; 10] {
    let mut counts = [0usize; 10];
    for &v in board {
        if (1..=9).contains(&v) {
            counts[v as usize] += 1;
        }
    }
    counts
}

/// Checks if the board is completely filled and satisfies all Sudoku constraints.
pub fn is_solved(board: &[u8; CELL_COUNT]) -> bool {
    if board.iter().any(|&v| !(1..=9).contains(&v)) {
        return false;
    }
    compute_conflicts(board).iter().all(|&c| !c)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HintTechnique {
    NakedSingle,
    HiddenSingleRow,
    HiddenSingleCol,
    HiddenSingleBox,
    Reveal,
    FixMistake,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hint {
    pub row: usize,
    pub col: usize,
    pub digit: u8,
    pub technique: HintTechnique,
    pub message: String,
}

/// Smart Hint engine that prefers human-readable logical deductions before falling back to reveal.
pub fn find_hint(
    board: &[u8; CELL_COUNT],
    solution: Option<&[u8; CELL_COUNT]>,
    selected: Option<(usize, usize)>,
) -> Option<Hint> {
    // 1. If a filled cell disagrees with the known unique solution, advise fixing it first
    //    so downstream logical deductions aren't poisoned.
    if let Some(sol) = solution {
        for i in 0..CELL_COUNT {
            if board[i] != 0 && board[i] != sol[i] {
                let (r, c) = row_col(i);
                return Some(Hint {
                    row: r,
                    col: c,
                    digit: sol[i],
                    technique: HintTechnique::FixMistake,
                    message: format!(
                        "Correction: R{}C{} has {}, which conflicts with the solution ({}).",
                        r + 1,
                        c + 1,
                        board[i],
                        sol[i]
                    ),
                });
            }
        }
    }

    let cands = compute_all_candidates(board);

    // 2. Naked Single: an empty cell with only one valid candidate.
    for i in 0..CELL_COUNT {
        if board[i] == 0 && cands[i].count_ones() == 1 {
            let digit = cands[i].trailing_zeros() as u8;
            let (r, c) = row_col(i);
            return Some(Hint {
                row: r,
                col: c,
                digit,
                technique: HintTechnique::NakedSingle,
                message: format!(
                    "Naked Single: R{}C{} can only be {}.",
                    r + 1,
                    c + 1,
                    digit
                ),
            });
        }
    }

    // 3. Hidden Single in a Row.
    for r in 0..GRID_SIZE {
        for digit in 1u8..=9 {
            let bit = digit_bit(digit);
            let mut found = None;
            let mut count = 0usize;
            for c in 0..GRID_SIZE {
                let i = idx(r, c);
                if board[i] == digit {
                    count = 99;
                    break;
                }
                if board[i] == 0 && (cands[i] & bit) != 0 {
                    found = Some(c);
                    count += 1;
                }
            }
            if count == 1 {
                let c = found.expect("count == 1");
                return Some(Hint {
                    row: r,
                    col: c,
                    digit,
                    technique: HintTechnique::HiddenSingleRow,
                    message: format!(
                        "Hidden Single (Row {}): R{}C{} is the only spot for {}.",
                        r + 1,
                        r + 1,
                        c + 1,
                        digit
                    ),
                });
            }
        }
    }

    // 4. Hidden Single in a Column.
    for c in 0..GRID_SIZE {
        for digit in 1u8..=9 {
            let bit = digit_bit(digit);
            let mut found = None;
            let mut count = 0usize;
            for r in 0..GRID_SIZE {
                let i = idx(r, c);
                if board[i] == digit {
                    count = 99;
                    break;
                }
                if board[i] == 0 && (cands[i] & bit) != 0 {
                    found = Some(r);
                    count += 1;
                }
            }
            if count == 1 {
                let r = found.expect("count == 1");
                return Some(Hint {
                    row: r,
                    col: c,
                    digit,
                    technique: HintTechnique::HiddenSingleCol,
                    message: format!(
                        "Hidden Single (Col {}): R{}C{} is the only spot for {}.",
                        c + 1,
                        r + 1,
                        c + 1,
                        digit
                    ),
                });
            }
        }
    }

    // 5. Hidden Single in a 3x3 Box.
    for b in 0..GRID_SIZE {
        let br = (b / 3) * 3;
        let bc = (b % 3) * 3;
        for digit in 1u8..=9 {
            let bit = digit_bit(digit);
            let mut found = None;
            let mut count = 0usize;
            'box_loop: for r in br..br + 3 {
                for c in bc..bc + 3 {
                    let i = idx(r, c);
                    if board[i] == digit {
                        count = 99;
                        break 'box_loop;
                    }
                    if board[i] == 0 && (cands[i] & bit) != 0 {
                        found = Some((r, c));
                        count += 1;
                    }
                }
            }
            if count == 1 {
                let (r, c) = found.expect("count == 1");
                return Some(Hint {
                    row: r,
                    col: c,
                    digit,
                    technique: HintTechnique::HiddenSingleBox,
                    message: format!(
                        "Hidden Single (Box {}): R{}C{} is the only spot for {}.",
                        b + 1,
                        r + 1,
                        c + 1,
                        digit
                    ),
                });
            }
        }
    }

    // 6. Fallback: reveal from the solution (preferring selected empty cell, else fewest candidates).
    let sol = solution?;
    if let Some((sr, sc)) = selected {
        let i = idx(sr, sc);
        if board[i] == 0 {
            let digit = sol[i];
            return Some(Hint {
                row: sr,
                col: sc,
                digit,
                technique: HintTechnique::Reveal,
                message: format!("Hint: R{}C{} = {} (solved digit).", sr + 1, sc + 1, digit),
            });
        }
    }

    let mut best_cell = None;
    let mut best_len = 10u32;
    for i in 0..CELL_COUNT {
        if board[i] == 0 {
            let len = cands[i].count_ones();
            if len > 0 && len < best_len {
                best_len = len;
                best_cell = Some(i);
            }
        }
    }
    let i = best_cell?;
    let (r, c) = row_col(i);
    let digit = sol[i];
    Some(Hint {
        row: r,
        col: c,
        digit,
        technique: HintTechnique::Reveal,
        message: format!("Hint: R{}C{} = {} (solved digit).", r + 1, c + 1, digit),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CustomValidation {
    Unique([u8; CELL_COUNT]),
    MultipleSolutions([u8; CELL_COUNT]),
    Unsolvable,
    HasConflicts,
    TooFewClues(usize),
}

/// Validates a user-entered custom puzzle.
pub fn validate_custom_puzzle(grid: &[u8; CELL_COUNT]) -> CustomValidation {
    if compute_conflicts(grid).iter().any(|&c| c) {
        return CustomValidation::HasConflicts;
    }
    let clues = grid.iter().filter(|&&v| (1..=9).contains(&v)).count();
    if clues == 0 {
        return CustomValidation::TooFewClues(0);
    }
    match count_solutions(grid, 2) {
        0 => CustomValidation::Unsolvable,
        1 => {
            let sol = solve_grid(grid).expect("unique solution exists");
            CustomValidation::Unique(sol)
        }
        _ => {
            let sol = solve_grid(grid).expect("at least one solution exists");
            CustomValidation::MultipleSolutions(sol)
        }
    }
}

/// Parses an 81-cell Sudoku string (`1`-`9` for clues, `0`/`.`/`_` for blanks; ignores whitespace and borders).
pub fn parse_puzzle_text(input: &str) -> Result<[u8; CELL_COUNT], String> {
    let mut cells = Vec::with_capacity(CELL_COUNT);
    for ch in input.chars() {
        match ch {
            '1'..='9' => cells.push(ch as u8 - b'0'),
            '0' | '.' | '_' => cells.push(0),
            _ => {}
        }
    }
    if cells.len() == CELL_COUNT {
        let mut arr = [0u8; CELL_COUNT];
        arr.copy_from_slice(&cells);
        return Ok(arr);
    }

    // Fallback: allow '-' as blank if the input contains no separator lines like "+---+".
    let mut dash_cells = Vec::with_capacity(CELL_COUNT);
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed
                .chars()
                .all(|c| matches!(c, '+' | '-' | '=' | '|' | ' '))
        {
            continue;
        }
        for ch in trimmed.chars() {
            match ch {
                '1'..='9' => dash_cells.push(ch as u8 - b'0'),
                '0' | '.' | '_' | '-' => dash_cells.push(0),
                _ => {}
            }
        }
    }
    if dash_cells.len() == CELL_COUNT {
        let mut arr = [0u8; CELL_COUNT];
        arr.copy_from_slice(&dash_cells);
        return Ok(arr);
    }

    Err(format!(
        "Expected 81 cells (digits 1-9 and 0/. for blanks), found {}.",
        cells.len()
    ))
}

/// Serializes a grid as a compact 81-character string (`.` for blanks).
pub fn format_puzzle_compact(grid: &[u8; CELL_COUNT]) -> String {
    let mut out = String::with_capacity(CELL_COUNT);
    for &v in grid {
        if (1..=9).contains(&v) {
            out.push((b'0' + v) as char);
        } else {
            out.push('.');
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardSnapshot {
    pub board: [u8; CELL_COUNT],
    pub notes: [u16; CELL_COUNT],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SudokuPrefs {
    pub best_times: [Option<u32>; 4],
    pub solved_count: [u32; 4],
    pub current_streak: u32,
    pub best_streak: u32,
    pub daily_solved_count: u32,
    pub last_daily_solved: Option<String>,
    pub auto_prune_notes: bool,
    pub highlight_conflicts: bool,
    pub highlight_same_digit: bool,
    pub highlight_peers: bool,
    pub highlight_mistakes_vs_solution: bool,
    pub last_difficulty: Difficulty,
}

impl Default for SudokuPrefs {
    fn default() -> Self {
        Self {
            best_times: [None; 4],
            solved_count: [0; 4],
            current_streak: 0,
            best_streak: 0,
            daily_solved_count: 0,
            last_daily_solved: None,
            auto_prune_notes: true,
            highlight_conflicts: true,
            highlight_same_digit: true,
            highlight_peers: true,
            highlight_mistakes_vs_solution: false,
            last_difficulty: Difficulty::Medium,
        }
    }
}

impl SudokuPrefs {
    /// Records a completed game and returns `true` if it achieved a new best time.
    pub fn record_win(
        &mut self,
        mode: GameMode,
        elapsed_secs: u32,
        hints_used: u32,
    ) -> bool {
        self.current_streak = self.current_streak.saturating_add(1);
        if self.current_streak > self.best_streak {
            self.best_streak = self.current_streak;
        }

        let mut new_best = false;
        if let Some(diff) = mode.difficulty_opt() {
            let i = diff.index();
            self.solved_count[i] = self.solved_count[i].saturating_add(1);
            // Track best time cleanly even with hints, or only if better.
            let _ = hints_used;
            match self.best_times[i] {
                None => {
                    self.best_times[i] = Some(elapsed_secs);
                    new_best = true;
                }
                Some(prev) if elapsed_secs < prev => {
                    self.best_times[i] = Some(elapsed_secs);
                    new_best = true;
                }
                _ => {}
            }
        }

        if let GameMode::Daily { date, .. } = mode {
            let key = date.format("%Y-%m-%d").to_string();
            if self.last_daily_solved.as_deref() != Some(key.as_str()) {
                self.daily_solved_count = self.daily_solved_count.saturating_add(1);
                self.last_daily_solved = Some(key);
            }
        }

        new_best
    }

    pub fn reset_stats(&mut self) {
        self.best_times = [None; 4];
        self.solved_count = [0; 4];
        self.current_streak = 0;
        self.best_streak = 0;
        self.daily_solved_count = 0;
        self.last_daily_solved = None;
    }
}

pub fn format_duration(secs: u32) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    const CLASSIC_PUZZLE: &str =
        "530070000600195000098000060800060003400803001700020006060000280000419005000080079";
    const CLASSIC_SOLUTION: &str =
        "534678912672195348198342567859761423426853791713924856961537284287419635345286179";

    #[test]
    fn solver_matches_known_puzzle_and_counts_unique() {
        let grid = parse_puzzle_text(CLASSIC_PUZZLE).unwrap();
        let expected = parse_puzzle_text(CLASSIC_SOLUTION).unwrap();
        assert_eq!(solve_grid(&grid), Some(expected));
        assert_eq!(count_solutions(&grid, 2), 1);
    }

    #[test]
    fn solver_solves_hard_puzzle() {
        // Arto Inkala's classic tough puzzle
        let hard =
            "800000000003600000070090200050007000000045700000100030001000068008500010090000400";
        let grid = parse_puzzle_text(hard).unwrap();
        let solved = solve_grid(&grid).expect("hard puzzle must be solvable");
        assert!(is_solved(&solved));
        for i in 0..CELL_COUNT {
            if grid[i] != 0 {
                assert_eq!(solved[i], grid[i]);
            }
        }
        assert_eq!(count_solutions(&grid, 2), 1);
    }

    #[test]
    fn count_solutions_detects_multiple_and_unsolvable() {
        let mut multi = parse_puzzle_text(CLASSIC_PUZZLE).unwrap();
        multi[idx(0, 0)] = 0;
        multi[idx(0, 1)] = 0;
        // Remove enough digits to guarantee multiple solutions.
        for r in 0..2 {
            for c in 0..9 {
                multi[idx(r, c)] = 0;
            }
        }
        assert_eq!(count_solutions(&multi, 2), 2);

        let mut bad = [0u8; CELL_COUNT];
        bad[idx(0, 0)] = 5;
        bad[idx(0, 1)] = 5;
        assert_eq!(count_solutions(&bad, 2), 0);
        assert_eq!(solve_grid(&bad), None);
    }

    #[test]
    fn generator_guarantees_unique_solution_all_difficulties() {
        for &diff in &Difficulty::ALL {
            let start = Instant::now();
            let gen = generate_puzzle(diff, 0xDEAD_BEEF_1234_5678 ^ diff.index() as u64);
            let elapsed = start.elapsed();

            let (min_c, max_c) = diff.clue_range();
            assert!(
                gen.clue_count >= min_c && gen.clue_count <= max_c,
                "{:?}: got {} clues, expected {}..={}",
                diff,
                gen.clue_count,
                min_c,
                max_c
            );
            assert_eq!(
                count_solutions(&gen.puzzle, 2),
                1,
                "{:?} must have unique solution",
                diff
            );
            assert!(is_solved(&gen.solution));
            for i in 0..CELL_COUNT {
                if gen.puzzle[i] != 0 {
                    assert_eq!(gen.puzzle[i], gen.solution[i]);
                }
            }
            // Sanity print for test inspection
            eprintln!(
                "Generated {:?} with {} clues in {:.2} ms",
                diff,
                gen.clue_count,
                elapsed.as_secs_f64() * 1000.0
            );
        }
    }

    #[test]
    fn daily_puzzle_is_deterministic() {
        let d1 = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        let d2 = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        let p1a = generate_daily_puzzle(d1);
        let p1b = generate_daily_puzzle(d1);
        let p2 = generate_daily_puzzle(d2);

        assert_eq!(p1a.puzzle, p1b.puzzle);
        assert_eq!(p1a.solution, p1b.solution);
        assert_ne!(p1a.puzzle, p2.puzzle);
        assert_eq!(count_solutions(&p1a.puzzle, 2), 1);
    }

    #[test]
    fn conflict_detection_checks_row_col_box() {
        let mut board = [0u8; CELL_COUNT];
        board[idx(0, 0)] = 4;
        board[idx(0, 5)] = 4; // row conflict
        board[idx(3, 3)] = 7;
        board[idx(7, 3)] = 7; // col conflict
        board[idx(6, 6)] = 9;
        board[idx(8, 8)] = 9; // box conflict
        board[idx(4, 4)] = 2; // unique

        let c = compute_conflicts(&board);
        assert!(c[idx(0, 0)] && c[idx(0, 5)]);
        assert!(c[idx(3, 3)] && c[idx(7, 3)]);
        assert!(c[idx(6, 6)] && c[idx(8, 8)]);
        assert!(!c[idx(4, 4)]);
    }

    #[test]
    fn auto_prune_notes_clears_peers_and_self() {
        let mut notes = [digit_bit(3) | digit_bit(5); CELL_COUNT];
        auto_prune_notes(&mut notes, 4, 4, 5);
        assert_eq!(notes[idx(4, 4)], 0);
        // Same row
        assert_eq!(notes[idx(4, 0)], digit_bit(3));
        // Same col
        assert_eq!(notes[idx(0, 4)], digit_bit(3));
        // Same box
        assert_eq!(notes[idx(3, 3)], digit_bit(3));
        // Unrelated cell untouched
        assert_eq!(notes[idx(0, 0)], digit_bit(3) | digit_bit(5));
    }

    #[test]
    fn hint_detects_naked_and_hidden_singles() {
        // Naked single: leave only R0C2 empty in CLASSIC_SOLUTION
        let mut board = parse_puzzle_text(CLASSIC_SOLUTION).unwrap();
        let target_val = board[idx(0, 2)];
        board[idx(0, 2)] = 0;
        let hint = find_hint(&board, None, None).unwrap();
        assert_eq!(hint.technique, HintTechnique::NakedSingle);
        assert_eq!((hint.row, hint.col, hint.digit), (0, 2, target_val));

        // Hidden single in row: place a scenario where no naked single exists, or a row has one spot for digit 9.
        let mut row_test = [0u8; CELL_COUNT];
        // Put 9 in all columns except column 8 of row 0, leaving row 0 empty so every cell has >1 candidate.
        row_test[idx(1, 0)] = 9;
        row_test[idx(2, 1)] = 9;
        row_test[idx(3, 2)] = 9;
        row_test[idx(4, 3)] = 9;
        row_test[idx(5, 4)] = 9;
        row_test[idx(6, 5)] = 9;
        row_test[idx(7, 6)] = 9;
        row_test[idx(8, 7)] = 9;
        let h2 = find_hint(&row_test, None, None).unwrap();
        assert_eq!(h2.technique, HintTechnique::HiddenSingleRow);
        assert_eq!((h2.row, h2.col, h2.digit), (0, 8, 9));
    }

    #[test]
    fn custom_puzzle_validation_works() {
        let valid = parse_puzzle_text(CLASSIC_PUZZLE).unwrap();
        assert!(matches!(
            validate_custom_puzzle(&valid),
            CustomValidation::Unique(_)
        ));

        let mut conflict = valid;
        conflict[idx(0, 1)] = conflict[idx(0, 0)];
        assert_eq!(
            validate_custom_puzzle(&conflict),
            CustomValidation::HasConflicts
        );

        let empty = [0u8; CELL_COUNT];
        assert_eq!(
            validate_custom_puzzle(&empty),
            CustomValidation::TooFewClues(0)
        );

        let formatted = "
            +-------+-------+-------+
            | 5 3 . | . 7 . | . . . |
            | 6 . . | 1 9 5 | . . . |
            | . 9 8 | . . . | . 6 . |
            +-------+-------+-------+
            | 8 . . | . 6 . | . . 3 |
            | 4 . . | 8 . 3 | . . 1 |
            | 7 . . | . 2 . | . . 6 |
            +-------+-------+-------+
            | . 6 . | . . . | 2 8 . |
            | . . . | 4 1 9 | . . 5 |
            | . . . | . 8 . | . 7 9 |
            +-------+-------+-------+
        ";
        assert_eq!(parse_puzzle_text(formatted).unwrap(), valid);
        assert_eq!(format_puzzle_compact(&valid).len(), 81);
    }

    #[test]
    fn prefs_record_win_and_streak() {
        let mut prefs = SudokuPrefs::default();
        let d = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        assert!(prefs.record_win(GameMode::Daily { date: d, difficulty: Difficulty::Hard }, 240, 0));
        assert_eq!(prefs.best_times[Difficulty::Hard.index()], Some(240));
        assert_eq!(prefs.daily_solved_count, 1);
        assert_eq!(prefs.current_streak, 1);
        assert!(!prefs.record_win(GameMode::Daily { date: d, difficulty: Difficulty::Hard }, 300, 0));
        assert_eq!(prefs.daily_solved_count, 1); // same date not double-counted
        assert_eq!(prefs.best_times[Difficulty::Hard.index()], Some(240));
        assert!(prefs.record_win(GameMode::Standard(Difficulty::Hard), 180, 0));
        assert_eq!(prefs.best_times[Difficulty::Hard.index()], Some(180));
        assert_eq!(prefs.best_streak, 3);
    }
}
