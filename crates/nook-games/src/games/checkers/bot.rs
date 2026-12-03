//! Checkers bot: iterative-deepening negamax with alpha-beta. Captures are forced, so the tree
//! is narrow; leaves with a pending capture are extended so the score is never mid-exchange.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::rules::{Mv, Pos, xy};
use crate::game::Level;
use crate::rng::Rng;

const MATE: i32 = 30_000;
const INF: i32 = 32_000;
/// Plies without a capture or man move after which the game is drawn.
pub const DRAW_PLIES: u32 = 80;

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_depth: i32,
    pub ms: u64,
    pub noise: i32,
}

pub fn limits(level: Level) -> Limits {
    match level {
        Level::Easy => Limits { max_depth: 2, ms: 300, noise: 60 },
        Level::Normal => Limits { max_depth: 6, ms: 700, noise: 0 },
        Level::Hard => Limits { max_depth: 8, ms: 1500, noise: 0 },
    }
}

/// Score for `side` to move, in centipawns.
pub fn eval(p: &Pos, side: i8) -> i32 {
    let mut score = 0;
    for (i, &piece) in p.b.iter().enumerate() {
        if piece == 0 {
            continue;
        }
        let owner = piece.signum();
        let (x, y) = xy(i as u8);
        let mut v = if piece.abs() == 2 { 170 } else { 100 };
        if piece.abs() == 1 {
            let advance = if owner == 1 { 7 - y } else { y };
            v += advance * 4;
            if advance == 0 {
                v += 6; // back row guard
            }
        }
        if (2..6).contains(&x) && (2..6).contains(&y) {
            v += 3;
        }
        score += v * owner as i32;
    }
    score * side as i32
}

struct Search<'a> {
    cancel: &'a AtomicBool,
    deadline: Instant,
    nodes: u64,
    stop: bool,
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

    #[allow(clippy::too_many_arguments)]
    fn negamax(
        &mut self,
        p: &Pos,
        side: i8,
        depth: i32,
        ply: i32,
        mut alpha: i32,
        beta: i32,
        since: u32,
    ) -> i32 {
        self.check_stop();
        if self.stop {
            return 0;
        }
        let moves = p.moves(side);
        if moves.is_empty() {
            return -MATE + ply;
        }
        if since >= DRAW_PLIES {
            return 0;
        }
        if depth <= 0 && (!moves[0].is_capture() || ply > 40) {
            return eval(p, side);
        }
        let mut best = -INF;
        for m in &moves {
            let next = p.apply(m, side);
            let reset = m.is_capture() || p.is_man_move(m);
            let s = -self.negamax(&next, -side, depth - 1, ply + 1, -beta, -alpha, if reset { 0 } else { since + 1 });
            if self.stop {
                return 0;
            }
            best = best.max(s);
            alpha = alpha.max(s);
            if alpha >= beta {
                break;
            }
        }
        best
    }
}

/// Choose a move for `side`. Always legal if any move exists; stops early on `cancel`.
pub fn best_move(
    p: &Pos,
    side: i8,
    since: u32,
    lim: Limits,
    seed: u64,
    cancel: &AtomicBool,
) -> Option<Mv> {
    let mut moves = p.moves(side);
    if moves.is_empty() {
        return None;
    }
    let mut best = moves[0];
    if moves.len() == 1 {
        return Some(best);
    }
    let mut rng = Rng::new(seed);
    let start = Instant::now();
    let mut s = Search { cancel, deadline: start + Duration::from_millis(lim.ms), nodes: 0, stop: false };
    'deepen: for depth in 1..=lim.max_depth {
        let mut alpha = -INF;
        let mut round: Option<(Mv, i32)> = None;
        for m in &moves {
            let next = p.apply(m, side);
            let reset = m.is_capture() || p.is_man_move(m);
            let lo = if lim.noise > 0 { -INF } else { alpha };
            let mut sc = -s.negamax(&next, -side, depth - 1, 1, -INF, -lo, if reset { 0 } else { since + 1 });
            if s.stop {
                break 'deepen;
            }
            if lim.noise > 0 {
                sc += rng.range(-(lim.noise as i64), lim.noise as i64 + 1) as i32;
            }
            if round.is_none_or(|(_, b)| sc > b) {
                round = Some((*m, sc));
            }
            alpha = alpha.max(sc);
        }
        let Some((m, score)) = round else { break };
        best = m;
        // Search the previous best first next time.
        if let Some(i) = moves.iter().position(|x| *x == m) {
            moves.swap(0, i);
        }
        if score.abs() >= MATE - 100 || start.elapsed() * 2 > Duration::from_millis(lim.ms) {
            break;
        }
    }
    Some(best)
}
