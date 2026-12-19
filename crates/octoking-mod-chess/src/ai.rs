//! Chess engine & rules module built on the MIT-licensed `cozy-chess` crate.
//!
//! Provides:
//! - Full FIDE move legality (castling, en passant, promotion, check, checkmate, stalemate,
//!   50-move rule, insufficient material, threefold repetition).
//! - Standard Algebraic Notation (SAN) formatting for move history.
//! - Variable-difficulty AI (Levels 1–5) using tapered PeSTO Piece-Square Tables,
//!   iterative deepening Negamax with Alpha-Beta pruning, Quiescence search, MVV-LVA
//!   ordering, Zobrist Transposition Table, and a compact classic Opening Book.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use cozy_chess::{Board, Color, File, GameStatus, Move, Piece, Rank, Square};
use serde::{Deserialize, Serialize};

/// 5 variable difficulty levels for the Purple Octopus opponent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Difficulty {
    BabySquid = 0,
    CasualTentacle = 1,
    #[default]
    CleverKraken = 2,
    RoyalOctoKing = 3,
    DeepSeaMaster = 4,
}

impl Difficulty {
    pub const ALL: [Self; 5] = [
        Self::BabySquid,
        Self::CasualTentacle,
        Self::CleverKraken,
        Self::RoyalOctoKing,
        Self::DeepSeaMaster,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::BabySquid => "Lv 1: Baby Squid (~600)",
            Self::CasualTentacle => "Lv 2: Casual Tentacle (~1000)",
            Self::CleverKraken => "Lv 3: Clever Kraken (~1400)",
            Self::RoyalOctoKing => "Lv 4: Royal OctoKing (~1800)",
            Self::DeepSeaMaster => "Lv 5: Deep Sea Master (~2100+)",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::BabySquid => "Lv 1: Baby Squid",
            Self::CasualTentacle => "Lv 2: Tentacle",
            Self::CleverKraken => "Lv 3: Kraken",
            Self::RoyalOctoKing => "Lv 4: OctoKing",
            Self::DeepSeaMaster => "Lv 5: Deep Master",
        }
    }

    fn search_depth(self) -> u8 {
        match self {
            Self::BabySquid => 1,
            Self::CasualTentacle => 2,
            Self::CleverKraken => 4,
            Self::RoyalOctoKing => 6,
            Self::DeepSeaMaster => 9,
        }
    }

    fn time_budget(self) -> Duration {
        match self {
            Self::BabySquid => Duration::from_millis(120),
            Self::CasualTentacle => Duration::from_millis(200),
            Self::CleverKraken => Duration::from_millis(400),
            Self::RoyalOctoKing => Duration::from_millis(700),
            Self::DeepSeaMaster => Duration::from_millis(1100),
        }
    }

    fn use_book(self) -> bool {
        matches!(
            self,
            Self::CleverKraken | Self::RoyalOctoKing | Self::DeepSeaMaster
        )
    }

    fn use_quiescence(self) -> bool {
        matches!(
            self,
            Self::CleverKraken | Self::RoyalOctoKing | Self::DeepSeaMaster
        )
    }

    fn score_noise_cp(self) -> i32 {
        match self {
            Self::BabySquid => 320,
            Self::CasualTentacle => 110,
            Self::CleverKraken => 18,
            Self::RoyalOctoKing => 0,
            Self::DeepSeaMaster => 0,
        }
    }

    /// Probability (0..100) of picking a random legal move on easy levels so beginners can win.
    fn blunder_chance_pct(self) -> u64 {
        match self {
            Self::BabySquid => 32,
            Self::CasualTentacle => 8,
            _ => 0,
        }
    }
}

/// Game ending reason (beyond cozy-chess's built-in status).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameOutcome {
    Ongoing,
    Checkmate { winner: Color },
    Stalemate,
    DrawFiftyMove,
    DrawRepetition,
    DrawInsufficientMaterial,
    Resigned { winner: Color },
}

impl GameOutcome {
    pub fn is_over(self) -> bool {
        self != Self::Ongoing
    }
}

/// Return all legal moves in the position.
pub fn legal_moves(board: &Board) -> Vec<Move> {
    let mut out = Vec::with_capacity(48);
    board.generate_moves(|piece_moves| {
        for mv in piece_moves {
            out.push(mv);
        }
        false
    });
    out
}

/// Return whether `mv` is a castling move (cozy-chess encodes castling as King -> Rook).
pub fn is_castling(board: &Board, mv: Move) -> bool {
    board.piece_on(mv.from) == Some(Piece::King)
        && board.color_on(mv.to) == Some(board.side_to_move())
        && board.piece_on(mv.to) == Some(Piece::Rook)
}

