//! The chess bot: iterative-deepening alpha-beta over `shakmaty` move generation, with
//! piece-square tables, MVV-LVA ordering and a capture-only quiescence search.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use shakmaty::zobrist::Zobrist64;
use shakmaty::{Chess, Color, EnPassantMode, Move, MoveList, Position, Role};

use crate::game::Level;
use crate::rng::Rng;

const MATE: i32 = 30_000;
const INF: i32 = 32_000;

/// How hard the bot thinks.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_depth: i32,
    pub ms: u64,
    /// Random centipawn noise added to each root move (easy level).
    pub noise: i32,
}

pub fn limits(level: Level) -> Limits {
    match level {
        Level::Easy => Limits { max_depth: 2, ms: 300, noise: 90 },
        Level::Normal => Limits { max_depth: 12, ms: 500, noise: 0 },
        Level::Hard => Limits { max_depth: 20, ms: 1500, noise: 0 },
    }
}

pub fn value(r: Role) -> i32 {
    match r {
        Role::Pawn => 100,
        Role::Knight => 320,
        Role::Bishop => 330,
        Role::Rook => 500,
        Role::Queen => 900,
        Role::King => 0,
    }
}

#[rustfmt::skip]
const PAWN: [i32; 64] = [
     0,  0,  0,  0,  0,  0,  0,  0,
    50, 50, 50, 50, 50, 50, 50, 50,
    10, 10, 20, 30, 30, 20, 10, 10,
     5,  5, 10, 25, 25, 10,  5,  5,
     0,  0,  0, 20, 20,  0,  0,  0,
     5, -5,-10,  0,  0,-10, -5,  5,
     5, 10, 10,-20,-20, 10, 10,  5,
     0,  0,  0,  0,  0,  0,  0,  0,
];
#[rustfmt::skip]
const KNIGHT: [i32; 64] = [
    -50,-40,-30,-30,-30,-30,-40,-50,
    -40,-20,  0,  0,  0,  0,-20,-40,
    -30,  0, 10, 15, 15, 10,  0,-30,
    -30,  5, 15, 20, 20, 15,  5,-30,
    -30,  0, 15, 20, 20, 15,  0,-30,
    -30,  5, 10, 15, 15, 10,  5,-30,
    -40,-20,  0,  5,  5,  0,-20,-40,
    -50,-40,-30,-30,-30,-30,-40,-50,
];
#[rustfmt::skip]
const BISHOP: [i32; 64] = [
    -20,-10,-10,-10,-10,-10,-10,-20,
    -10,  0,  0,  0,  0,  0,  0,-10,
    -10,  0,  5, 10, 10,  5,  0,-10,
    -10,  5,  5, 10, 10,  5,  5,-10,
    -10,  0, 10, 10, 10, 10,  0,-10,
    -10, 10, 10, 10, 10, 10, 10,-10,
    -10,  5,  0,  0,  0,  0,  5,-10,
    -20,-10,-10,-10,-10,-10,-10,-20,
];
#[rustfmt::skip]
const ROOK: [i32; 64] = [
      0,  0,  0,  0,  0,  0,  0,  0,
      5, 10, 10, 10, 10, 10, 10,  5,
     -5,  0,  0,  0,  0,  0,  0, -5,
     -5,  0,  0,  0,  0,  0,  0, -5,
     -5,  0,  0,  0,  0,  0,  0, -5,
     -5,  0,  0,  0,  0,  0,  0, -5,
     -5,  0,  0,  0,  0,  0,  0, -5,
      0,  0,  0,  5,  5,  0,  0,  0,
];
#[rustfmt::skip]
const QUEEN: [i32; 64] = [
    -20,-10,-10, -5, -5,-10,-10,-20,
    -10,  0,  0,  0,  0,  0,  0,-10,
    -10,  0,  5,  5,  5,  5,  0,-10,
     -5,  0,  5,  5,  5,  5,  0, -5,
      0,  0,  5,  5,  5,  5,  0, -5,
    -10,  5,  5,  5,  5,  5,  0,-10,
    -10,  0,  5,  0,  0,  0,  0,-10,
    -20,-10,-10, -5, -5,-10,-10,-20,
];
#[rustfmt::skip]
const KING_MID: [i32; 64] = [
    -30,-40,-40,-50,-50,-40,-40,-30,
    -30,-40,-40,-50,-50,-40,-40,-30,
    -30,-40,-40,-50,-50,-40,-40,-30,
    -30,-40,-40,-50,-50,-40,-40,-30,
    -20,-30,-30,-40,-40,-30,-30,-20,
    -10,-20,-20,-20,-20,-20,-20,-10,
     20, 20,  0,  0,  0,  0, 20, 20,
     20, 30, 10,  0,  0, 10, 30, 20,
];
#[rustfmt::skip]
const KING_END: [i32; 64] = [
    -50,-40,-30,-20,-20,-30,-40,-50,
    -30,-20,-10,  0,  0,-10,-20,-30,
    -30,-10, 20, 30, 30, 20,-10,-30,
    -30,-10, 30, 40, 40, 30,-10,-30,
    -30,-10, 30, 40, 40, 30,-10,-30,
    -30,-10, 20, 30, 30, 20,-10,-30,
    -30,-30,  0,  0,  0,  0,-30,-30,
    -50,-30,-30,-30,-30,-30,-30,-50,
];

