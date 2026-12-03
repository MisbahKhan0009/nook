//! English draughts rules: 8x8, men step and jump forward, kings both ways, captures are
//! forced, jumps continue until they cannot, and a man that reaches the far row becomes a
//! king and its turn ends. Side `1` is you (bottom, moving up), side `-1` is the bot.

pub const YOU: i8 = 1;
pub const BOT: i8 = -1;
const MAX_PATH: usize = 13;

/// Square index = `y * 8 + x`, `y = 0` is the top row. Only dark squares (`x + y` odd) are used.
pub fn idx(x: i32, y: i32) -> usize {
    (y * 8 + x) as usize
}

pub fn xy(i: u8) -> (i32, i32) {
    ((i % 8) as i32, (i / 8) as i32)
}

pub fn is_dark(i: usize) -> bool {
    let (x, y) = xy(i as u8);
    (x + y) % 2 == 1
}

/// `c3` style name: files `a..h` left to right, ranks `1..8` bottom to top.
pub fn name(i: u8) -> String {
    let (x, y) = xy(i);
    format!("{}{}", (b'a' + x as u8) as char, 8 - y)
}

/// One move: the squares visited, start first. A capture has hops of two squares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mv {
    path: [u8; MAX_PATH],
    len: u8,
}

impl Mv {
    fn new(path: &[u8]) -> Mv {
        let mut p = [0u8; MAX_PATH];
        p[..path.len()].copy_from_slice(path);
        Mv { path: p, len: path.len() as u8 }
    }

    pub fn path(&self) -> &[u8] {
        &self.path[..self.len as usize]
    }

    pub fn from(&self) -> u8 {
        self.path[0]
    }

    pub fn to(&self) -> u8 {
        self.path[self.len as usize - 1]
    }

    pub fn is_capture(&self) -> bool {
        let p = self.path();
        p.len() >= 2 && (xy(p[0]).0 - xy(p[1]).0).abs() == 2
    }

    /// Notation like `c3-d4` or `c3xe5xg7`.
    pub fn text(&self) -> String {
        let sep = if self.is_capture() { "x" } else { "-" };
        self.path().iter().map(|&s| name(s)).collect::<Vec<_>>().join(sep)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pos {
    /// `1` you man, `2` you king, `-1` bot man, `-2` bot king, `0` empty.
    pub b: [i8; 64],
}

impl Pos {
    pub fn start() -> Pos {
        let mut b = [0i8; 64];
        for (i, cell) in b.iter_mut().enumerate() {
            if !is_dark(i) {
                continue;
            }
            match xy(i as u8).1 {
                0..=2 => *cell = BOT,
                5..=7 => *cell = YOU,
                _ => {}
            }
        }
        Pos { b }
    }

    pub fn count(&self, side: i8) -> usize {
        self.b.iter().filter(|p| p.signum() == side).count()
    }

    pub fn kings(&self, side: i8) -> usize {
        self.b.iter().filter(|p| p.signum() == side && p.abs() == 2).count()
    }

    /// Forward direction of `side` (rows decrease for you).
    fn fwd(side: i8) -> i32 {
        -(side as i32)
    }

    fn king_row(side: i8) -> i32 {
        if side == YOU { 0 } else { 7 }
    }

    fn jumps(&self, from: usize, side: i8, out: &mut Vec<Mv>) {
        let mut board = self.b;
        let piece = board[from];
        board[from] = 0;
        let mut path = vec![from as u8];
        let mut caps: Vec<usize> = Vec::new();
        self.jump_dfs(&mut board, piece, side, &mut path, &mut caps, out);
    }

    fn jump_dfs(
        &self,
        board: &mut [i8; 64],
        piece: i8,
        side: i8,
        path: &mut Vec<u8>,
        caps: &mut Vec<usize>,
        out: &mut Vec<Mv>,
    ) {
        let (x, y) = xy(*path.last().unwrap_or(&0));
        let mut extended = false;
        for dy in [-1, 1] {
            if piece.abs() == 1 && dy != Self::fwd(side) {
                continue;
            }
            for dx in [-1, 1] {
                let (mx, my, lx, ly) = (x + dx, y + dy, x + 2 * dx, y + 2 * dy);
                if !(0..8).contains(&lx) || !(0..8).contains(&ly) {
                    continue;
                }
                let mid = idx(mx, my);
                if board[mid].signum() != -side || caps.contains(&mid) || board[idx(lx, ly)] != 0 {
                    continue;
                }
                extended = true;
                caps.push(mid);
                path.push(idx(lx, ly) as u8);
                if piece.abs() == 1 && ly == Self::king_row(side) {
                    out.push(Mv::new(path)); // crowned: the move ends here
                } else {
                    self.jump_dfs(board, piece, side, path, caps, out);
                }
                path.pop();
                caps.pop();
            }
        }
        if !extended && path.len() > 1 {
            out.push(Mv::new(path));
        }
    }

    /// All legal moves for `side`: only captures if any capture exists.
    pub fn moves(&self, side: i8) -> Vec<Mv> {
        let mut jumps = Vec::new();
        for i in 0..64 {
            if self.b[i].signum() == side {
                self.jumps(i, side, &mut jumps);
            }
        }
        if !jumps.is_empty() {
            return jumps;
        }
        let mut steps = Vec::new();
        for i in 0..64 {
            let p = self.b[i];
            if p.signum() != side {
                continue;
            }
            let (x, y) = xy(i as u8);
            for dy in [-1, 1] {
                if p.abs() == 1 && dy != Self::fwd(side) {
                    continue;
                }
                for dx in [-1, 1] {
                    let (nx, ny) = (x + dx, y + dy);
                    if (0..8).contains(&nx) && (0..8).contains(&ny) && self.b[idx(nx, ny)] == 0 {
                        steps.push(Mv::new(&[i as u8, idx(nx, ny) as u8]));
                    }
                }
            }
        }
        steps
    }

    /// The position after `m` (assumed legal) by `side`.
    pub fn apply(&self, m: &Mv, side: i8) -> Pos {
        let mut b = self.b;
        let mut piece = b[m.from() as usize];
        b[m.from() as usize] = 0;
        for w in m.path().windows(2) {
            let ((ax, ay), (bx, by)) = (xy(w[0]), xy(w[1]));
            if (ax - bx).abs() == 2 {
                b[idx((ax + bx) / 2, (ay + by) / 2)] = 0;
            }
        }
        if piece.abs() == 1 && xy(m.to()).1 == Self::king_row(side) {
            piece = 2 * side;
        }
        b[m.to() as usize] = piece;
        Pos { b }
    }

    /// Whether `m` moves a man (resets the draw counter along with captures).
    pub fn is_man_move(&self, m: &Mv) -> bool {
        self.b[m.from() as usize].abs() == 1
    }

    pub fn to_text(&self) -> String {
        self.b
            .iter()
            .map(|p| match p {
                1 => 'o',
                2 => 'O',
                -1 => 'x',
                -2 => 'X',
                _ => '.',
            })
            .collect()
    }

    pub fn from_text(s: &str) -> Option<Pos> {
        if s.chars().count() != 64 {
            return None;
        }
        let mut b = [0i8; 64];
        for (i, c) in s.chars().enumerate() {
            b[i] = match c {
                '.' => 0,
                'o' => 1,
                'O' => 2,
                'x' => -1,
                'X' => -2,
                _ => return None,
            };
            if b[i] != 0 && !is_dark(i) {
                return None;
            }
        }
        let p = Pos { b };
        (p.count(YOU) <= 12 && p.count(BOT) <= 12).then_some(p)
    }
}