/// Canonical display/destination square for UI hit-testing (`e1h1` -> `g1`, etc.).
pub fn display_dest_square(board: &Board, mv: Move) -> Square {
    if is_castling(board, mv) {
        let dest_file = if mv.to.file() > mv.from.file() {
            File::G
        } else {
            File::C
        };
        Square::new(dest_file, mv.from.rank())
    } else {
        mv.to
    }
}

/// Material value used for UI advantage display (standard centipawns / 100).
pub fn piece_ui_value(piece: Piece) -> i32 {
    match piece {
        Piece::Pawn => 1,
        Piece::Knight => 3,
        Piece::Bishop => 3,
        Piece::Rook => 5,
        Piece::Queen => 9,
        Piece::King => 0,
    }
}

/// Compute captured pieces for both sides and White's material balance.
pub fn captured_material(board: &Board) -> (Vec<Piece>, Vec<Piece>, i32) {
    const START: [(Piece, u32); 5] = [
        (Piece::Queen, 1),
        (Piece::Rook, 2),
        (Piece::Bishop, 2),
        (Piece::Knight, 2),
        (Piece::Pawn, 8),
    ];

    let mut white_captured = Vec::new(); // black pieces captured by white
    let mut black_captured = Vec::new(); // white pieces captured by black
    let mut white_mat = 0_i32;
    let mut black_mat = 0_i32;

    for (piece, start_cnt) in START {
        let w_alive = board.colored_pieces(Color::White, piece).len();
        let b_alive = board.colored_pieces(Color::Black, piece).len();
        white_mat += w_alive as i32 * piece_ui_value(piece);
        black_mat += b_alive as i32 * piece_ui_value(piece);

        for _ in 0..start_cnt.saturating_sub(b_alive) {
            white_captured.push(piece);
        }
        for _ in 0..start_cnt.saturating_sub(w_alive) {
            black_captured.push(piece);
        }
    }

    (white_captured, black_captured, white_mat - black_mat)
}

/// Check for draw by insufficient material (K vs K, K+N vs K, K+B vs K, K+B vs K+B same color).
pub fn is_insufficient_material(board: &Board) -> bool {
    let pawns = board.pieces(Piece::Pawn);
    let rooks = board.pieces(Piece::Rook);
    let queens = board.pieces(Piece::Queen);
    if !pawns.is_empty() || !rooks.is_empty() || !queens.is_empty() {
        return false;
    }

    let knights = board.pieces(Piece::Knight);
    let bishops = board.pieces(Piece::Bishop);
    let minor_count = knights.len() + bishops.len();
    if minor_count <= 1 {
        return true;
    }
    if minor_count == 2 && knights.is_empty() {
        // Two bishops: insufficient only if both stand on the same square color.
        let mut iter = bishops.into_iter();
        if let (Some(a), Some(b)) = (iter.next(), iter.next()) {
            let ca = ((a.file() as u8) + (a.rank() as u8)) % 2;
            let cb = ((b.file() as u8) + (b.rank() as u8)) % 2;
            return ca == cb;
        }
    }
    false
}

/// Evaluate the full game outcome given the current position and Zobrist hash history.
pub fn check_outcome(board: &Board, hash_history: &[u64]) -> GameOutcome {
    match board.status() {
        GameStatus::Won => {
            return GameOutcome::Checkmate {
                winner: !board.side_to_move(),
            };
        }
        GameStatus::Drawn => {
            if legal_moves(board).is_empty() {
                return GameOutcome::Stalemate;
            }
            if board.halfmove_clock() >= 100 {
                return GameOutcome::DrawFiftyMove;
            }
            return GameOutcome::Stalemate;
        }
        GameStatus::Ongoing => {}
    }

    if is_insufficient_material(board) {
        return GameOutcome::DrawInsufficientMaterial;
    }
    if board.halfmove_clock() >= 100 {
        return GameOutcome::DrawFiftyMove;
    }
    let cur = board.hash();
    let reps = hash_history.iter().filter(|&&h| h == cur).count();
    if reps >= 3 {
        return GameOutcome::DrawRepetition;
    }
    GameOutcome::Ongoing
}

/// Check if a move captures an opponent piece (including en passant).
pub fn is_capture(board: &Board, mv: Move) -> bool {
    if is_castling(board, mv) {
        return false;
    }
    let mover = board.side_to_move();
    if board.color_on(mv.to) == Some(!mover) {
        return true;
    }
    // En passant capture: pawn moves diagonally onto an empty square.
    board.piece_on(mv.from) == Some(Piece::Pawn) && mv.from.file() != mv.to.file()
}

fn piece_san_letter(piece: Piece) -> &'static str {
    match piece {
        Piece::Pawn => "",
        Piece::Knight => "N",
        Piece::Bishop => "B",
        Piece::Rook => "R",
        Piece::Queen => "Q",
        Piece::King => "K",
    }
}

fn file_char(f: File) -> char {
    (b'a' + (f as u8)) as char
}

