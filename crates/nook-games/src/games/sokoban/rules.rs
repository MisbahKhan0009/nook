//! Sokoban board and the move rule. Cells are indexed `y * w + x`.

/// Up, down, left, right.
pub const DIRS: [(i32, i32); 4] = [(0, -1), (0, 1), (-1, 0), (1, 0)];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Board {
    pub w: usize,
    pub h: usize,
    pub wall: Vec<bool>,
    pub goal: Vec<bool>,
    /// Starting box cells.
    pub boxes: Vec<usize>,
    /// Starting player cell.
    pub player: usize,
}

impl Board {
    /// Parse the usual notation: `#` wall, `.` goal, `$` box, `*` box on goal, `@` player,
    /// `+` player on goal, space floor. Returns `None` unless there is one player and as many
    /// boxes as goals.
    pub fn parse(rows: &[&str]) -> Option<Board> {
        let h = rows.len();
        let w = rows.iter().map(|r| r.chars().count()).max()?;
        let mut b = Board {
            w,
            h,
            wall: vec![false; w * h],
            goal: vec![false; w * h],
            boxes: Vec::new(),
            player: usize::MAX,
        };
        for (y, row) in rows.iter().enumerate() {
            for (x, c) in row.chars().enumerate() {
                let i = y * w + x;
                match c {
                    '#' => b.wall[i] = true,
                    '.' => b.goal[i] = true,
                    '$' => b.boxes.push(i),
                    '*' => {
                        b.goal[i] = true;
                        b.boxes.push(i);
                    }
                    '@' => b.player = i,
                    '+' => {
                        b.goal[i] = true;
                        b.player = i;
                    }
                    ' ' => {}
                    _ => return None,
                }
            }
            // Pad short rows with walls so the board is a clean rectangle.
            for x in row.chars().count()..w {
                b.wall[y * w + x] = true;
            }
        }
        let goals = b.goal.iter().filter(|g| **g).count();
        (b.player != usize::MAX && !b.boxes.is_empty() && goals == b.boxes.len()).then_some(b)
    }

    pub fn xy(&self, i: usize) -> (i32, i32) {
        ((i % self.w) as i32, (i / self.w) as i32)
    }

    /// The cell next to `i` in direction `d`, or `None` outside the board.
    pub fn next(&self, i: usize, d: usize) -> Option<usize> {
        let (x, y) = self.xy(i);
        let (nx, ny) = (x + DIRS[d].0, y + DIRS[d].1);
        if nx < 0 || ny < 0 || nx >= self.w as i32 || ny >= self.h as i32 {
            return None;
        }
        Some(ny as usize * self.w + nx as usize)
    }

    /// Structural check used when loading a save.
    pub fn sane(&self, boxes: &[usize], player: usize) -> bool {
        let n = self.w * self.h;
        player < n
            && !self.wall[player]
            && boxes.len() == self.boxes.len()
            && boxes.iter().all(|&b| b < n && !self.wall[b] && b != player)
            && boxes
                .iter()
                .enumerate()
                .all(|(i, b)| !boxes[..i].contains(b))
    }
}

/// Try to move the player one step in direction `d`. `Some(pushed)` if the move happened.
pub fn step(b: &Board, boxes: &mut [usize], player: &mut usize, d: usize) -> Option<bool> {
    let to = b.next(*player, d)?;
    if b.wall[to] {
        return None;
    }
    if let Some(k) = boxes.iter().position(|&c| c == to) {
        let beyond = b.next(to, d)?;
        if b.wall[beyond] || boxes.contains(&beyond) {
            return None;
        }
        boxes[k] = beyond;
        *player = to;
        return Some(true);
    }
    *player = to;
    Some(false)
}

/// Undo a move made in direction `d` (`pushed` tells whether it moved a box).
pub fn unstep(b: &Board, boxes: &mut [usize], player: &mut usize, d: usize, pushed: bool) {
    if pushed
        && let Some(beyond) = b.next(*player, d)
        && let Some(k) = boxes.iter().position(|&c| c == beyond)
    {
        boxes[k] = *player;
    }
    if let Some(prev) = b.next(*player, d ^ 1) {
        *player = prev;
    }
}

pub fn solved(b: &Board, boxes: &[usize]) -> bool {
    boxes.iter().all(|&c| b.goal[c])
}

/// Cells the player can walk to without pushing.
pub fn reach(b: &Board, boxes: &[usize], player: usize) -> Vec<bool> {
    let mut seen = vec![false; b.w * b.h];
    seen[player] = true;
    let mut stack = vec![player];
    while let Some(c) = stack.pop() {
        for d in 0..DIRS.len() {
            if let Some(n) = b.next(c, d)
                && !seen[n]
                && !b.wall[n]
                && !boxes.contains(&n)
            {
                seen[n] = true;
                stack.push(n);
            }
        }
    }
    seen
}