fn table(r: Role, endgame: bool) -> &'static [i32; 64] {
    match r {
        Role::Pawn => &PAWN,
        Role::Knight => &KNIGHT,
        Role::Bishop => &BISHOP,
        Role::Rook => &ROOK,
        Role::Queen => &QUEEN,
        Role::King if endgame => &KING_END,
        Role::King => &KING_MID,
    }
}

/// Static score in centipawns from the side to move's point of view.
pub fn evaluate(pos: &Chess) -> i32 {
    let board = pos.board();
    let endgame = board.queens().is_empty() || board.rooks().count() + board.queens().count() <= 2;
    let mut score = 0;
    for sq in board.occupied() {
        let Some(p) = board.piece_at(sq) else { continue };
        let (f, r) = (sq.file().to_usize(), sq.rank().to_usize());
        let idx = if p.color == Color::White { (7 - r) * 8 + f } else { r * 8 + f };
        let v = value(p.role) + table(p.role, endgame)[idx];
        score += if p.color == Color::White { v } else { -v };
    }
    if pos.turn() == Color::White { score } else { -score }
}

fn order_score(m: &Move) -> i32 {
    let mut s = 0;
    if let Some(v) = m.capture() {
        s += 10_000 + value(v) * 10 - value(m.role());
    }
    if let Some(p) = m.promotion() {
        s += 9_000 + value(p);
    }
    s
}

fn sorted(moves: MoveList, first: Option<Move>) -> Vec<Move> {
    let mut v: Vec<Move> = moves.into_iter().collect();
    v.sort_by_key(|m| if Some(*m) == first { i32::MIN } else { -order_score(m) });
    v
}

/// Zobrist hash of a position, used for repetition detection.
pub fn hash(pos: &Chess) -> u64 {
    pos.zobrist_hash::<Zobrist64>(EnPassantMode::Legal).0
}

struct Search<'a> {
    cancel: &'a AtomicBool,
    deadline: Instant,
    nodes: u64,
    stop: bool,
    /// Hashes of the game so far plus the current search path.
    path: Vec<u64>,
}