fn rank_char(r: Rank) -> char {
    (b'1' + (r as u8)) as char
}

/// Format a legal move in Standard Algebraic Notation (`e4`, `Nf3`, `Bxc6+`, `O-O`, `e8=Q#`).
pub fn format_san(board: &Board, mv: Move) -> String {
    let mut san = String::with_capacity(8);

    if is_castling(board, mv) {
        if mv.to.file() > mv.from.file() {
            san.push_str("O-O");
        } else {
            san.push_str("O-O-O");
        }
    } else if let Some(piece) = board.piece_on(mv.from) {
        let cap = is_capture(board, mv);
        if piece == Piece::Pawn {
            if cap {
                san.push(file_char(mv.from.file()));
                san.push('x');
            }
        } else {
            san.push_str(piece_san_letter(piece));
            // Disambiguation when another identical piece can reach the same square
            let all = legal_moves(board);
            let mut same_file = false;
            let mut same_rank = false;
            let mut ambig = false;
            for other in all {
                if other.from != mv.from
                    && other.to == mv.to
                    && board.piece_on(other.from) == Some(piece)
                    && !is_castling(board, other)
                {
                    ambig = true;
                    if other.from.file() == mv.from.file() {
                        same_file = true;
                    }
                    if other.from.rank() == mv.from.rank() {
                        same_rank = true;
                    }
                }
            }
            if ambig {
                if !same_file {
                    san.push(file_char(mv.from.file()));
                } else if !same_rank {
                    san.push(rank_char(mv.from.rank()));
                } else {
                    san.push(file_char(mv.from.file()));
                    san.push(rank_char(mv.from.rank()));
                }
            }
            if cap {
                san.push('x');
            }
        }

        san.push(file_char(mv.to.file()));
        san.push(rank_char(mv.to.rank()));

        if let Some(promo) = mv.promotion {
            san.push('=');
            san.push_str(piece_san_letter(promo));
        }
    }

    let mut next = board.clone();
    next.play_unchecked(mv);
    match next.status() {
        GameStatus::Won => san.push('#'),
        _ if !next.checkers().is_empty() => san.push('+'),
        _ => {}
    }

    san
}

/// Output from a background engine search.
#[derive(Debug, Clone)]
pub struct SearchResult {
    pub best_move: Option<Move>,
    pub score_cp: i32,
    pub depth: u8,
    pub nodes: u64,
    pub from_book: bool,
}

// ============================================================================
// Tapered PeSTO Evaluation Tables (White's perspective, index 0 = a8 .. 63 = h1)
// ============================================================================

const MG_VALUE: [i32; 6] = [82, 337, 365, 477, 1025, 0];
const EG_VALUE: [i32; 6] = [94, 281, 297, 512, 936, 0];
const PHASE_WEIGHT: [i32; 6] = [0, 1, 1, 2, 4, 0];

