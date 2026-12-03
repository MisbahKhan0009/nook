//! The 50 levels of nook's Sokoban. They are ORIGINAL to nook: levels 1-10 were drawn by hand
//! for this game, levels 11-50 come from the seeded reverse-pull generator below (fixed seeds,
//! so a level number always means the same puzzle). No third-party level set is used. Tests
//! prove every one of them solvable.

use super::rules::{self, Board, DIRS};
use crate::rng::Rng;

pub const TOTAL: usize = 50;
const HAND: usize = 10;

const HAND_MADE: [&[&str]; HAND] = [
    &["#####", "#@$.#", "#####"],
    &["#######", "#@ $ .#", "#######"],
    &["######", "#.   #", "#  $ #", "#  @ #", "######"],
    &["#######", "#     #", "# $ $ #", "#. @ .#", "#######"],
    &["#######", "#.    #", "#.$$  #", "#  @  #", "#######"],
    &[
        "#######", "#     #", "# .$. #", "#  $  #", "# @   #", "#######",
    ],
    &[
        "#######", "#. .  #", "# $$  #", "#   # #", "# @   #", "#######",
    ],
    &[
        "########", "#. . . #", "#  $ $ #", "# $@   #", "#      #", "########",
    ],
    &[
        "##########",
        "#        #",
        "# $$$    #",
        "#        #",
        "#  ...  @#",
        "##########",
    ],
    &[
        "##########",
        "#   #    #",
        "# $ #  . #",
        "# $    . #",
        "#@  #    #",
        "##########",
    ],
];

/// Level `idx` (0-based; values past the end clamp to the last level).
pub fn board(idx: usize) -> Board {
    let idx = idx.min(TOTAL - 1);
    if idx < HAND {
        return Board::parse(HAND_MADE[idx]).unwrap_or_else(|| generate(idx as u64, 6, 5, 2, 8, 0));
    }
    let t = idx - HAND; // 0..40, harder as it grows
    let (w, h) = (7 + t / 8, 6 + t / 10);
    let boxes = 2 + t / 10;
    generate(0x50C0_BA00 + idx as u64, w, h, boxes, 10 + 3 * t, 2 + t / 8)
}

/// Reverse-pull generator: start from a solved room (boxes on goals), then walk the player
/// around pulling boxes. Every reached position can be solved by playing the pulls backwards.
pub fn generate(
    seed: u64,
    w: usize,
    h: usize,
    boxes: usize,
    pulls: usize,
    extra_walls: usize,
) -> Board {
    let mut rng = Rng::new(seed);
    let mut b = Board {
        w,
        h,
        wall: vec![false; w * h],
        goal: vec![false; w * h],
        ..Board::default()
    };
    for i in 0..w * h {
        let (x, y) = (i % w, i / w);
        b.wall[i] = x == 0 || y == 0 || x == w - 1 || y == h - 1;
    }
    for _ in 0..extra_walls {
        let i = rng.range(1, h as i64 - 1) as usize * w + rng.range(1, w as i64 - 1) as usize;
        b.wall[i] = true;
    }
    // Keep only the biggest connected floor area so nothing is stranded.
    let comp = biggest_area(&b);
    for i in 0..w * h {
        b.wall[i] = !comp.contains(&i);
    }
    let mut free = comp.clone();
    rng.shuffle(&mut free);
    let boxes = boxes.min(free.len().saturating_sub(1)).max(1);
    let mut cells: Vec<usize> = free[..boxes].to_vec();
    for &c in &cells {
        b.goal[c] = true;
    }
    let mut player = free[boxes];
    let (mut done, mut tries) = (0, 0);
    let mut last: Option<(usize, usize)> = None; // box and the cell it was just pulled from
    let want_off = boxes;
    loop {
        let off = cells.iter().filter(|&&c| !b.goal[c]).count();
        if (done >= pulls && off >= want_off) || tries > pulls * 4 + 40 {
            break;
        }
        tries += 1;
        // Every legal pull: box `k` moves to `c + d`, the player ends on `c + 2d`.
        let region = rules::reach(&b, &cells, player);
        let mut options = Vec::new();
        for (k, &c) in cells.iter().enumerate() {
            for d in 0..DIRS.len() {
                if let (Some(p), Some(q)) = (b.next(c, d), b.next(c, d).and_then(|p| b.next(p, d)))
                    && region[p]
                    && !b.wall[q]
                    && !cells.contains(&q)
                    && last != Some((k, p))
                {
                    options.push((k, p, q));
                }
            }
        }
        if options.is_empty() {
            break;
        }
        let (k, p, q) = options[rng.range(0, options.len() as i64) as usize];
        last = Some((k, cells[k]));
        cells[k] = p;
        player = q;
        done += 1;
    }
    b.boxes = cells;
    b.player = player;
    b
}

/// Cells of the largest 4-connected floor area.
fn biggest_area(b: &Board) -> Vec<usize> {
    let mut seen = vec![false; b.w * b.h];
    let mut best: Vec<usize> = Vec::new();
    for s in 0..b.w * b.h {
        if seen[s] || b.wall[s] {
            continue;
        }
        let (mut area, mut stack) = (Vec::new(), vec![s]);
        seen[s] = true;
        while let Some(c) = stack.pop() {
            area.push(c);
            for d in 0..DIRS.len() {
                if let Some(n) = b.next(c, d)
                    && !seen[n]
                    && !b.wall[n]
                {
                    seen[n] = true;
                    stack.push(n);
                }
            }
        }
        if area.len() > best.len() {
            best = area;
        }
    }
    best.sort_unstable();
    best
}
