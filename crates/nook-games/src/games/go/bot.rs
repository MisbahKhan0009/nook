//! Go bot: light Monte Carlo tree search (UCT) with random playouts that never fill their own
//! eyes. Runs on a background `Thinker`; the time cap and an iteration cap both stop it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::rules::{CELLS, Position};
use crate::game::Level;
use crate::rng::Rng;

/// Wall-clock cap per move.
pub fn cap_ms(l: Level) -> u64 {
    match l {
        Level::Easy => 300,
        Level::Normal => 1000,
        Level::Hard => 2000,
    }
}

const UCT_C: f64 = 0.8;
const PLAYOUT_MOVES: usize = 170;

struct Node {
    mv: usize,
    parent: usize,
    children: Vec<usize>,
    untried: Vec<usize>,
    wins: f64,
    visits: f64,
    /// Colour that played `mv` (the root has the opponent's colour).
    mover: u8,
}

/// Candidate points for `col`: empty and not its own eye, shuffled.
fn candidates(pos: &Position, col: u8, rng: &mut Rng) -> Vec<usize> {
    let mut v: Vec<usize> = (0..CELLS)
        .filter(|&i| pos.c[i] == 0 && !pos.is_eye(i, col))
        .collect();
    rng.shuffle(&mut v);
    v
}

/// Random playout to the end; returns the winner (1 black, 2 white).
fn playout(mut pos: Position, mut col: u8, rng: &mut Rng) -> u8 {
    let mut passes = 0;
    for _ in 0..PLAYOUT_MOVES {
        let mut cand = candidates(&pos, col, rng);
        let mut played = false;
        while let Some(p) = cand.pop() {
            if pos.play(p, col).is_ok() {
                played = true;
                break;
            }
        }
        if played {
            passes = 0;
        } else {
            pos.pass();
            passes += 1;
            if passes == 2 {
                break;
            }
        }
        col = 3 - col;
    }
    if pos.margin2() > 0 { 1 } else { 2 }
}

/// Choose a point for `col` (None = pass). `opp_passed` lets the bot end the game when ahead.
pub fn think(
    root: &Position,
    col: u8,
    opp_passed: bool,
    ms: u64,
    max_iters: u32,
    cancel: &AtomicBool,
    seed: u64,
) -> Option<usize> {
    let mut rng = Rng::new(seed);
    let ahead = |m2: i32| if col == 1 { m2 > 0 } else { m2 < 0 };
    if opp_passed && ahead(root.margin2()) {
        return None;
    }
    let untried = candidates(root, col, &mut rng);
    if untried.is_empty() {
        return None;
    }
    let mut nodes = vec![Node {
        mv: CELLS,
        parent: usize::MAX,
        children: Vec::new(),
        untried,
        wins: 0.0,
        visits: 0.0,
        mover: 3 - col,
    }];
    let start = Instant::now();
    let limit = Duration::from_millis(ms);
    let mut iters = 0;
    while iters < max_iters && start.elapsed() < limit && !cancel.load(Ordering::Relaxed) {
        iters += 1;
        let (mut pos, mut to_move, mut cur) = (root.clone(), col, 0usize);
        // Selection.
        while nodes[cur].untried.is_empty() && !nodes[cur].children.is_empty() {
            let ln = nodes[cur].visits.max(1.0).ln();
            let best = nodes[cur]
                .children
                .iter()
                .copied()
                .max_by(|&a, &b| {
                    let uct = |k: usize| {
                        let n = &nodes[k];
                        n.wins / n.visits + UCT_C * (ln / n.visits).sqrt()
                    };
                    uct(a).total_cmp(&uct(b))
                })
                .unwrap_or(0);
            let _ = pos.play(nodes[best].mv, to_move);
            to_move = 3 - to_move;
            cur = best;
        }
        // Expansion: take an untried point that is actually legal.
        while let Some(p) = nodes[cur].untried.pop() {
            if pos.play(p, to_move).is_err() {
                continue;
            }
            let untried = candidates(&pos, 3 - to_move, &mut rng);
            nodes.push(Node {
                mv: p,
                parent: cur,
                children: Vec::new(),
                untried,
                wins: 0.0,
                visits: 0.0,
                mover: to_move,
            });
            let id = nodes.len() - 1;
            nodes[cur].children.push(id);
            cur = id;
            to_move = 3 - to_move;
            break;
        }
        let winner = playout(pos, to_move, &mut rng);
        // Backpropagation.
        let mut k = cur;
        loop {
            nodes[k].visits += 1.0;
            nodes[k].wins += (nodes[k].mover == winner) as u8 as f64;
            if nodes[k].parent == usize::MAX {
                break;
            }
            k = nodes[k].parent;
        }
    }
    nodes[0]
        .children
        .iter()
        .copied()
        .max_by(|&a, &b| nodes[a].visits.total_cmp(&nodes[b].visits))
        .map(|k| nodes[k].mv)
        .or_else(|| (0..CELLS).find(|&i| root.is_legal(i, col) && !root.is_eye(i, col)))
}