#[rustfmt::skip]
const MG_PAWN: [i32; 64] = [
      0,   0,   0,   0,   0,   0,  0,   0,
     98, 134,  61,  95,  68, 126, 34, -11,
     -6,   7,  26,  31,  65,  56, 25, -20,
    -14,  13,   6,  21,  23,  12, 17, -23,
    -27,  -2,  -5,  12,  17,   6, 10, -25,
    -26,  -4,  -4, -10,   3,   3, 33, -12,
    -35,  -1, -20, -23, -15,  24, 38, -22,
      0,   0,   0,   0,   0,   0,  0,   0,
];
#[rustfmt::skip]
const EG_PAWN: [i32; 64] = [
      0,   0,   0,   0,   0,   0,   0,   0,
    178, 173, 158, 134, 147, 132, 165, 187,
     94, 100,  85,  67,  56,  53,  82,  84,
     32,  24,  13,   5,  -2,   4,  17,  17,
     13,   9,  -3,  -7,  -7,  -8,   3,  -1,
      4,   7,  -6,   1,   0,  -5,  -1,  -8,
     13,   8,   8,  10,  13,   0,   2,  -7,
      0,   0,   0,   0,   0,   0,   0,   0,
];
#[rustfmt::skip]
const MG_KNIGHT: [i32; 64] = [
    -167, -89, -34, -49,  61, -97, -15, -107,
     -73, -41,  72,  36,  23,  62,   7,  -17,
     -47,  60,  37,  65,  84, 129,  73,   44,
      -9,  17,  19,  53,  37,  69,  18,   22,
     -13,   4,  16,  13,  28,  19,  21,   -8,
     -23,  -9,  12,  10,  19,  17,  25,  -16,
     -29, -53, -12,  -3,  -1,  18, -14,  -19,
    -105, -21, -58, -33, -17, -28, -19,  -23,
];
#[rustfmt::skip]
const EG_KNIGHT: [i32; 64] = [
    -58, -38, -13, -28, -31, -27, -63, -99,
    -25,  -8, -25,  -2,  -9, -25, -24, -52,
    -24, -20,  10,   9,  -1,  -9, -19, -41,
    -17,   3,  22,  22,  22,  11,   8, -18,
    -18,  -6,  16,  25,  16,  17,   4, -18,
    -23,  -3,  -1,  15,  10,  -3, -20, -22,
    -42, -20, -10,  -5,  -2, -20, -23, -44,
    -29, -51, -23, -15, -22, -18, -50, -64,
];
#[rustfmt::skip]
const MG_BISHOP: [i32; 64] = [
    -29,   4, -82, -37, -25, -42,   7,  -8,
    -26,  16, -18, -13,  30,  59,  18, -47,
    -16,  37,  43,  40,  35,  50,  37,  -2,
     -4,   5,  19,  50,  37,  37,   7,  -2,
     -6,  13,  13,  26,  34,  12,  10,   4,
      0,  15,  15,  15,  14,  27,  18,  10,
      4,  15,  16,   0,   7,  21,  33,   1,
    -33,  -3, -14, -21, -13, -12, -39, -21,
];
#[rustfmt::skip]
const EG_BISHOP: [i32; 64] = [
    -14, -21, -11,  -8, -7,  -9, -17, -24,
     -8,  -4,   7, -12, -3, -13,  -4, -14,
      2,  -8,   0,  -1, -2,   6,   0,   4,
     -3,   9,  12,   9, 14,  10,   3,   2,
     -6,   3,  13,  19,  7,  10,  -3,  -9,
    -12,  -3,   8,  10, 13,   3,  -7, -15,
    -14, -18,  -7,  -1,  4,  -9, -15, -27,
    -23,  -9, -23,  -5, -9, -16,  -5, -17,
];
#[rustfmt::skip]
const MG_ROOK: [i32; 64] = [
     32,  42,  32,  51, 63,  9,  31,  43,
     27,  32,  58,  62, 80, 67,  26,  44,
     -5,  19,  26,  36, 17, 45,  61,  16,
    -24, -11,   7,  26, 24, 35,  -8, -20,
    -36, -26, -12,  -1,  9, -7,   6, -23,
    -45, -25, -16, -17,  3,  0,  -5, -33,
    -44, -16, -20,  -9, -1, 11,  -6, -71,
    -19, -13,   1,  17, 16,  7, -37, -26,
];
#[rustfmt::skip]
const EG_ROOK: [i32; 64] = [
    13, 10, 18, 15, 12,  12,   8,   5,
    11, 13, 13, 11, -3,   3,   8,   3,
     7,  7,  7,  5,  4,  -3,  -5,  -3,
     4,  3, 13,  1,  2,   1,  -1,   2,
     3,  5,  8,  4, -5,  -6,  -8, -11,
    -4,  0, -5, -1, -7, -12,  -8, -16,
    -6, -6,  0,  2, -9,  -9, -11,  -3,
    -9,  2,  3, -1, -5, -13,   4, -20,
];
#[rustfmt::skip]
const MG_QUEEN: [i32; 64] = [
    -28,   0,  29,  12,  59,  44,  43,  45,
    -24, -39,  -5,   1, -16,  57,  28,  54,
    -13, -17,   7,   8,  29,  56,  47,  57,
    -27, -27, -16, -16,  -1,  17,  -2,   1,
     -9, -26,  -9, -10,  -2,  -4,   3,  -3,
    -14,   2, -11,  -2,  -5,   2,  14,   5,
    -35,  -8,  11,   2,   8,  15,  -3,   1,
     -1, -18,  -9,  10, -15, -25, -31, -50,
];
#[rustfmt::skip]
const EG_QUEEN: [i32; 64] = [
     -9,  22,  22,  27,  27,  19,  10,  20,
    -17,  20,  32,  41,  58,  25,  30,   0,
    -20,   6,   9,  49,  47,  35,  19,   9,
      3,  22,  24,  45,  57,  40,  57,  36,
    -18,  28,  19,  47,  31,  34,  39,  23,
    -16, -27,  15,   6,   9,  17,  10,   5,
    -22, -23, -30, -16, -16, -23, -36, -32,
    -33, -28, -22, -43,  -5, -32, -20, -41,
];
#[rustfmt::skip]
const MG_KING: [i32; 64] = [
    -65,  23,  16, -15, -56, -34,   2,  13,
     29,  -1, -20,  -7,  -8,  -4, -38, -29,
     -9,  24,   2, -16, -20,   6,  22, -22,
    -17, -20, -12, -27, -30, -25, -14, -36,
    -49,  -1, -27, -39, -46, -44, -33, -51,
    -14, -14, -22, -46, -44, -30, -15, -27,
      1,   7,  -8, -64, -43, -16,   9,   8,
    -15,  36,  12, -54,   8, -28,  24,  14,
];
#[rustfmt::skip]
const EG_KING: [i32; 64] = [
    -74, -35, -18, -18, -11,  15,   4, -17,
    -12,  17,  14,  17,  17,  38,  23,  11,
     10,  17,  23,  15,  20,  45,  44,  13,
     -8,  22,  24,  27,  26,  33,  26,   3,
    -18,  -4,  21,  24,  27,  23,   9, -11,
    -19,  -3,  11,  21,  23,  16,   7,  -9,
    -27, -11,   4,  13,  14,   4,  -5, -17,
    -53, -34, -21, -11, -28, -14, -24, -43,
];

