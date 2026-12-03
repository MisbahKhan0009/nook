//! Gomoku bot: threat scoring over candidate cells near stones (fours, open threes, blocks),
//! then a shallow look-ahead (our move, their best reply) over the best few candidates.

use super::rules::{Board, DIRS, N, idx};
use crate::game::Level;
use crate::rng::Rng;

const FIVE: i32 = 1_000_000;

/// Score for a window of five holding `n` of the player's stones and no enemy stone.
const WINDOW: [i32; 6] = [0, 1, 10, 150, 5_000, FIVE];

/// Value of putting a stone for `p` on the empty cell (x, y), from line patterns only.
pub fn gain(b: &Board, x: i32, y: i32, p: u8) -> i32 {
    let q = 3 - p;
    let mut total = 0;
    for (dx, dy) in DIRS {
        let mut line = [0u8; 9];
        for (k, cell) in line.iter_mut().enumerate() {
            let o = k as i32 - 4;
            *cell = if o == 0 {
                p
            } else {
                b.get(x + dx * o, y + dy * o)
            };
        }
        for start in 0..=4 {
            let w = &line[start..start + 5];
            if w.contains(&q) || w.contains(&3) {
                continue;
            }
            let n = w.iter().filter(|&&v| v == p).count();
            total += WINDOW[n];
        }
        // An open three (both ends free) is worth more than a blocked one.
        let run = |sign: i32| {
            let mut n = 0;
            while b.get(x + dx * sign * (n + 1), y + dy * sign * (n + 1)) == p {
                n += 1;
            }
            (
                n,
                b.get(x + dx * sign * (n + 1), y + dy * sign * (n + 1)) == 0,
            )
        };
        let ((a, ao), (c, co)) = (run(1), run(-1));
        if a + c + 1 == 3 && ao && co {
            total += 600;
        }
    }
    total
}

/// Empty cells within two steps of any stone (the centre on an empty board).
pub fn candidates(b: &Board) -> Vec<(i32, i32)> {
    if b.is_empty() {
        return vec![(N as i32 / 2, N as i32 / 2)];
    }
    let mut out = Vec::new();
    for y in 0..N as i32 {
        for x in 0..N as i32 {
            if b.get(x, y) != 0 {
                continue;
            }
            let near = (-2..=2).any(|dy| (-2..=2).any(|dx| matches!(b.get(x + dx, y + dy), 1 | 2)));
            if near {
                out.push((x, y));
            }
        }
    }
    out
}

fn ranked(b: &Board, bot: u8) -> Vec<(i32, i32, i32)> {
    let human = 3 - bot;
    let mut v: Vec<(i32, i32, i32)> = candidates(b)
        .into_iter()
        .map(|(x, y)| (gain(b, x, y, bot) + gain(b, x, y, human), x, y))
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0).then(a.2.cmp(&b.2)).then(a.1.cmp(&b.1)));
    v
}

fn breadth(l: Level) -> usize {
    match l {
        Level::Easy => 1,
        Level::Normal => 6,
        Level::Hard => 10,
    }
}

/// Best cell for `bot` (1 or 2). None if the board is full.
pub fn best_move(b: &Board, bot: u8, level: Level, rng: &mut Rng) -> Option<(usize, usize)> {
    let human = 3 - bot;
    let list = ranked(b, bot);
    let top = *list.first()?;
    let cell = |x: i32, y: i32| Some((x as usize, y as usize));
    // Win now, else stop their five, else look ahead.
    if let Some(&(_, x, y)) = list.iter().find(|&&(_, x, y)| gain(b, x, y, bot) >= FIVE) {
        return cell(x, y);
    }
    if let Some(&(_, x, y)) = list.iter().find(|&&(_, x, y)| gain(b, x, y, human) >= FIVE) {
        return cell(x, y);
    }
    if level == Level::Easy {
        let pick = list[rng.range(0, list.len().min(4) as i64) as usize];
        return cell(pick.1, pick.2);
    }
    let mut best = (i32::MIN, top.1, top.2);
    for &(s, x, y) in list.iter().take(breadth(level)) {
        let mut next = b.clone();
        next.c[idx(x as usize, y as usize)] = bot;
        let replies = ranked(&next, human);
        let worst = replies
            .iter()
            .take(breadth(level))
            .map(|&(_, rx, ry)| {
                let theirs = gain(&next, rx, ry, human);
                if theirs >= FIVE {
                    FIVE * 2
                } else {
                    theirs + gain(&next, rx, ry, bot)
                }
            })
            .max()
            .unwrap_or(0);
        let value = s - worst * 9 / 10;
        if value > best.0 {
            best = (value, x, y);
        }
    }
    cell(best.1, best.2)
}
