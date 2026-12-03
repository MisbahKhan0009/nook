//! Connect Four bot: negamax with alpha-beta, centre-first move order, immediate win/block.

use super::rules::{Board, W};
use crate::game::Level;
use crate::rng::Rng;

const ORDER: [usize; W] = [3, 2, 4, 1, 5, 0, 6];
const WIN: i32 = 100_000;

pub fn depth_for(l: Level) -> u32 {
    match l {
        Level::Easy => 2,
        Level::Normal => 5,
        Level::Hard => 7,
    }
}

fn negamax(b: &mut Board, p: u8, depth: u32, mut alpha: i32, beta: i32, ply: i32) -> i32 {
    if b.full() {
        return 0;
    }
    if depth == 0 {
        return b.eval(p);
    }
    let mut best = -WIN - 1;
    for col in ORDER {
        let Some(r) = b.put(col, p) else { continue };
        let score = if b.wins_at(r, col) {
            WIN - ply
        } else {
            -negamax(b, 3 - p, depth - 1, -beta, -alpha, ply + 1)
        };
        b.c[super::rules::idx(r, col)] = 0;
        best = best.max(score);
        alpha = alpha.max(score);
        if alpha >= beta {
            break;
        }
    }
    best
}

/// Best column for `p` searching `depth` plies. Easy play also blunders at random sometimes.
pub fn best_move(b: &Board, p: u8, depth: u32, blunder: f64, rng: &mut Rng) -> Option<usize> {
    let legal: Vec<usize> = ORDER
        .iter()
        .copied()
        .filter(|&c| b.drop_row(c).is_some())
        .collect();
    if legal.is_empty() {
        return None;
    }
    let mut work = *b;
    let mut best = (None, i32::MIN);
    for &col in &legal {
        let r = work.put(col, p).unwrap_or(0);
        let score = if work.wins_at(r, col) {
            WIN
        } else {
            -negamax(
                &mut work,
                3 - p,
                depth.saturating_sub(1),
                -WIN - 1,
                WIN + 1,
                1,
            )
        };
        work.c[super::rules::idx(r, col)] = 0;
        if score > best.1 {
            best = (Some(col), score);
        }
    }
    if best.1 < WIN && rng.chance(blunder) {
        return Some(legal[rng.range(0, legal.len() as i64) as usize]);
    }
    best.0
}
