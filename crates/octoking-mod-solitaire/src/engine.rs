use serde::{Deserialize, Serialize};

pub const MIN_DEAL_NUMBER: u64 = 1;
pub const MAX_DEAL_NUMBER: u64 = 999_999;

/// Playing card suit (rendered via `egui::Painter`, never Unicode glyphs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Suit {
    Clubs,
    Diamonds,
    Hearts,
    Spades,
}

impl Suit {
    pub const ALL: [Suit; 4] = [Suit::Clubs, Suit::Diamonds, Suit::Hearts, Suit::Spades];

    pub fn is_red(self) -> bool {
        matches!(self, Suit::Diamonds | Suit::Hearts)
    }

    pub fn foundation_index(self) -> usize {
        match self {
            Suit::Clubs => 0,
            Suit::Diamonds => 1,
            Suit::Hearts => 2,
            Suit::Spades => 3,
        }
    }

    pub fn from_foundation_index(idx: usize) -> Self {
        Self::ALL[idx.min(3)]
    }

    pub fn name(self) -> &'static str {
        match self {
            Suit::Clubs => "Clubs",
            Suit::Diamonds => "Diamonds",
            Suit::Hearts => "Hearts",
            Suit::Spades => "Spades",
        }
    }
}

/// Playing card with rank `1` (Ace) through `13` (King).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Card {
    pub suit: Suit,
    pub rank: u8,
    pub face_up: bool,
}

impl Card {
    pub fn new(suit: Suit, rank: u8, face_up: bool) -> Self {
        Self {
            suit,
            rank,
            face_up,
        }
    }

    pub fn is_red(self) -> bool {
        self.suit.is_red()
    }

    pub fn rank_label(self) -> &'static str {
        match self.rank {
            1 => "A",
            2 => "2",
            3 => "3",
            4 => "4",
            5 => "5",
            6 => "6",
            7 => "7",
            8 => "8",
            9 => "9",
            10 => "10",
            11 => "J",
            12 => "Q",
            13 => "K",
            _ => "?",
        }
    }

    pub fn short_name(self) -> String {
        format!("{} of {}", self.rank_label(), self.suit.name())
    }
}

/// Six selectable procedural card back patterns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum CardBack {
    #[default]
    NavyCrosshatch,
    OctoKingCrown,
    EmeraldDiamond,
    CrimsonCheck,
    GoldenSunburst,
    TealWave,
}

