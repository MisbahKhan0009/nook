//! Go 9x9 rules: captures, simple ko, no suicide, area (Chinese) scoring.
//!
//! Colours: 1 = black (you, moves first), 2 = white (bot, gets komi). Dead stones are not
//! detected: at the end every stone on the board counts as alive, so capture dead stones
//! before passing.

pub const N: usize = 9;
pub const CELLS: usize = N * N;
/// Komi 6.5, stored doubled so scores stay integers.
pub const KOMI2: i32 = 13;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Illegal {
    Occupied,
    Ko,
    Suicide,
}

impl Illegal {
    pub fn text(self) -> &'static str {
        match self {
            Illegal::Occupied => "that point is taken",
            Illegal::Ko => "ko: you cannot retake yet",
            Illegal::Suicide => "suicide is not allowed",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Position {
    pub c: [u8; CELLS],
    /// A point the next player may not play (simple ko).
    pub ko: Option<usize>,
    /// Stones captured so far by black and by white.
    pub caps: [u32; 2],
}

/// Neighbour points of `i`; returns how many were written to `out`.
pub fn nbrs(i: usize, out: &mut [usize; 4]) -> usize {
    let (x, y) = (i % N, i / N);
    let mut n = 0;
    if x > 0 {
        out[n] = i - 1;
        n += 1;
    }
    if x + 1 < N {
        out[n] = i + 1;
        n += 1;
    }
    if y > 0 {
        out[n] = i - N;
        n += 1;
    }
    if y + 1 < N {
        out[n] = i + N;
        n += 1;
    }
    n
}

/// Flood the group at `start`: fills `stones`, returns (size, liberties).
fn flood(c: &[u8; CELLS], start: usize, stones: &mut [usize; CELLS]) -> (usize, usize) {
    let col = c[start];
    let mut seen = [false; CELLS];
    let mut lib = [false; CELLS];
    let (mut n, mut libs, mut head) = (1, 0, 0);
    stones[0] = start;
    seen[start] = true;
    let mut nb = [0usize; 4];
    while head < n {
        let s = stones[head];
        head += 1;
        for k in 0..nbrs(s, &mut nb) {
            let t = nb[k];
            if c[t] == 0 {
                if !lib[t] {
                    lib[t] = true;
                    libs += 1;
                }
            } else if c[t] == col && !seen[t] {
                seen[t] = true;
                stones[n] = t;
                n += 1;
            }
        }
    }
    (n, libs)
}

impl Position {
    #[cfg(test)]
    pub fn empty() -> Position {
        Position {
            c: [0; CELLS],
            ko: None,
            caps: [0; 2],
        }
    }

    /// Play `col` at `i`. On success returns the number of stones captured.
    pub fn play(&mut self, i: usize, col: u8) -> Result<u32, Illegal> {
        if i >= CELLS || self.c[i] != 0 {
            return Err(Illegal::Occupied);
        }
        if self.ko == Some(i) {
            return Err(Illegal::Ko);
        }
        let mut next = self.c;
        next[i] = col;
        let (mut captured, mut cap_point) = (0u32, 0usize);
        let mut nb = [0usize; 4];
        let mut stones = [0usize; CELLS];
        for k in 0..nbrs(i, &mut nb) {
            let t = nb[k];
            if next[t] == 3 - col {
                let (n, libs) = flood(&next, t, &mut stones);
                if libs == 0 {
                    for &s in &stones[..n] {
                        next[s] = 0;
                    }
                    captured += n as u32;
                    cap_point = t;
                }
            }
        }
        let (size, libs) = flood(&next, i, &mut stones);
        if libs == 0 {
            return Err(Illegal::Suicide);
        }
        self.ko = (captured == 1 && size == 1 && libs == 1).then_some(cap_point);
        self.c = next;
        self.caps[col as usize - 1] += captured;
        Ok(captured)
    }

    /// A pass: the ko restriction ends.
    pub fn pass(&mut self) {
        self.ko = None;
    }

    pub fn is_legal(&self, i: usize, col: u8) -> bool {
        self.clone().play(i, col).is_ok()
    }

    /// True if `i` is an empty point surrounded by `col` (a real-looking eye): playing there
    /// only hurts `col`. Used to keep the bot from filling its own eyes.
    pub fn is_eye(&self, i: usize, col: u8) -> bool {
        if self.c[i] != 0 {
            return false;
        }
        let mut nb = [0usize; 4];
        let n = nbrs(i, &mut nb);
        if nb[..n].iter().any(|&t| self.c[t] != col) {
            return false;
        }
        let (x, y) = ((i % N) as i32, (i / N) as i32);
        let (mut bad, mut seen) = (0, 0);
        for (dx, dy) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
            let (px, py) = (x + dx, y + dy);
            if px < 0 || py < 0 || px >= N as i32 || py >= N as i32 {
                continue;
            }
            seen += 1;
            bad += (self.c[py as usize * N + px as usize] == 3 - col) as i32;
        }
        let on_edge = seen < 4;
        if on_edge { bad == 0 } else { bad <= 1 }
    }

    /// Area score (stones plus single-colour territory) for black and white, no komi.
    pub fn area(&self) -> (i32, i32) {
        let (mut black, mut white) = (0, 0);
        let mut seen = [false; CELLS];
        let mut nb = [0usize; 4];
        for s in 0..CELLS {
            match self.c[s] {
                1 => black += 1,
                2 => white += 1,
                _ if !seen[s] => {
                    let (mut stack, mut size) = (vec![s], 0);
                    let (mut touches_b, mut touches_w) = (false, false);
                    seen[s] = true;
                    while let Some(p) = stack.pop() {
                        size += 1;
                        for k in 0..nbrs(p, &mut nb) {
                            let t = nb[k];
                            match self.c[t] {
                                0 if !seen[t] => {
                                    seen[t] = true;
                                    stack.push(t);
                                }
                                1 => touches_b = true,
                                2 => touches_w = true,
                                _ => {}
                            }
                        }
                    }
                    if touches_b && !touches_w {
                        black += size;
                    } else if touches_w && !touches_b {
                        white += size;
                    }
                }
                _ => {}
            }
        }
        (black, white)
    }

    /// Doubled margin from black's point of view: positive means black wins.
    pub fn margin2(&self) -> i32 {
        let (b, w) = self.area();
        2 * (b - w) - KOMI2
    }
}
