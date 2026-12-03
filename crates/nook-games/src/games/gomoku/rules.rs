//! Gomoku board: 15x15, five or more in a row wins (exactly five is not required).

pub const N: usize = 15;

pub const DIRS: [(i32, i32); 4] = [(1, 0), (0, 1), (1, 1), (1, -1)];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Board {
    pub c: Vec<u8>,
}

pub fn idx(x: usize, y: usize) -> usize {
    y * N + x
}

fn inside(x: i32, y: i32) -> bool {
    x >= 0 && y >= 0 && (x as usize) < N && (y as usize) < N
}

impl Board {
    #[cfg(test)]
    pub fn empty() -> Board {
        Board { c: vec![0; N * N] }
    }

    pub fn from_slice(v: &[u8]) -> Option<Board> {
        (v.len() == N * N && v.iter().all(|&x| x <= 2)).then(|| Board { c: v.to_vec() })
    }

    pub fn get(&self, x: i32, y: i32) -> u8 {
        if inside(x, y) {
            self.c[idx(x as usize, y as usize)]
        } else {
            3
        }
    }

    pub fn is_empty(&self) -> bool {
        self.c.iter().all(|&v| v == 0)
    }

    pub fn full(&self) -> bool {
        self.c.iter().all(|&v| v != 0)
    }

    /// Cells of the line of five or more through (x, y), empty if there is none.
    pub fn five_line(&self, x: usize, y: usize) -> Vec<usize> {
        let p = self.c[idx(x, y)];
        if p == 0 {
            return Vec::new();
        }
        for (dx, dy) in DIRS {
            let mut cells = vec![idx(x, y)];
            for sign in [1, -1] {
                let (mut cx, mut cy) = (x as i32 + dx * sign, y as i32 + dy * sign);
                while self.get(cx, cy) == p {
                    cells.push(idx(cx as usize, cy as usize));
                    cx += dx * sign;
                    cy += dy * sign;
                }
            }
            if cells.len() >= 5 {
                return cells;
            }
        }
        Vec::new()
    }

    #[cfg(test)]
    pub fn wins_at(&self, x: usize, y: usize) -> bool {
        !self.five_line(x, y).is_empty()
    }
}