const MG_TABLES: [&[i32; 64]; 6] = [
    &MG_PAWN, &MG_KNIGHT, &MG_BISHOP, &MG_ROOK, &MG_QUEEN, &MG_KING,
];
const EG_TABLES: [&[i32; 64]; 6] = [
    &EG_PAWN, &EG_KNIGHT, &EG_BISHOP, &EG_ROOK, &EG_QUEEN, &EG_KING,
];

fn piece_idx(p: Piece) -> usize {
    match p {
        Piece::Pawn => 0,
        Piece::Knight => 1,
        Piece::Bishop => 2,
        Piece::Rook => 3,
        Piece::Queen => 4,
        Piece::King => 5,
    }
}

/// Static evaluation from the perspective of `board.side_to_move()` (centipawns).
pub fn evaluate(board: &Board) -> i32 {
    let mut mg = [0_i32; 2];
    let mut eg = [0_i32; 2];
    let mut phase = 0_i32;

    for color in [Color::White, Color::Black] {
        let c_idx = usize::from(color == Color::Black);
        for piece in Piece::ALL {
            let p_idx = piece_idx(piece);
            let bb = board.colored_pieces(color, piece);
            for sq in bb {
                let rank_from_top = if color == Color::White {
                    7 - sq.rank() as usize
                } else {
                    sq.rank() as usize
                };
                let tbl_idx = rank_from_top * 8 + sq.file() as usize;
                mg[c_idx] += MG_VALUE[p_idx] + MG_TABLES[p_idx][tbl_idx];
                eg[c_idx] += EG_VALUE[p_idx] + EG_TABLES[p_idx][tbl_idx];
                phase += PHASE_WEIGHT[p_idx];
            }
        }
        // Bishop pair bonus
        if board.colored_pieces(color, Piece::Bishop).len() >= 2 {
            mg[c_idx] += 30;
            eg[c_idx] += 50;
        }
    }

    let stm = usize::from(board.side_to_move() == Color::Black);
    let opp = 1 - stm;
    let mg_score = mg[stm] - mg[opp];
    let eg_score = eg[stm] - eg[opp];
    let mg_phase = phase.min(24);
    let eg_phase = 24 - mg_phase;
    (mg_score * mg_phase + eg_score * eg_phase) / 24
}

// ============================================================================
// Transposition Table & Move Ordering
// ============================================================================

const TT_SIZE: usize = 65_536; // 1 << 16 (allocated only during search)
const INF: i32 = 30_000;
const MATE_SCORE: i32 = 29_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bound {
    Exact,
    Lower,
    Upper,
}

#[derive(Clone, Copy)]
struct TtEntry {
    key: u64,
    score: i32,
    depth: i8,
    bound: Bound,
    best: Option<Move>,
}

struct Searcher {
    tt: Vec<Option<TtEntry>>,
    nodes: u64,
    deadline: Instant,
    cancel: Arc<AtomicBool>,
    aborted: bool,
    use_quiescence: bool,
    rng_state: u64,
}

impl Searcher {
    fn new(deadline: Instant, cancel: Arc<AtomicBool>, use_quiescence: bool, seed: u64) -> Self {
        Self {
            tt: vec![None; TT_SIZE],
            nodes: 0,
            deadline,
            cancel,
            aborted: false,
            use_quiescence,
            rng_state: seed.wrapping_add(0x9E37_79B9_7F4A_7C15),
        }
    }

