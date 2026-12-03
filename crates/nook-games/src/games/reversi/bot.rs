//! Reversi bot: iterative-deepening negamax with alpha-beta. The evaluation combines corners,
//! X-squares, mobility and edge stability; near the end it counts discs and solves exactly.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::rules::{CORNERS, count, legal, play};
use crate::game::Level;
use crate::rng::Rng;

const WIN: i32 = 100_000;
const INF: i32 = 1_000_000;

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_depth: i32,
    pub ms: u64,
    pub noise: i32,
}

pub fn limits(level: Level) -> Limits {
    match level {
        Level::Easy => Limits { max_depth: 2, ms: 300, noise: 25 },
        Level::Normal => Limits { max_depth: 5, ms: 500, noise: 0 },
        Level::Hard => Limits { max_depth: 7, ms: 1500, noise: 0 },
    }
}

/// X-squares (diagonal to a corner) with their corner.
const X_SQUARES: [(u8, u8); 4] = [(9, 0), (14, 7), (49, 56), (54, 63)];

/// Discs of `b` anchored to a corner along the edges (they can never be flipped).
fn stable_edges(b: u64) -> u64 {
    let mut out = 0;
    for (corner, steps) in [(0u8, [1i32, 8]), (7, [-1, 8]), (56, [1, -8]), (63, [-1, -8])] {
        if b & (1 << corner) == 0 {
            continue;
        }
        out |= 1 << corner;
        for step in steps {
            let mut s = corner as i32 + step;
            while (0..64).contains(&s) && b & (1u64 << s) != 0 {
                // stay on the same edge line
                let same_row = s / 8 == corner as i32 / 8;
                let same_col = s % 8 == corner as i32 % 8;
                if !(same_row || same_col) {
                    break;
                }
                out |= 1u64 << s;
                s += step;
            }
        }
    }
    out
}

/// Heuristic score for `me` (positive is good).
pub fn eval(me: u64, opp: u64) -> i32 {
    let empties = 64 - count(me | opp);
    let mut s = 30 * (count(me & CORNERS) - count(opp & CORNERS));
    for (x, corner) in X_SQUARES {
        if (me | opp) & (1 << corner) == 0 {
            s -= 12 * ((me >> x) & 1) as i32;
            s += 12 * ((opp >> x) & 1) as i32;
        }
    }
    s += 5 * (count(legal(me, opp)) - count(legal(opp, me)));
    s += 8 * (count(stable_edges(me)) - count(stable_edges(opp)));
    if empties <= 14 {
        s += 3 * (count(me) - count(opp));
    }
    s
}

fn final_score(me: u64, opp: u64) -> i32 {
    let d = count(me) - count(opp);
    d * 100 + d.signum() * WIN
}

struct Search<'a> {
    cancel: &'a AtomicBool,
    deadline: Instant,
    nodes: u64,
    stop: bool,
}

/// Squares of a move mask, corners first, X-squares last.
fn ordered(mask: u64) -> Vec<u8> {
    let mut v: Vec<u8> = (0..64u8).filter(|s| mask & (1 << s) != 0).collect();
    let rank = |s: &u8| {
        if CORNERS & (1 << s) != 0 {
            0
        } else if X_SQUARES.iter().any(|(x, _)| x == s) {
            2
        } else {
            1
        }
    };
    v.sort_by_key(rank);
    v
}

impl Search<'_> {
    fn negamax(&mut self, me: u64, opp: u64, depth: i32, mut alpha: i32, beta: i32, passed: bool) -> i32 {
        self.nodes += 1;
        if self.nodes & 255 == 0
            && (self.cancel.load(Ordering::Relaxed) || Instant::now() >= self.deadline)
        {
            self.stop = true;
        }
        if self.stop {
            return 0;
        }
        let moves = legal(me, opp);
        if moves == 0 {
            if passed || legal(opp, me) == 0 {
                return final_score(me, opp);
            }
            return -self.negamax(opp, me, depth, -beta, -alpha, true);
        }
        let empties = 64 - count(me | opp);
        if depth <= 0 && empties > 10 {
            return eval(me, opp);
        }
        let mut best = -INF;
        for sq in ordered(moves) {
            let (m2, o2) = play(me, opp, sq);
            let s = -self.negamax(o2, m2, depth - 1, -beta, -alpha, false);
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

/// Choose a square for `me`. Always a legal square if one exists; stops early on `cancel`.
pub fn best_move(me: u64, opp: u64, lim: Limits, seed: u64, cancel: &AtomicBool) -> Option<u8> {
    let mask = legal(me, opp);
    if mask == 0 {
        return None;
    }
    let mut moves = ordered(mask);
    let mut best = moves[0];
    if moves.len() == 1 {
        return Some(best);
    }
    let mut rng = Rng::new(seed);
    let start = Instant::now();
    let mut s = Search { cancel, deadline: start + Duration::from_millis(lim.ms), nodes: 0, stop: false };
    'deepen: for depth in 1..=lim.max_depth {
        let mut alpha = -INF;
        let mut round: Option<(u8, i32)> = None;
        for &sq in &moves {
            let (m2, o2) = play(me, opp, sq);
            let lo = if lim.noise > 0 { -INF } else { alpha };
            let mut sc = -s.negamax(o2, m2, depth - 1, -INF, -lo, false);
            if s.stop {
                break 'deepen;
            }
            if lim.noise > 0 {
                sc += rng.range(-(lim.noise as i64), lim.noise as i64 + 1) as i32;
            }
            if round.is_none_or(|(_, b)| sc > b) {
                round = Some((sq, sc));
            }
            alpha = alpha.max(sc);
        }
        let Some((sq, score)) = round else { break };
        best = sq;
        if let Some(i) = moves.iter().position(|x| *x == sq) {
            moves.swap(0, i);
        }
        if score.abs() >= WIN / 2 || start.elapsed() * 2 > Duration::from_millis(lim.ms) {
            break;
        }
    }
    Some(best)
}
