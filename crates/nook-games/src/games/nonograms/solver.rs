//! Clues, the line solver and the uniqueness check.
//!
//! A cell is `U` (unknown), `F` (filled) or `E` (empty). The line solver finds, for one row or
//! column, every cell that has the same value in all arrangements still possible. Running it
//! over all lines until nothing changes solves easy puzzles; a small depth-first search on top
//! of it counts solutions (stopping at two) so we know a puzzle has exactly one.

pub const U: u8 = 0;
pub const F: u8 = 1;
pub const E: u8 = 2;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Clues {
    pub rows: Vec<Vec<u8>>,
    pub cols: Vec<Vec<u8>>,
}

/// Run lengths of the filled cells of a line.
pub fn runs(line: impl Iterator<Item = bool>) -> Vec<u8> {
    let (mut out, mut run) = (Vec::new(), 0u8);
    for on in line {
        if on {
            run += 1;
        } else if run > 0 {
            out.push(run);
            run = 0;
        }
    }
    if run > 0 {
        out.push(run);
    }
    out
}

/// Clues of a picture (`sol[y * w + x]`).
pub fn clues(sol: &[bool], w: usize, h: usize) -> Clues {
    Clues {
        rows: (0..h)
            .map(|y| runs((0..w).map(|x| sol[y * w + x])))
            .collect(),
        cols: (0..w)
            .map(|x| runs((0..h).map(|y| sol[y * w + x])))
            .collect(),
    }
}

/// Narrow one line. `None` if no arrangement fits; otherwise whether anything changed.
pub fn solve_line(clue: &[u8], line: &mut [u8]) -> Option<bool> {
    let (n, k) = (line.len(), clue.len());
    // can[i][j]: cells i.. can hold clues j.. given what is already known.
    let mut can = vec![vec![false; k + 1]; n + 2];
    can[n][k] = true;
    let block_ok = |i: usize, len: usize, line: &[u8]| {
        i + len <= n
            && line[i..i + len].iter().all(|&c| c != E)
            && (i + len == n || line[i + len] != F)
    };
    for i in (0..n).rev() {
        for j in 0..=k {
            let skip = line[i] != F && can[i + 1][j];
            let put = j < k && block_ok(i, clue[j] as usize, line) && {
                let next = (i + clue[j] as usize + 1).min(n);
                can[next][j + 1]
            };
            can[i][j] = skip || put;
        }
    }
    if !can[0][0] {
        return None;
    }
    let mut reach = vec![vec![false; k + 1]; n + 2];
    reach[0][0] = true;
    let (mut may_fill, mut may_empty) = (vec![false; n], vec![false; n]);
    for i in 0..n {
        for j in 0..=k {
            if !reach[i][j] {
                continue;
            }
            if line[i] != F && can[i + 1][j] {
                reach[i + 1][j] = true;
                may_empty[i] = true;
            }
            if j < k && block_ok(i, clue[j] as usize, line) {
                let len = clue[j] as usize;
                let next = (i + len + 1).min(n);
                if can[next][j + 1] {
                    reach[next][j + 1] = true;
                    may_fill[i..i + len].iter_mut().for_each(|c| *c = true);
                    if i + len < n {
                        may_empty[i + len] = true;
                    }
                }
            }
        }
    }
    let mut changed = false;
    for i in 0..n {
        let new = match (may_fill[i], may_empty[i]) {
            (true, false) => F,
            (false, true) => E,
            (true, true) => line[i],
            (false, false) => return None,
        };
        if new != line[i] {
            line[i] = new;
            changed = true;
        }
    }
    Some(changed)
}

/// Apply the line solver to every row and column until nothing changes. `false` on a
/// contradiction.
pub fn propagate(c: &Clues, w: usize, h: usize, grid: &mut [u8]) -> bool {
    loop {
        let mut changed = false;
        for y in 0..h {
            let mut line: Vec<u8> = grid[y * w..(y + 1) * w].to_vec();
            match solve_line(&c.rows[y], &mut line) {
                None => return false,
                Some(true) => {
                    grid[y * w..(y + 1) * w].copy_from_slice(&line);
                    changed = true;
                }
                Some(false) => {}
            }
        }
        for x in 0..w {
            let mut line: Vec<u8> = (0..h).map(|y| grid[y * w + x]).collect();
            match solve_line(&c.cols[x], &mut line) {
                None => return false,
                Some(true) => {
                    for (y, v) in line.iter().enumerate() {
                        grid[y * w + x] = *v;
                    }
                    changed = true;
                }
                Some(false) => {}
            }
        }
        if !changed {
            return true;
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Solutions {
    /// Exactly one picture fits the clues.
    One(Vec<bool>),
    /// Two or more (or none) fit.
    NotUnique,
    /// The search budget ran out before it could tell.
    Unknown,
}

/// Count the pictures that fit `c`, up to two, spending at most `budget` search nodes.
pub fn solve(c: &Clues, w: usize, h: usize, budget: usize) -> Solutions {
    let mut found: Vec<Vec<bool>> = Vec::new();
    let mut nodes = 0usize;
    let ok = search(c, w, h, vec![U; w * h], &mut found, &mut nodes, budget);
    match (ok, found.len()) {
        (false, n) if n < 2 => Solutions::Unknown,
        (_, 1) => Solutions::One(found.remove(0)),
        _ => Solutions::NotUnique,
    }
}

/// `false` if the budget ran out.
fn search(
    c: &Clues,
    w: usize,
    h: usize,
    mut grid: Vec<u8>,
    found: &mut Vec<Vec<bool>>,
    nodes: &mut usize,
    budget: usize,
) -> bool {
    *nodes += 1;
    if *nodes > budget {
        return false;
    }
    if !propagate(c, w, h, &mut grid) {
        return true;
    }
    let Some(pos) = grid.iter().position(|&v| v == U) else {
        found.push(grid.iter().map(|&v| v == F).collect());
        return true;
    };
    for v in [F, E] {
        let mut next = grid.clone();
        next[pos] = v;
        if !search(c, w, h, next, found, nodes, budget) {
            return false;
        }
        if found.len() >= 2 {
            return true;
        }
    }
    true
}
