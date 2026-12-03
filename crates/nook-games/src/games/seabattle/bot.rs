//! Sea Battle bot. Easy hunts at random and finishes a ship it has hit by trying neighbours.
//! Normal and hard hunt with a probability density map over the ships still afloat; hard also
//! ignores placements that do not run through a known hit while one is open (target mode).

use super::rules::{Fleet, N};
use crate::game::Level;
use crate::rng::Rng;

/// Pick the next cell to shoot at on `board` (the player's fleet). Never repeats a shot.
pub(super) fn pick(board: &Fleet, level: Level, rng: &mut Rng) -> (usize, usize) {
    let open: Vec<(usize, usize)> = cells().filter(|&(x, y)| board.shot_at(x, y) == 0).collect();
    if open.is_empty() {
        return (0, 0);
    }
    let hits = open_hits(board);
    if level == Level::Easy {
        let mut near: Vec<(usize, usize)> = hits
            .iter()
            .flat_map(|&(x, y)| neighbours(x, y))
            .filter(|&(x, y)| board.shot_at(x, y) == 0)
            .collect();
        if near.is_empty() {
            near = open;
        }
        return near[rng.range(0, near.len() as i64) as usize];
    }
    let weights = density(board, level, &hits);
    let top = open.iter().map(|&(x, y)| weights[y * N + x]).max().unwrap_or(0);
    let best: Vec<(usize, usize)> =
        open.into_iter().filter(|&(x, y)| weights[y * N + x] == top).collect();
    best[rng.range(0, best.len() as i64) as usize]
}

fn cells() -> impl Iterator<Item = (usize, usize)> {
    (0..N).flat_map(|y| (0..N).map(move |x| (x, y)))
}

fn neighbours(x: usize, y: usize) -> Vec<(usize, usize)> {
    let mut v = Vec::new();
    if x > 0 {
        v.push((x - 1, y));
    }
    if y > 0 {
        v.push((x, y - 1));
    }
    if x + 1 < N {
        v.push((x + 1, y));
    }
    if y + 1 < N {
        v.push((x, y + 1));
    }
    v
}

/// Hit cells whose ship is still afloat.
fn open_hits(board: &Fleet) -> Vec<(usize, usize)> {
    cells()
        .filter(|&(x, y)| {
            board.shot_at(x, y) == 2 && board.ship_at(x, y).is_some_and(|i| !board.sunk(i))
        })
        .collect()
}

/// For every ship still afloat, every placement that fits the known misses and sunk ships adds
/// weight to its unshot cells; placements through open hits weigh much more.
fn density(board: &Fleet, level: Level, hits: &[(usize, usize)]) -> Vec<u32> {
    let mut w = vec![0u32; N * N];
    let boost = if level == Level::Hard { 40 } else { 8 };
    let blocked = |x: usize, y: usize| match board.shot_at(x, y) {
        1 => true,
        2 => !hits.contains(&(x, y)),
        _ => false,
    };
    for (i, ship) in board.ships.iter().enumerate() {
        if board.sunk(i) {
            continue;
        }
        for horiz in [true, false] {
            let (mx, my) = if horiz { (N - ship.len + 1, N) } else { (N, N - ship.len + 1) };
            for y in 0..my {
                for x in 0..mx {
                    let cs: Vec<(usize, usize)> = (0..ship.len)
                        .map(|k| if horiz { (x + k, y) } else { (x, y + k) })
                        .collect();
                    if cs.iter().any(|&(cx, cy)| blocked(cx, cy)) {
                        continue;
                    }
                    let covered = cs.iter().filter(|c| hits.contains(c)).count() as u32;
                    if covered == 0 && level == Level::Hard && !hits.is_empty() {
                        continue;
                    }
                    for &(cx, cy) in &cs {
                        if board.shot_at(cx, cy) == 0 {
                            w[cy * N + cx] += 1 + boost * covered;
                        }
                    }
                }
            }
        }
    }
    w
}