impl Search<'_> {
    fn check_stop(&mut self) {
        self.nodes += 1;
        if self.nodes & 255 == 0
            && (self.cancel.load(Ordering::Relaxed) || Instant::now() >= self.deadline)
        {
            self.stop = true;
        }
    }

    fn quiesce(&mut self, pos: &Chess, mut alpha: i32, beta: i32, ply: i32) -> i32 {
        self.check_stop();
        if self.stop {
            return 0;
        }
        let stand = evaluate(pos);
        if stand >= beta || ply > 40 {
            return stand;
        }
        alpha = alpha.max(stand);
        for m in sorted(pos.capture_moves(), None) {
            let mut child = pos.clone();
            child.play_unchecked(m);
            let s = -self.quiesce(&child, -beta, -alpha, ply + 1);
            if self.stop {
                return 0;
            }
            if s >= beta {
                return s;
            }
            alpha = alpha.max(s);
        }
        alpha
    }

    fn negamax(&mut self, pos: &Chess, depth: i32, ply: i32, mut alpha: i32, beta: i32) -> i32 {
        self.check_stop();
        if self.stop {
            return 0;
        }
        let moves = pos.legal_moves();
        if moves.is_empty() {
            return if pos.is_check() { -MATE + ply } else { 0 };
        }
        if pos.is_insufficient_material() || pos.halfmoves() >= 100 {
            return 0;
        }
        let h = hash(pos);
        if self.path.contains(&h) {
            return 0; // repetition: treat as a draw
        }
        if depth <= 0 {
            return self.quiesce(pos, alpha, beta, ply);
        }
        self.path.push(h);
        let mut best = -INF;
        for m in sorted(moves, None) {
            let mut child = pos.clone();
            child.play_unchecked(m);
            let s = -self.negamax(&child, depth - 1, ply + 1, -beta, -alpha);
            if self.stop {
                self.path.pop();
                return 0;
            }
            best = best.max(s);
            alpha = alpha.max(s);
            if alpha >= beta {
                break;
            }
        }
        self.path.pop();
        best
    }

    /// Score every root move; with `noise` the scores use a full window so the noise is fair.
    fn root(
        &mut self,
        pos: &Chess,
        moves: &[Move],
        depth: i32,
        noise: i32,
        rng: &mut Rng,
    ) -> Option<(Move, i32)> {
        let mut alpha = -INF;
        let mut best: Option<(Move, i32)> = None;
        for &m in moves {
            let mut child = pos.clone();
            child.play_unchecked(m);
            let lo = if noise > 0 { -INF } else { alpha };
            let mut s = -self.negamax(&child, depth - 1, 1, -INF, -lo);
            if self.stop {
                return None;
            }
            if noise > 0 {
                s += rng.range(-(noise as i64), noise as i64 + 1) as i32;
            }
            if best.is_none_or(|(_, b)| s > b) {
                best = Some((m, s));
            }
            alpha = alpha.max(s);
        }
        best
    }
}

/// Pick a move for the side to move. `history` holds the position hashes of the game so far,
/// the current position being the last entry. Always returns a legal move if there is one;
/// `None` only when the game is over. Stops early (with its best so far) on `cancel`.
pub fn best_move(
    pos: &Chess,
    history: &[u64],
    lim: Limits,
    seed: u64,
    cancel: &AtomicBool,
) -> Option<Move> {
    let legal = pos.legal_moves();
    if legal.is_empty() {
        return None;
    }
    let mut best = sorted(legal.clone(), None)[0];
    if legal.len() == 1 {
        return Some(best);
    }
    let mut rng = Rng::new(seed);
    let mut path: Vec<u64> = history.to_vec();
    path.pop();
    let start = Instant::now();
    let mut s = Search {
        cancel,
        deadline: start + Duration::from_millis(lim.ms),
        nodes: 0,
        stop: false,
        path,
    };
    s.path.push(hash(pos));
    let mut first = None;
    for depth in 1..=lim.max_depth {
        let moves = sorted(legal.clone(), first);
        let Some((m, score)) = s.root(pos, &moves, depth, lim.noise, &mut rng) else { break };
        best = m;
        first = Some(m);
        if score.abs() >= MATE - 100 || start.elapsed() * 2 > Duration::from_millis(lim.ms) {
            break;
        }
    }
    Some(best)
}
