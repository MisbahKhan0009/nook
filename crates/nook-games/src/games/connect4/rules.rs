//! Connect Four board rules: gravity drop and four-in-a-row detection. Row 0 is the top row.

pub const W: usize = 7;
pub const H: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Board {
    pub c: [u8; W * H],
}

const DIRS: [(i32, i32); 4] = [(0, 1), (1, 0), (1, 1), (1, -1)];

pub fn idx(r: usize, c: usize) -> usize {
    r * W + c
}

impl Board {
    pub fn empty() -> Board {
        Board { c: [0; W * H] }
    }

    pub fn from_slice(v: &[u8]) -> Option<Board> {
        let c: [u8; W * H] = v.try_into().ok()?;
        c.iter().all(|&x| x <= 2).then_some(Board { c })
    }

    /// Row where a disc dropped in `col` lands, if the column is not full.
    pub fn drop_row(&self, col: usize) -> Option<usize> {
        if col >= W {
            return None;
        }
        (0..H).rev().find(|&r| self.c[idx(r, col)] == 0)
    }

    /// Drop a disc for `p` (1 or 2); returns the row it landed in.
    pub fn put(&mut self, col: usize, p: u8) -> Option<usize> {
        let r = self.drop_row(col)?;
        self.c[idx(r, col)] = p;
        Some(r)
    }

    pub fn full(&self) -> bool {
        self.c[..W].iter().all(|&x| x != 0)
    }

    /// Length of the run of `p` through (r, c) in direction (dr, dc), both ways.
    fn run(&self, r: usize, c: usize, (dr, dc): (i32, i32)) -> usize {
        let p = self.c[idx(r, c)];
        let mut n = 1;
        for sign in [1, -1] {
            let (mut y, mut x) = (r as i32 + dr * sign, c as i32 + dc * sign);
            while y >= 0
                && x >= 0
                && (y as usize) < H
                && (x as usize) < W
                && self.c[idx(y as usize, x as usize)] == p
            {
                n += 1;
                y += dr * sign;
                x += dc * sign;
            }
        }
        n
    }

    /// True if the disc at (r, c) is part of four or more in a row.
    pub fn wins_at(&self, r: usize, c: usize) -> bool {
        self.c[idx(r, c)] != 0 && DIRS.iter().any(|&d| self.run(r, c, d) >= 4)
    }

    /// Cells of the winning line through (r, c), for highlighting (empty if none).
    pub fn win_line(&self, r: usize, c: usize) -> Vec<usize> {
        let p = self.c[idx(r, c)];
        for &(dr, dc) in &DIRS {
            if p == 0 || self.run(r, c, (dr, dc)) < 4 {
                continue;
            }
            let mut cells = vec![idx(r, c)];
            for sign in [1, -1] {
                let (mut y, mut x) = (r as i32 + dr * sign, c as i32 + dc * sign);
                while y >= 0
                    && x >= 0
                    && (y as usize) < H
                    && (x as usize) < W
                    && self.c[idx(y as usize, x as usize)] == p
                {
                    cells.push(idx(y as usize, x as usize));
                    y += dr * sign;
                    x += dc * sign;
                }
            }
            return cells;
        }
        Vec::new()
    }

    /// Window-based heuristic from `p`'s point of view: open lines and the centre column.
    pub fn eval(&self, p: u8) -> i32 {
        let q = 3 - p;
        let mut s = 0;
        for r in 0..H {
            s += 3 * (self.c[idx(r, W / 2)] == p) as i32 - 3 * (self.c[idx(r, W / 2)] == q) as i32;
        }
        for r in 0..H as i32 {
            for c in 0..W as i32 {
                for &(dr, dc) in &DIRS {
                    let (er, ec) = (r + 3 * dr, c + 3 * dc);
                    if er < 0 || er >= H as i32 || ec < 0 || ec >= W as i32 {
                        continue;
                    }
                    let (mut m, mut t) = (0, 0);
                    for k in 0..4 {
                        let v = self.c[idx((r + k * dr) as usize, (c + k * dc) as usize)];
                        m += (v == p) as usize;
                        t += (v == q) as usize;
                    }
                    const W3: [i32; 4] = [0, 1, 5, 20];
                    if t == 0 && m > 0 && m < 4 {
                        s += W3[m];
                    } else if m == 0 && t > 0 && t < 4 {
                        s -= W3[t];
                    }
                }
            }
        }
        s
    }
}
