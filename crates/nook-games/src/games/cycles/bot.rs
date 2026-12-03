//! Cycle bots. Easy keeps going and turns by chance, normal picks the move that keeps the most
//! room (flood fill), hard picks the move that claims the most cells before anyone else
//! (Voronoi), which also cuts the player off. All levels avoid an immediate crash when they can.

use std::collections::VecDeque;

use super::{Cycles, Dir};
use crate::game::Level;
use crate::rng::Rng;

/// Choose the direction for cycle `i` (never a reversal, never into a wall or trail if a free
/// move exists).
pub(super) fn choose(g: &Cycles, i: usize, rng: &mut Rng) -> Dir {
    let c = &g.cyc[i];
    let cands: Vec<(Dir, (i32, i32))> = Dir::ALL
        .iter()
        .filter(|&&d| d != c.dir.opposite())
        .map(|&d| (d, (c.x + d.delta().0, c.y + d.delta().1)))
        .filter(|&(_, p)| g.free(p.0, p.1))
        .collect();
    if cands.is_empty() {
        return c.dir;
    }
    let forward = cands.iter().find(|(d, _)| *d == c.dir).map(|&(d, _)| d);
    let random = |rng: &mut Rng| cands[rng.range(0, cands.len() as i64) as usize].0;
    match g.level {
        Level::Easy => match forward {
            Some(f) if !rng.chance(0.12) => f,
            _ => random(rng),
        },
        Level::Normal | Level::Hard => {
            if g.level == Level::Normal && rng.chance(0.04) {
                return random(rng);
            }
            let mut best: Option<(Dir, (usize, usize))> = None;
            for &(d, p) in &cands {
                let room = flood(g, p);
                let claim = if g.level == Level::Hard { voronoi(g, i, p) } else { 0 };
                let score = (claim, room);
                let better = match best {
                    None => true,
                    Some((_, bs)) => score > bs || (score == bs && Some(d) == forward),
                };
                if better {
                    best = Some((d, score));
                }
            }
            best.map(|b| b.0).unwrap_or(c.dir)
        }
    }
}

/// Number of empty cells reachable from `start` (counting it).
pub(super) fn flood(g: &Cycles, start: (i32, i32)) -> usize {
    let mut seen = vec![false; g.grid.len()];
    let mut q = VecDeque::new();
    seen[g.idx(start.0, start.1)] = true;
    q.push_back(start);
    let mut n = 0;
    while let Some((x, y)) = q.pop_front() {
        n += 1;
        for d in Dir::ALL {
            let (nx, ny) = (x + d.delta().0, y + d.delta().1);
            if g.free(nx, ny) && !seen[g.idx(nx, ny)] {
                seen[g.idx(nx, ny)] = true;
                q.push_back((nx, ny));
            }
        }
    }
    n
}

/// Cells cycle `i` would reach first if it moved to `to` while the others stay at their heads.
pub(super) fn voronoi(g: &Cycles, i: usize, to: (i32, i32)) -> usize {
    let mut owner = vec![u8::MAX; g.grid.len()];
    let mut q = VecDeque::new();
    for (j, c) in g.cyc.iter().enumerate() {
        if j != i && c.alive {
            owner[g.idx(c.x, c.y)] = j as u8;
            q.push_back((c.x, c.y, j as u8));
        }
    }
    owner[g.idx(to.0, to.1)] = i as u8;
    q.push_back((to.0, to.1, i as u8));
    let mut mine = 0;
    while let Some((x, y, o)) = q.pop_front() {
        if o as usize == i {
            mine += 1;
        }
        for d in Dir::ALL {
            let (nx, ny) = (x + d.delta().0, y + d.delta().1);
            if g.free(nx, ny) && owner[g.idx(nx, ny)] == u8::MAX {
                owner[g.idx(nx, ny)] = o;
                q.push_back((nx, ny, o));
            }
        }
    }
    mine
}