impl CardBack {
    pub const ALL: [CardBack; 6] = [
        CardBack::NavyCrosshatch,
        CardBack::OctoKingCrown,
        CardBack::EmeraldDiamond,
        CardBack::CrimsonCheck,
        CardBack::GoldenSunburst,
        CardBack::TealWave,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CardBack::NavyCrosshatch => "Classic Navy Crosshatch",
            CardBack::OctoKingCrown => "OctoKing Purple Crown",
            CardBack::EmeraldDiamond => "Emerald Diamond",
            CardBack::CrimsonCheck => "Crimson Check",
            CardBack::GoldenSunburst => "Golden Sunburst",
            CardBack::TealWave => "Teal Wave",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ScoringMode {
    #[default]
    Standard,
    Vegas,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PileLoc {
    Stock,
    Waste,
    Foundation(usize),
    Tableau(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoveHint {
    pub from: PileLoc,
    pub from_card_idx: usize,
    pub to: PileLoc,
    pub description: &'static str,
}

/// Persisted preferences and statistics stored under `"solitaire_prefs"`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SolitairePrefs {
    pub draw_three: bool,
    pub vegas_mode: bool,
    pub vegas_cumulative: bool,
    pub recycle_penalty: bool,
    pub card_back: CardBack,
    pub games_played: u32,
    pub games_won: u32,
    pub current_streak: u32,
    pub best_streak: u32,
    pub best_score: i32,
    pub vegas_bankroll: i32,
}

impl Default for SolitairePrefs {
    fn default() -> Self {
        Self {
            draw_three: false,
            vegas_mode: false,
            vegas_cumulative: false,
            recycle_penalty: false,
            card_back: CardBack::OctoKingCrown,
            games_played: 0,
            games_won: 0,
            current_streak: 0,
            best_streak: 0,
            best_score: 0,
            vegas_bankroll: 0,
        }
    }
}

impl SolitairePrefs {
    pub fn scoring_mode(&self) -> ScoringMode {
        if self.vegas_mode {
            ScoringMode::Vegas
        } else {
            ScoringMode::Standard
        }
    }

    pub fn win_percent(&self) -> f32 {
        if self.games_played == 0 {
            0.0
        } else {
            (self.games_won as f32 / self.games_played as f32) * 100.0
        }
    }

    pub fn reset_stats(&mut self) {
        self.games_played = 0;
        self.games_won = 0;
        self.current_streak = 0;
        self.best_streak = 0;
        self.best_score = 0;
        self.vegas_bankroll = 0;
    }
}

/// Lightweight deterministic SplitMix64 PRNG (zero external crates).
#[derive(Debug, Clone)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed.wrapping_add(0x9E37_79B9_7F4A_7C15),
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut z = self.state;
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn gen_range(&mut self, upper: usize) -> usize {
        if upper <= 1 {
            0
        } else {
            (self.next_u64() as usize) % upper
        }
    }
}

pub fn random_deal_number(salt: u64) -> u64 {
    let nanos = chrono::Utc::now()
        .timestamp_nanos_opt()
        .unwrap_or(1_234_567) as u64;
    let mut rng = SplitMix64::new(nanos ^ salt.wrapping_mul(0x517C_C1B7_2722_0A95));
    (rng.next_u64() % MAX_DEAL_NUMBER) + MIN_DEAL_NUMBER
}

/// Complete game state snapshot for unlimited Undo.
#[derive(Debug, Clone)]
pub struct SolitaireSnapshot {
    pub stock: Vec<Card>,
    pub waste: Vec<Card>,
    pub foundations: [Vec<Card>; 4],
    pub tableau: [Vec<Card>; 7],
    pub score: i32,
    pub moves: u32,
    pub stock_recycles: u32,
}

/// Complete Klondike Solitaire state machine.
#[derive(Debug, Clone)]
pub struct SolitaireGame {
    pub stock: Vec<Card>,
    pub waste: Vec<Card>,
    pub foundations: [Vec<Card>; 4],
    pub tableau: [Vec<Card>; 7],
    pub deal_number: u64,
    pub draw_three: bool,
    pub scoring_mode: ScoringMode,
    pub recycle_penalty: bool,
    pub score: i32,
    pub moves: u32,
    pub stock_recycles: u32,
    pub elapsed_secs: f64,
    pub started: bool,
    pub won: bool,
    pub counted_as_played: bool,
    pub undo_stack: Vec<SolitaireSnapshot>,
}

impl SolitaireGame {
    pub fn new_deal(deal_number: u64, prefs: &SolitairePrefs) -> Self {
        let deal = deal_number.clamp(MIN_DEAL_NUMBER, MAX_DEAL_NUMBER);
        let mut deck = Vec::with_capacity(52);
        for suit in Suit::ALL {
            for rank in 1..=13 {
                deck.push(Card::new(suit, rank, false));
            }
        }

        // Fisher-Yates shuffle driven by deterministic SplitMix64.
        let mut rng = SplitMix64::new(deal);
        for i in (1..deck.len()).rev() {
            let j = rng.gen_range(i + 1);
            deck.swap(i, j);
        }

        let mut tableau: [Vec<Card>; 7] = Default::default();
        let mut cursor = 0;
        for (col, pile) in tableau.iter_mut().enumerate() {
            for row in 0..=col {
                let mut card = deck[cursor];
                cursor += 1;
                card.face_up = row == col;
                pile.push(card);
            }
        }

        let stock: Vec<Card> = deck[cursor..].to_vec();
        let starting_score = if prefs.vegas_mode {
            if prefs.vegas_cumulative {
                prefs.vegas_bankroll - 52
            } else {
                -52
            }
        } else {
            0
        };

        Self {
            stock,
            waste: Vec::new(),
            foundations: Default::default(),
            tableau,
            deal_number: deal,
            draw_three: prefs.draw_three,
            scoring_mode: prefs.scoring_mode(),
            recycle_penalty: prefs.recycle_penalty,
            score: starting_score,
            moves: 0,
            stock_recycles: 0,
            elapsed_secs: 0.0,
            started: false,
            won: false,
            counted_as_played: false,
            undo_stack: Vec::new(),
        }
    }

    pub fn snapshot(&self) -> SolitaireSnapshot {
        SolitaireSnapshot {
            stock: self.stock.clone(),
            waste: self.waste.clone(),
            foundations: self.foundations.clone(),
            tableau: self.tableau.clone(),
            score: self.score,
            moves: self.moves,
            stock_recycles: self.stock_recycles,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty() && !self.won
    }

    pub fn undo(&mut self) -> bool {
        if self.won {
            return false;
        }
        if let Some(snap) = self.undo_stack.pop() {
            self.stock = snap.stock;
            self.waste = snap.waste;
            self.foundations = snap.foundations;
            self.tableau = snap.tableau;
            self.score = snap.score;
            self.moves = snap.moves;
            self.stock_recycles = snap.stock_recycles;
            self.won = false;
            true
        } else {
            false
        }
    }

    /// Maximum allowed stock recycles in Vegas mode (None = unlimited).
    pub fn max_recycles(&self) -> Option<u32> {
        match self.scoring_mode {
            ScoringMode::Standard => None,
            ScoringMode::Vegas => {
                if self.draw_three {
                    Some(2) // 3 total passes
                } else {
                    Some(0) // 1 total pass
                }
            }
        }
    }

    pub fn can_recycle_stock(&self) -> bool {
        if !self.stock.is_empty() || self.waste.is_empty() {
            return false;
        }
        match self.max_recycles() {
            None => true,
            Some(limit) => self.stock_recycles < limit,
        }
    }

    pub fn draw_from_stock(&mut self) -> bool {
        if self.won {
            return false;
        }

        if !self.stock.is_empty() {
            self.undo_stack.push(self.snapshot());
            self.started = true;
            let count = if self.draw_three { 3 } else { 1 };
            let actual = count.min(self.stock.len());
            for _ in 0..actual {
                if let Some(mut card) = self.stock.pop() {
                    card.face_up = true;
                    self.waste.push(card);
                }
            }
            self.moves += 1;
            true
        } else if self.can_recycle_stock() {
            self.undo_stack.push(self.snapshot());
            self.started = true;
            while let Some(mut card) = self.waste.pop() {
                card.face_up = false;
                self.stock.push(card);
            }
            self.stock_recycles += 1;
            if self.scoring_mode == ScoringMode::Standard && self.recycle_penalty {
                let penalty = if self.draw_three { 20 } else { 100 };
                self.score = (self.score - penalty).max(0);
            }
            self.moves += 1;
            true
        } else {
            false
        }
    }

    pub fn is_valid_tableau_run(&self, col: usize, start_idx: usize) -> bool {
        if col >= 7 {
            return false;
        }
        let pile = &self.tableau[col];
        if start_idx >= pile.len() || !pile[start_idx].face_up {
            return false;
        }
        for i in start_idx..pile.len().saturating_sub(1) {
            let upper = pile[i];
            let lower = pile[i + 1];
            if !lower.face_up {
                return false;
            }
            if upper.is_red() == lower.is_red() || upper.rank != lower.rank + 1 {
                return false;
            }
        }
        true
    }

    pub fn can_move_card_to_tableau(&self, card: Card, col: usize) -> bool {
        if col >= 7 || !card.face_up {
            return false;
        }
        match self.tableau[col].last() {
            None => card.rank == 13, // Only King on empty column
            Some(target) => {
                target.face_up && target.is_red() != card.is_red() && target.rank == card.rank + 1
            }
        }
    }

    pub fn can_move_card_to_foundation(&self, card: Card, found_idx: usize) -> bool {
        if found_idx >= 4 || !card.face_up {
            return false;
        }
        match self.foundations[found_idx].last() {
            None => card.rank == 1 && card.suit.foundation_index() == found_idx,
            Some(top) => top.suit == card.suit && card.rank == top.rank + 1,
        }
    }

    pub fn matching_foundation_for(&self, card: Card) -> Option<usize> {
        let idx = card.suit.foundation_index();
        if self.can_move_card_to_foundation(card, idx) {
            Some(idx)
        } else {
            None
        }
    }

    pub fn can_execute_move(&self, from: PileLoc, start_idx: usize, to: PileLoc) -> bool {
        if self.won || from == to {
            return false;
        }
        match from {
            PileLoc::Stock => false,
            PileLoc::Waste => {
                if self.waste.is_empty() || start_idx != self.waste.len() - 1 {
                    return false;
                }
                let card = self.waste[start_idx];
                match to {
                    PileLoc::Tableau(col) => self.can_move_card_to_tableau(card, col),
                    PileLoc::Foundation(f) => self.can_move_card_to_foundation(card, f),
                    _ => false,
                }
            }
            PileLoc::Foundation(src_f) => {
                if src_f >= 4
                    || self.foundations[src_f].is_empty()
                    || start_idx != self.foundations[src_f].len() - 1
                {
                    return false;
                }
                let card = self.foundations[src_f][start_idx];
                match to {
                    PileLoc::Tableau(col) => self.can_move_card_to_tableau(card, col),
                    _ => false,
                }
            }
            PileLoc::Tableau(src_col) => {
                if !self.is_valid_tableau_run(src_col, start_idx) {
                    return false;
                }
                let moving_len = self.tableau[src_col].len() - start_idx;
                let lead = self.tableau[src_col][start_idx];
                match to {
                    PileLoc::Tableau(dst_col) => {
                        dst_col != src_col && self.can_move_card_to_tableau(lead, dst_col)
                    }
                    PileLoc::Foundation(f) => {
                        moving_len == 1 && self.can_move_card_to_foundation(lead, f)
                    }
                    _ => false,
                }
            }
        }
    }

    /// Execute a validated move. Returns `true` if a card was flipped face-up.
    pub fn execute_move(&mut self, from: PileLoc, start_idx: usize, to: PileLoc) -> Option<bool> {
        if !self.can_execute_move(from, start_idx, to) {
            return None;
        }

        self.undo_stack.push(self.snapshot());
        self.started = true;

        let moving: Vec<Card> = match from {
            PileLoc::Waste => vec![self.waste.pop()?],
            PileLoc::Foundation(f) => vec![self.foundations[f].pop()?],
            PileLoc::Tableau(col) => self.tableau[col].split_off(start_idx),
            PileLoc::Stock => return None,
        };

        let mut flipped = false;
        if let PileLoc::Tableau(col) = from {
            if let Some(top) = self.tableau[col].last_mut() {
                if !top.face_up {
                    top.face_up = true;
                    flipped = true;
                }
            }
        }

        match to {
            PileLoc::Tableau(col) => self.tableau[col].extend(moving),
            PileLoc::Foundation(f) => self.foundations[f].extend(moving),
            _ => {}
        }

        self.apply_move_score(from, to, flipped);
        self.moves += 1;

        if self.is_won() {
            self.won = true;
        }

        Some(flipped)
    }

    fn apply_move_score(&mut self, from: PileLoc, to: PileLoc, flipped: bool) {
        match self.scoring_mode {
            ScoringMode::Standard => {
                let mut delta = 0;
                match (from, to) {
                    (PileLoc::Waste, PileLoc::Tableau(_)) => delta += 5,
                    (PileLoc::Waste, PileLoc::Foundation(_)) => delta += 10,
                    (PileLoc::Tableau(_), PileLoc::Foundation(_)) => delta += 10,
                    (PileLoc::Foundation(_), PileLoc::Tableau(_)) => delta -= 15,
                    _ => {}
                }
                if flipped {
                    delta += 5;
                }
                self.score = (self.score + delta).max(0);
            }
            ScoringMode::Vegas => match (from, to) {
                (_, PileLoc::Foundation(_)) => self.score += 5,
                (PileLoc::Foundation(_), _) => self.score -= 5,
                _ => {}
            },
        }
    }

    /// Attempt to send the exposed card at `(from, card_idx)` to its matching foundation.
    pub fn auto_send_to_foundation(&mut self, from: PileLoc, card_idx: usize) -> Option<usize> {
        let card = match from {
            PileLoc::Waste => {
                if card_idx + 1 != self.waste.len() {
                    return None;
                }
                *self.waste.last()?
            }
            PileLoc::Tableau(col) => {
                if col >= 7 || card_idx + 1 != self.tableau[col].len() {
                    return None;
                }
                *self.tableau[col].last()?
            }
            _ => return None,
        };
        let found_idx = self.matching_foundation_for(card)?;
        self.execute_move(from, card_idx, PileLoc::Foundation(found_idx))?;
        Some(found_idx)
    }

    pub fn foundation_count(&self) -> usize {
        self.foundations.iter().map(|f| f.len()).sum()
    }

    pub fn is_won(&self) -> bool {
        self.foundation_count() == 52
    }

    pub fn tableau_all_face_up(&self) -> bool {
        self.tableau
            .iter()
            .all(|pile| pile.iter().all(|c| c.face_up))
    }

    /// True when the board is ready for automatic foundation cascade.
    pub fn can_auto_complete(&self) -> bool {
        !self.won && !self.is_won() && self.tableau_all_face_up()
    }

    /// Picks the next legal card to send to a foundation during Auto-Complete.
    /// Returns `(from, card_idx, card, found_idx)` before executing it, so the UI can animate it!
    pub fn next_auto_complete_card(&self) -> Option<(PileLoc, usize, Card, usize)> {
        if self.won {
            return None;
        }
        // Prefer lowest rank across waste and tableau for a silky classic cascade.
        let mut best: Option<(PileLoc, usize, Card, usize)> = None;

        if let Some(card) = self.waste.last().copied() {
            if let Some(f) = self.matching_foundation_for(card) {
                best = Some((PileLoc::Waste, self.waste.len() - 1, card, f));
            }
        }

        for col in 0..7 {
            if let Some(card) = self.tableau[col].last().copied() {
                if let Some(f) = self.matching_foundation_for(card) {
                    let replace = match best {
                        None => true,
                        Some((_, _, b, _)) => card.rank < b.rank,
                    };
                    if replace {
                        best = Some((PileLoc::Tableau(col), self.tableau[col].len() - 1, card, f));
                    }
                }
            }
        }

        best
    }

    /// Smart hint engine highlighting the highest-value legal move.
    pub fn find_hint(&self) -> Option<MoveHint> {
        if self.won {
            return None;
        }

        // 1. Move any top card to foundation if it's safe (Ace/2 or lowest needed).
        if let Some(card) = self.waste.last().copied() {
            if let Some(f) = self.matching_foundation_for(card) {
                if card.rank <= 2 {
                    return Some(MoveHint {
                        from: PileLoc::Waste,
                        from_card_idx: self.waste.len() - 1,
                        to: PileLoc::Foundation(f),
                        description: "Play waste card to foundation",
                    });
                }
            }
        }
        for col in 0..7 {
            if let Some(card) = self.tableau[col].last().copied() {
                if let Some(f) = self.matching_foundation_for(card) {
                    if card.rank <= 2 {
                        return Some(MoveHint {
                            from: PileLoc::Tableau(col),
                            from_card_idx: self.tableau[col].len() - 1,
                            to: PileLoc::Foundation(f),
                            description: "Play card to foundation",
                        });
                    }
                }
            }
        }

        // 2. Move a tableau run that exposes a face-down card or clears a non-empty column.
        for src in 0..7 {
            let pile = &self.tableau[src];
            if pile.is_empty() {
                continue;
            }
            let Some(first_up) = pile.iter().position(|c| c.face_up) else {
                continue;
            };
            let lead = pile[first_up];
            let exposes_hidden = first_up > 0;
            // Don't suggest moving a King from one empty-base column to another empty column.
            if !exposes_hidden && lead.rank == 13 {
                continue;
            }
            for dst in 0..7 {
                if dst == src {
                    continue;
                }
                if self.tableau[dst].is_empty() && !exposes_hidden {
                    continue;
                }
                if self.can_move_card_to_tableau(lead, dst)
                    && self.is_valid_tableau_run(src, first_up)
                {
                    return Some(MoveHint {
                        from: PileLoc::Tableau(src),
                        from_card_idx: first_up,
                        to: PileLoc::Tableau(dst),
                        description: if exposes_hidden {
                            "Uncover face-down card"
                        } else {
                            "Move stack onto tableau"
                        },
                    });
                }
            }
        }

        // 3. Any legal move from waste or tableau to foundation.
        for col in 0..7 {
            if let Some(card) = self.tableau[col].last().copied() {
                if let Some(f) = self.matching_foundation_for(card) {
                    return Some(MoveHint {
                        from: PileLoc::Tableau(col),
                        from_card_idx: self.tableau[col].len() - 1,
                        to: PileLoc::Foundation(f),
                        description: "Move card to foundation",
                    });
                }
            }
        }
        if let Some(card) = self.waste.last().copied() {
            if let Some(f) = self.matching_foundation_for(card) {
                return Some(MoveHint {
                    from: PileLoc::Waste,
                    from_card_idx: self.waste.len() - 1,
                    to: PileLoc::Foundation(f),
                    description: "Move waste card to foundation",
                });
            }
        }

        // 4. Move waste card to tableau.
        if let Some(card) = self.waste.last().copied() {
            for dst in 0..7 {
                if self.can_move_card_to_tableau(card, dst) {
                    return Some(MoveHint {
                        from: PileLoc::Waste,
                        from_card_idx: self.waste.len() - 1,
                        to: PileLoc::Tableau(dst),
                        description: "Play waste card to tableau",
                    });
                }
            }
        }

        // 5. Draw from stock or recycle.
        if !self.stock.is_empty() {
            return Some(MoveHint {
                from: PileLoc::Stock,
                from_card_idx: self.stock.len() - 1,
                to: PileLoc::Waste,
                description: "Draw from stock",
            });
        }
        if self.can_recycle_stock() {
            return Some(MoveHint {
                from: PileLoc::Stock,
                from_card_idx: 0,
                to: PileLoc::Waste,
                description: "Recycle waste into stock",
            });
        }

        None
    }

    #[cfg(test)]
    pub fn cards_in_all_piles(&self) -> Vec<Card> {
        let mut all = Vec::with_capacity(52);
        all.extend_from_slice(&self.stock);
        all.extend_from_slice(&self.waste);
        for f in &self.foundations {
            all.extend_from_slice(f);
        }
        for t in &self.tableau {
            all.extend_from_slice(t);
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn default_game(deal: u64) -> SolitaireGame {
        SolitaireGame::new_deal(deal, &SolitairePrefs::default())
    }

    #[test]
    fn deterministic_deal_has_52_unique_cards_and_replays_identically() {
        let g1 = default_game(42_069);
        let g2 = default_game(42_069);
        let g3 = default_game(42_070);

        assert_eq!(g1.cards_in_all_piles(), g2.cards_in_all_piles());
        assert_ne!(g1.cards_in_all_piles(), g3.cards_in_all_piles());

        let mut seen = HashSet::new();
        for card in g1.cards_in_all_piles() {
            assert!((1..=13).contains(&card.rank));
            assert!(seen.insert((card.suit, card.rank)), "duplicate card found");
        }
        assert_eq!(seen.len(), 52);

        // Classic Klondike layout: tableau sizes 1..=7, top face-up, stock 24 face-down.
        assert_eq!(g1.stock.len(), 24);
        assert!(g1.stock.iter().all(|c| !c.face_up));
        assert!(g1.waste.is_empty());
        for (col, pile) in g1.tableau.iter().enumerate() {
            assert_eq!(pile.len(), col + 1);
            for (row, c) in pile.iter().enumerate() {
                assert_eq!(c.face_up, row == col);
            }
        }
    }

    #[test]
    fn tableau_move_rules_alternating_descending_and_king_on_empty() {
        let mut g = default_game(1);
        for pile in &mut g.tableau {
            pile.clear();
        }
        g.tableau[0].push(Card::new(Suit::Spades, 8, true));
        g.tableau[1].push(Card::new(Suit::Hearts, 7, true));
        g.tableau[2].push(Card::new(Suit::Clubs, 7, true));
        g.tableau[3].push(Card::new(Suit::Diamonds, 13, true));
        g.tableau[4].push(Card::new(Suit::Hearts, 12, true));

        // Red 7 on Black 8: legal.
        assert!(g.can_execute_move(PileLoc::Tableau(1), 0, PileLoc::Tableau(0)));
        // Black 7 on Black 8: illegal.
        assert!(!g.can_execute_move(PileLoc::Tableau(2), 0, PileLoc::Tableau(0)));
        // King on empty column 5: legal.
        assert!(g.can_execute_move(PileLoc::Tableau(3), 0, PileLoc::Tableau(5)));
        // Queen on empty column 5: illegal.
        assert!(!g.can_execute_move(PileLoc::Tableau(4), 0, PileLoc::Tableau(5)));

        // Stack move preserving order.
        let flipped = g.execute_move(PileLoc::Tableau(1), 0, PileLoc::Tableau(0));
        assert_eq!(flipped, Some(false));
        assert_eq!(g.tableau[0].len(), 2);
        assert!(g.is_valid_tableau_run(0, 0));
    }

    #[test]
    fn foundation_rules_ace_first_same_suit_ascending() {
        let mut g = default_game(1);
        for pile in &mut g.tableau {
            pile.clear();
        }
        let h_ace = Card::new(Suit::Hearts, 1, true);
        let h_two = Card::new(Suit::Hearts, 2, true);
        let d_two = Card::new(Suit::Diamonds, 2, true);
        let h_idx = Suit::Hearts.foundation_index();

        assert!(g.can_move_card_to_foundation(h_ace, h_idx));
        assert!(!g.can_move_card_to_foundation(h_ace, Suit::Spades.foundation_index()));
        assert!(!g.can_move_card_to_foundation(h_two, h_idx));

        g.waste.push(h_ace);
        assert_eq!(g.auto_send_to_foundation(PileLoc::Waste, 0), Some(h_idx));
        assert_eq!(g.score, 10);

        assert!(g.can_move_card_to_foundation(h_two, h_idx));
        assert!(!g.can_move_card_to_foundation(d_two, h_idx));

        g.tableau[0].push(h_two);
        assert_eq!(
            g.auto_send_to_foundation(PileLoc::Tableau(0), 0),
            Some(h_idx)
        );
        assert_eq!(g.foundations[h_idx].len(), 2);
        assert_eq!(g.score, 20);

        // Moving back from foundation to tableau deducts 15 in Standard scoring.
        g.tableau[1].push(Card::new(Suit::Spades, 3, true));
        assert!(g.execute_move(PileLoc::Foundation(h_idx), 1, PileLoc::Tableau(1)).is_some());
        assert_eq!(g.score, 5);
    }

    #[test]
    fn draw_1_and_draw_3_cycling_and_vegas_limits() {
        // Draw 1 Standard
        let prefs1 = SolitairePrefs {
            draw_three: false,
            recycle_penalty: true,
            ..Default::default()
        };
        let mut g1 = SolitaireGame::new_deal(7, &prefs1);
        assert!(g1.draw_from_stock());
        assert_eq!(g1.stock.len(), 23);
        assert_eq!(g1.waste.len(), 1);
        assert!(g1.waste[0].face_up);

        while !g1.stock.is_empty() {
            assert!(g1.draw_from_stock());
        }
        assert_eq!(g1.waste.len(), 24);
        assert!(g1.can_recycle_stock());
        assert!(g1.draw_from_stock()); // recycle
        assert_eq!(g1.stock.len(), 24);
        assert!(g1.waste.is_empty());
        assert_eq!(g1.stock_recycles, 1);

        // Draw 3 Standard
        let prefs3 = SolitairePrefs {
            draw_three: true,
            ..Default::default()
        };
        let mut g3 = SolitaireGame::new_deal(7, &prefs3);
        assert!(g3.draw_from_stock());
        assert_eq!(g3.stock.len(), 21);
        assert_eq!(g3.waste.len(), 3);
        assert!(g3.waste.iter().all(|c| c.face_up));

        // Vegas Draw 1 allows 0 recycles.
        let vegas1 = SolitairePrefs {
            draw_three: false,
            vegas_mode: true,
            ..Default::default()
        };
        let mut gv1 = SolitaireGame::new_deal(7, &vegas1);
        assert_eq!(gv1.score, -52);
        while !gv1.stock.is_empty() {
            assert!(gv1.draw_from_stock());
        }
        assert!(!gv1.can_recycle_stock());
        assert!(!gv1.draw_from_stock());

        // Vegas Draw 3 allows 2 recycles (3 total passes).
        let vegas3 = SolitairePrefs {
            draw_three: true,
            vegas_mode: true,
            ..Default::default()
        };
        let mut gv3 = SolitaireGame::new_deal(7, &vegas3);
        for pass in 0..3 {
            while !gv3.stock.is_empty() {
                assert!(gv3.draw_from_stock());
            }
            if pass < 2 {
                assert!(gv3.can_recycle_stock());
                assert!(gv3.draw_from_stock());
            } else {
                assert!(!gv3.can_recycle_stock());
            }
        }
    }

    #[test]
    fn undo_restores_exact_state_and_win_detection() {
        let mut g = default_game(123);
        let original = g.snapshot();

        assert!(g.draw_from_stock());
        assert!(g.draw_from_stock());
        assert_eq!(g.moves, 2);

        assert!(g.undo());
        assert_eq!(g.moves, 1);
        assert!(g.undo());
        assert_eq!(g.moves, original.moves);
        assert_eq!(g.score, original.score);
        assert_eq!(g.stock, original.stock);
        assert_eq!(g.waste, original.waste);
        assert!(!g.undo());

        // Construct a 1-move-from-win board to test auto-complete & win detection.
        let mut win_g = default_game(1);
        win_g.stock.clear();
        win_g.waste.clear();
        for pile in &mut win_g.tableau {
            pile.clear();
        }
        for (f_idx, suit) in Suit::ALL.iter().enumerate() {
            let max_r = if f_idx == 3 { 12 } else { 13 };
            for r in 1..=max_r {
                win_g.foundations[f_idx].push(Card::new(*suit, r, true));
            }
        }
        win_g.tableau[0].push(Card::new(Suit::Spades, 13, true));
        assert!(win_g.can_auto_complete());
        let next = win_g.next_auto_complete_card().expect("expected final king");
        assert_eq!(next.3, Suit::Spades.foundation_index());
        win_g.execute_move(next.0, next.1, PileLoc::Foundation(next.3));
        assert!(win_g.is_won());
        assert!(win_g.won);
        assert!(!win_g.can_auto_complete());
    }

    #[test]
    fn flipping_tableau_card_awards_points_in_standard() {
        let mut g = default_game(1);
        for pile in &mut g.tableau {
            pile.clear();
        }
        g.tableau[0].push(Card::new(Suit::Clubs, 10, false));
        g.tableau[0].push(Card::new(Suit::Hearts, 7, true));
        g.tableau[1].push(Card::new(Suit::Spades, 8, true));

        let flipped = g.execute_move(PileLoc::Tableau(0), 1, PileLoc::Tableau(1));
        assert_eq!(flipped, Some(true));
        assert!(g.tableau[0][0].face_up);
        assert_eq!(g.score, 5);
    }
}