    fn next_u64(&mut self) -> u64 {
        let mut z = self.rng_state;
        z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
        self.rng_state = z;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn should_stop(&mut self) -> bool {
        if self.aborted {
            return true;
        }
        if (self.nodes & 1023) == 0
            && (self.cancel.load(Ordering::Relaxed) || Instant::now() >= self.deadline)
        {
            self.aborted = true;
            return true;
        }
        false
    }

    fn score_move(board: &Board, mv: Move, tt_move: Option<Move>) -> i32 {
        if tt_move == Some(mv) {
            return 1_000_000;
        }
        let mut s = 0;
        if let Some(promo) = mv.promotion {
            s += 900_000 + MG_VALUE[piece_idx(promo)];
        }
        if is_capture(board, mv) {
            let victim = board
                .piece_on(mv.to)
                .map(|p| MG_VALUE[piece_idx(p)])
                .unwrap_or(MG_VALUE[0]); // en passant pawn
            let attacker = board
                .piece_on(mv.from)
                .map(|p| MG_VALUE[piece_idx(p)])
                .unwrap_or(100);
            s += 100_000 + victim * 16 - attacker;
        } else if is_castling(board, mv) {
            s += 500;
        }
        s
    }

    fn quiescence(&mut self, board: &Board, mut alpha: i32, beta: i32) -> i32 {
        self.nodes += 1;
        if self.should_stop() {
            return 0;
        }

        let stand_pat = evaluate(board);
        if stand_pat >= beta {
            return beta;
        }
        if stand_pat > alpha {
            alpha = stand_pat;
        }

        let mut captures: Vec<Move> = Vec::with_capacity(16);
        board.generate_moves(|piece_moves| {
            for mv in piece_moves {
                if is_capture(board, mv) || mv.promotion.is_some() {
                    captures.push(mv);
                }
            }
            false
        });
        captures.sort_by_cached_key(|&mv| -Self::score_move(board, mv, None));

        for mv in captures {
            let mut next = board.clone();
            next.play_unchecked(mv);
            let score = -self.quiescence(&next, -beta, -alpha);
            if self.aborted {
                return 0;
            }
            if score >= beta {
                return beta;
            }
            if score > alpha {
                alpha = score;
            }
        }
        alpha
    }

    fn negamax(&mut self, board: &Board, depth: i8, ply: i32, mut alpha: i32, beta: i32) -> i32 {
        self.nodes += 1;
        if self.should_stop() {
            return 0;
        }

        let key = board.hash();
        let tt_slot = (key as usize) & (TT_SIZE - 1);
        let mut tt_move = None;
        if let Some(entry) = self.tt[tt_slot] {
            if entry.key == key {
                tt_move = entry.best;
                if entry.depth >= depth {
                    let s = entry.score;
                    match entry.bound {
                        Bound::Exact => return s,
                        Bound::Lower if s >= beta => return s,
                        Bound::Upper if s <= alpha => return s,
                        _ => {}
                    }
                }
            }
        }

        match board.status() {
            GameStatus::Won => return -MATE_SCORE + ply,
            GameStatus::Drawn => return 0,
            GameStatus::Ongoing => {}
        }

        if depth <= 0 {
            return if self.use_quiescence {
                self.quiescence(board, alpha, beta)
            } else {
                evaluate(board)
            };
        }

        let mut moves = legal_moves(board);
        if moves.is_empty() {
            return if board.checkers().is_empty() {
                0
            } else {
                -MATE_SCORE + ply
            };
        }
        moves.sort_by_cached_key(|&mv| -Self::score_move(board, mv, tt_move));

        let orig_alpha = alpha;
        let mut best_score = -INF;
        let mut best_move = None;

        for mv in moves {
            let mut next = board.clone();
            next.play_unchecked(mv);
            let score = -self.negamax(&next, depth - 1, ply + 1, -beta, -alpha);
            if self.aborted {
                return 0;
            }
            if score > best_score {
                best_score = score;
                best_move = Some(mv);
            }
            if score > alpha {
                alpha = score;
                if alpha >= beta {
                    break;
                }
            }
        }

        let bound = if best_score <= orig_alpha {
            Bound::Upper
        } else if best_score >= beta {
            Bound::Lower
        } else {
            Bound::Exact
        };
        self.tt[tt_slot] = Some(TtEntry {
            key,
            score: best_score,
            depth,
            bound,
            best: best_move,
        });

        best_score
    }
}

/// Compact classic opening book keyed by UCI move history prefix.
fn lookup_opening_book(uci_history: &[String], board: &Board, seed: u64) -> Option<Move> {
    if uci_history.is_empty() && *board != Board::default() {
        return None;
    }
    const BOOK: &[(&[&str], &[&str])] = &[
        (&[], &["e2e4", "d2d4", "c2c4", "g1f3"]),
        (&["e2e4"], &["e7e5", "c7c5", "e7e6", "c7c6"]),
        (&["e2e4", "e7e5"], &["g1f3", "f1c4"]),
        (&["e2e4", "e7e5", "g1f3"], &["b8c6", "g8f6"]),
        (&["e2e4", "e7e5", "g1f3", "b8c6"], &["f1b5", "f1c4", "d2d4"]),
        (&["e2e4", "c7c5"], &["g1f3", "b1c3"]),
        (&["e2e4", "c7c5", "g1f3"], &["d7d6", "b8c6", "e7e6"]),
        (&["e2e4", "e7e6"], &["d2d4"]),
        (&["e2e4", "e7e6", "d2d4"], &["d7d5"]),
        (&["e2e4", "c7c6"], &["d2d4"]),
        (&["e2e4", "c7c6", "d2d4"], &["d7d5"]),
        (&["d2d4"], &["d7d5", "g8f6"]),
        (&["d2d4", "d7d5"], &["c2c4", "c1f4", "g1f3"]),
        (&["d2d4", "d7d5", "c2c4"], &["e7e6", "c7c6", "d5c4"]),
        (&["d2d4", "g8f6"], &["c2c4", "g1f3", "c1f4"]),
        (&["d2d4", "g8f6", "c2c4"], &["g7g6", "e7e6"]),
        (&["c2c4"], &["e7e5", "g8f6", "c7c5"]),
        (&["g1f3"], &["d7d5", "g8f6", "c7c5"]),
    ];

    let mut candidates = Vec::new();
    for (prefix, replies) in BOOK {
        if prefix.len() == uci_history.len()
            && prefix.iter().zip(uci_history.iter()).all(|(a, b)| *a == b.as_str())
        {
            for r in *replies {
                if let Ok(mv) = cozy_chess::util::parse_uci_move(board, r) {
                    if board.is_legal(mv) {
                        candidates.push(mv);
                    }
                }
            }
        }
    }
    if candidates.is_empty() {
        None
    } else {
        let idx = (seed as usize) % candidates.len();
        Some(candidates[idx])
    }
}

/// Format a move as UCI string (`e2e4`, `e1g1`, `e7e8q`) for book & tests.
pub fn format_uci(board: &Board, mv: Move) -> String {
    format!("{}", cozy_chess::util::display_uci_move(board, mv))
}

/// Run the variable-difficulty chess engine synchronously (call on a background thread for UI).
pub fn search_best_move(
    board: &Board,
    uci_history: &[String],
    difficulty: Difficulty,
    cancel: Arc<AtomicBool>,
    seed: u64,
) -> SearchResult {
    let all_moves = legal_moves(board);
    if all_moves.is_empty() {
        return SearchResult {
            best_move: None,
            score_cp: 0,
            depth: 0,
            nodes: 0,
            from_book: false,
        };
    }
    if all_moves.len() == 1 {
        return SearchResult {
            best_move: Some(all_moves[0]),
            score_cp: evaluate(board),
            depth: 1,
            nodes: 1,
            from_book: false,
        };
    }

    if difficulty.use_book() && uci_history.len() <= 6 {
        if let Some(book_mv) = lookup_opening_book(uci_history, board, seed) {
            return SearchResult {
                best_move: Some(book_mv),
                score_cp: 0,
                depth: 0,
                nodes: 1,
                from_book: true,
            };
        }
    }

    let max_depth = difficulty.search_depth();
    let deadline = Instant::now() + difficulty.time_budget();
    let mut searcher = Searcher::new(deadline, cancel, difficulty.use_quiescence(), seed);

    // Beginner random blunder chance
    let blunder_pct = difficulty.blunder_chance_pct();
    if blunder_pct > 0 && (searcher.next_u64() % 100) < blunder_pct {
        let pick = all_moves[(searcher.next_u64() as usize) % all_moves.len()];
        return SearchResult {
            best_move: Some(pick),
            score_cp: evaluate(board),
            depth: 1,
            nodes: 1,
            from_book: false,
        };
    }

    let noise = difficulty.score_noise_cp();
    let mut best_move = all_moves[0];
    let mut best_score = 0_i32;
    let mut reached_depth = 0_u8;

    let mut ordered = all_moves;
    for depth in 1..=max_depth {
        let mut iter_best = ordered[0];
        let mut iter_score = -INF;
        let mut alpha = -INF;
        let beta = INF;
        let mut scored: Vec<(Move, i32)> = Vec::with_capacity(ordered.len());

        for &mv in &ordered {
            let mut next = board.clone();
            next.play_unchecked(mv);
            let mut s = -searcher.negamax(&next, (depth as i8) - 1, 1, -beta, -alpha);
            if searcher.aborted {
                break;
            }
            if noise > 0 && s.abs() < MATE_SCORE - 100 {
                let jitter = ((searcher.next_u64() as i64 % (noise as i64 * 2 + 1)) - noise as i64) as i32;
                s += jitter;
            }
            scored.push((mv, s));
            if s > iter_score {
                iter_score = s;
                iter_best = mv;
            }
            if noise == 0 && s > alpha {
                alpha = s;
            }
        }

        if searcher.aborted {
            break;
        }

        best_move = iter_best;
        best_score = iter_score;
        reached_depth = depth;

        scored.sort_by_key(|&(_, s)| -s);
        ordered = scored.into_iter().map(|(m, _)| m).collect();

        if best_score >= MATE_SCORE - 16 {
            break;
        }
    }

    SearchResult {
        best_move: Some(best_move),
        score_cp: best_score,
        depth: reached_depth,
        nodes: searcher.nodes,
        from_book: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn start_position_has_20_legal_moves() {
        let board = Board::default();
        assert_eq!(legal_moves(&board).len(), 20);
        assert_eq!(check_outcome(&board, &[board.hash()]), GameOutcome::Ongoing);
    }

    #[test]
    fn fools_mate_and_stalemate_detected() {
        let mate_fen = "rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3";
        let mate = Board::from_str(mate_fen).unwrap();
        assert_eq!(
            check_outcome(&mate, &[mate.hash()]),
            GameOutcome::Checkmate {
                winner: Color::Black
            }
        );

        let stale_fen = "7k/5Q2/6K1/8/8/8/8/8 b - - 0 1";
        let stale = Board::from_str(stale_fen).unwrap();
        assert_eq!(check_outcome(&stale, &[stale.hash()]), GameOutcome::Stalemate);
    }

    #[test]
    fn castling_and_en_passant_and_promotion_legality() {
        // White can castle both ways
        let castle_fen = "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1";
        let castle_board = Board::from_str(castle_fen).unwrap();
        let moves = legal_moves(&castle_board);
        let castles: Vec<String> = moves
            .iter()
            .filter(|&&m| is_castling(&castle_board, m))
            .map(|&m| format_san(&castle_board, m))
            .collect();
        assert!(castles.contains(&"O-O".to_string()));
        assert!(castles.contains(&"O-O-O".to_string()));
        let oo = moves
            .into_iter()
            .find(|&m| is_castling(&castle_board, m) && m.to.file() == File::H)
            .unwrap();
        assert_eq!(display_dest_square(&castle_board, oo), Square::G1);

        // En passant
        let ep_fen = "8/8/8/3pP3/8/8/8/4K2k w - d6 0 1";
        let ep_board = Board::from_str(ep_fen).unwrap();
        let ep_mv = legal_moves(&ep_board)
            .into_iter()
            .find(|&m| m.from == Square::E5 && m.to == Square::D6)
            .expect("en passant must be legal");
        assert!(is_capture(&ep_board, ep_mv));
        assert_eq!(format_san(&ep_board, ep_mv), "exd6");

        // Promotion
        let pr_fen = "8/4P3/8/8/8/8/8/4K2k w - - 0 1";
        let pr_board = Board::from_str(pr_fen).unwrap();
        let promos: Vec<Piece> = legal_moves(&pr_board)
            .into_iter()
            .filter_map(|m| m.promotion)
            .collect();
        assert_eq!(promos.len(), 4);
    }

    #[test]
    fn san_formatting_check_and_mate_symbols() {
        let board = Board::default();
        let e4 = cozy_chess::util::parse_uci_move(&board, "e2e4").unwrap();
        assert_eq!(format_san(&board, e4), "e4");
        let nf3 = cozy_chess::util::parse_uci_move(&board, "g1f3").unwrap();
        assert_eq!(format_san(&board, nf3), "Nf3");

        let mate_in_one =
            Board::from_str("r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 4 4")
                .unwrap();
        let qxf7 = cozy_chess::util::parse_uci_move(&mate_in_one, "h5f7").unwrap();
        assert_eq!(format_san(&mate_in_one, qxf7), "Qxf7#");
    }

    #[test]
    fn threefold_repetition_and_insufficient_material() {
        let board = Board::from_str("4k3/8/8/8/8/8/8/4K2N w - - 0 1").unwrap();
        assert!(is_insufficient_material(&board));
        assert_eq!(
            check_outcome(&board, &[board.hash()]),
            GameOutcome::DrawInsufficientMaterial
        );

        let b2 = Board::default();
        let h = b2.hash();
        assert_eq!(check_outcome(&b2, &[h, 1, h, 2, h]), GameOutcome::DrawRepetition);
    }

    #[test]
    fn ai_finds_mate_in_one_and_works_across_all_difficulties() {
        let mate_pos =
            Board::from_str("r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 4 4")
                .unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let res = search_best_move(&mate_pos, &[], Difficulty::CleverKraken, cancel.clone(), 42);
        let mv = res.best_move.expect("best move");
        assert_eq!(format_san(&mate_pos, mv), "Qxf7#");

        let start = Board::default();
        for diff in Difficulty::ALL {
            let r = search_best_move(&start, &[], diff, cancel.clone(), 99);
            let mv = r.best_move.expect("legal move for every difficulty");
            assert!(start.is_legal(mv));
        }
    }

    #[test]
    fn ai_respects_cancel_flag() {
        let start = Board::default();
        let cancel = Arc::new(AtomicBool::new(true));
        let r = search_best_move(&start, &[], Difficulty::DeepSeaMaster, cancel, 7);
        assert!(r.best_move.is_some());
    }
}
