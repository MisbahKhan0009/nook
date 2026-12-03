//! Territory bots. They wander inside their land, step out and trace a short loop (a few legs
//! with turns), then head home so the loop closes and the flood fill captures it. Normal and
//! hard bots also run home early when your head comes close to their trail. They never steer
//! into a wall or their own trail while a safe move exists.

use super::Territory;
use crate::games::cycles::Dir;
use crate::game::Level;
use crate::rng::Rng;

/// Set the direction (and loop plan) of bot `i` for its next step.
pub(super) fn steer(g: &mut Territory, i: usize, rng: &mut Rng) {
    let p = g.pl[i].clone();
    let me = i as u8 + 1;
    let cands: Vec<Dir> = Dir::ALL
        .iter()
        .copied()
        .filter(|&d| {
            let (nx, ny) = (p.x + d.delta().0, p.y + d.delta().1);
            d != p.dir.opposite() && g.inside(nx, ny) && g.trail[g.idx(nx, ny)] != me
        })
        .collect();
    if cands.is_empty() {
        return;
    }
    let straight = cands.contains(&p.dir);
    let random = |rng: &mut Rng| cands[rng.range(0, cands.len() as i64) as usize];
    let (mut dir, mut leg, mut legs) = (p.dir, p.leg, p.legs);
    if !p.out {
        if !straight || rng.chance(0.2) {
            dir = random(rng);
        }
    } else {
        if legs == 0 {
            legs = 1;
            leg = rng.range(2, 6) as u32;
        }
        let done = legs >= p.max_legs && (leg == 0 || !straight);
        if done || threatened(g, i) {
            dir = home(g, i, &cands, p.dir);
        } else if leg == 0 || !straight {
            let turns: Vec<Dir> = cands.iter().copied().filter(|&d| d != p.dir).collect();
            if turns.is_empty() {
                dir = p.dir;
            } else {
                dir = turns[rng.range(0, turns.len() as i64) as usize];
                legs += 1;
                leg = rng.range(2, 6) as u32;
            }
        } else {
            leg -= 1;
        }
    }
    let q = &mut g.pl[i];
    q.dir = dir;
    q.leg = leg;
    q.legs = legs;
}

/// Is your head close to this bot's trail? (Easy bots never notice.)
fn threatened(g: &Territory, i: usize) -> bool {
    let radius = match g.level {
        Level::Easy => return false,
        Level::Normal => 2,
        Level::Hard => 4,
    };
    let you = &g.pl[0];
    if !you.alive || i == 0 {
        return false;
    }
    let me = i as u8 + 1;
    (0..g.h).any(|y| {
        (0..g.w).any(|x| {
            g.trail[g.idx(x, y)] == me && (x - you.x).abs() + (y - you.y).abs() <= radius
        })
    })
}

/// The candidate direction that gets closest to the bot's own territory.
fn home(g: &Territory, i: usize, cands: &[Dir], straight: Dir) -> Dir {
    let me = i as u8 + 1;
    let dist = |x: i32, y: i32| {
        let mut best = i32::MAX;
        for cy in 0..g.h {
            for cx in 0..g.w {
                if g.owner[g.idx(cx, cy)] == me {
                    best = best.min((cx - x).abs() + (cy - y).abs());
                }
            }
        }
        best
    };
    let p = &g.pl[i];
    let mut best: Option<(Dir, i32)> = None;
    for &d in cands {
        let score = dist(p.x + d.delta().0, p.y + d.delta().1);
        let better = match best {
            None => true,
            Some((_, b)) => score < b || (score == b && d == straight),
        };
        if better {
            best = Some((d, score));
        }
    }
    best.map(|b| b.0).unwrap_or(straight)
}
