//! Kalah bot: minimax with alpha-beta from the bot's (side 1) point of view. An extra turn
//! keeps the same side to move, so the search handles chains of extra turns.

use super::rules::{Board, PITS};
use crate::game::Level;
use crate::rng::Rng;

const WIN: i32 = 10_000;

pub fn depth_for(l: Level) -> u32 {
    match l {
        Level::Easy => 3,
        Level::Normal => 6,
        Level::Hard => 8,
    }
}

fn static_eval(b: &Board) -> i32 {
    b.lead() * 10 + b.seeds_on(1) as i32 - b.seeds_on(0) as i32
}

fn finished(b: &Board) -> i32 {
    (b.lead().signum()) * WIN + b.lead()
}

/// Value for the bot (side 1) with `turn` to move.
fn search(b: &Board, turn: usize, depth: u32, mut alpha: i32, mut beta: i32) -> i32 {
    if b.is_over() {
        return finished(b);
    }
    if depth == 0 {
        return static_eval(b);
    }
    let maximize = turn == 1;
    let mut best = if maximize { i32::MIN } else { i32::MAX };
    for i in (0..PITS).rev() {
        let mut next = *b;
        let Some(m) = next.play(turn, i) else {
            continue;
        };
        let nt = if m.extra { turn } else { 1 - turn };
        let v = if next.is_over() {
            finished(&next)
        } else {
            search(&next, nt, depth - 1, alpha, beta)
        };
        if maximize {
            best = best.max(v);
            alpha = alpha.max(v);
        } else {
            best = best.min(v);
            beta = beta.min(v);
        }
        if alpha >= beta {
            break;
        }
    }
    best
}

/// Best pit index (0..=5) for the bot, `None` if it has no seeds. Easy play sometimes picks a
/// random legal pit (`blunder` is the chance).
pub fn best_move(b: &Board, depth: u32, blunder: f64, rng: &mut Rng) -> Option<usize> {
    let legal: Vec<usize> = (0..PITS).rev().filter(|&i| b.can_play(1, i)).collect();
    if legal.is_empty() {
        return None;
    }
    if rng.chance(blunder) {
        return Some(legal[rng.range(0, legal.len() as i64) as usize]);
    }
    let mut best = (legal[0], i32::MIN);
    for &i in &legal {
        let mut next = *b;
        let Some(m) = next.play(1, i) else { continue };
        let nt = if m.extra { 1 } else { 0 };
        let v = if next.is_over() {
            finished(&next)
        } else {
            search(&next, nt, depth.saturating_sub(1), i32::MIN, i32::MAX)
        };
        if v > best.1 {
            best = (i, v);
        }
    }
    Some(best.0)
}
