//! Blocks: falling-blocks puzzle. 10×20 well, SRS rotation with wall kicks, 7-bag randomiser,
//! ghost piece, hold and a 3-piece next queue. Real-time: gravity runs from `tick(dt)`.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde::{Deserialize, Serialize};

use crate::game::{Game, GameKey, Level, Meta, Outcome};
use crate::rng::Rng;

mod pieces;
#[cfg(test)]
mod tests;
mod view;

pub const W: i32 = 10;
pub const H: i32 = 20;
/// Milliseconds a grounded piece may rest before it locks.
const LOCK_MS: u32 = 500;
/// How many move/rotate actions may postpone a lock.
const MAX_RESETS: u32 = 15;
const NEXT_SHOWN: usize = 3;
/// Gravity (ms per row) for speed levels 1..; the last entry holds for higher levels.
const GRAVITY: [u32; 15] = [1000, 793, 618, 473, 355, 262, 190, 135, 94, 64, 50, 42, 36, 30, 25];

pub fn meta() -> Meta {
    Meta { id: "blocks", name: "Blocks", mode: "solo", new, load }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(Blocks::fresh(level, seed, 0))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let b: Blocks = serde_json::from_value(v.clone()).ok()?;
    b.valid().then(|| Box::new(b) as Box<dyn Game>)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    pub kind: u8,
    pub rot: u8,
    /// Top-left of the rotation box in well cells (may be negative).
    pub x: i32,
    pub y: i32,
}

impl Piece {
    fn spawn(kind: u8) -> Piece {
        Piece { kind, rot: 0, x: 3, y: 0 }
    }

    pub fn cells(&self) -> [(i32, i32); 4] {
        pieces::cells(self.kind, self.rot).map(|(cx, cy)| (self.x + cx, self.y + cy))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Blocks {
    /// `W*H` cells, row-major from the top; 0 empty, otherwise piece kind + 1.
    board: Vec<u8>,
    cur: Piece,
    hold: Option<u8>,
    hold_used: bool,
    /// Pieces coming next (front first), always at least `NEXT_SHOWN` long.
    queue: Vec<u8>,
    /// What is left of the current 7-bag.
    bag: Vec<u8>,
    score: u64,
    best: u64,
    lines: u32,
    /// Speed level at the start (set by difficulty); speed level = start + lines / 10.
    start_level: u32,
    over: bool,
    level: Level,
    /// Pieces locked so far.
    moves: u32,
    /// Milliseconds towards the next gravity step.
    acc: u32,
    lock_acc: u32,
    resets: u32,
    rng: Rng,
}

impl Blocks {
    fn fresh(level: Level, seed: u64, best: u64) -> Blocks {
        let mut b = Blocks {
            board: vec![0; (W * H) as usize],
            cur: Piece::spawn(0),
            hold: None,
            hold_used: false,
            queue: Vec::new(),
            bag: Vec::new(),
            score: 0,
            best,
            lines: 0,
            start_level: match level {
                Level::Easy => 1,
                Level::Normal => 3,
                Level::Hard => 6,
            },
            over: false,
            level,
            moves: 0,
            acc: 0,
            lock_acc: 0,
            resets: 0,
            rng: Rng::new(seed),
        };
        b.refill();
        let first = b.queue.remove(0);
        b.cur = Piece::spawn(first);
        b.refill();
        b
    }

    fn valid(&self) -> bool {
        let kind_ok = |k: &u8| *k < pieces::KINDS;
        self.board.len() == (W * H) as usize
            && self.board.iter().all(|&c| c <= pieces::KINDS)
            && kind_ok(&self.cur.kind)
            && self.cur.rot < 4
            && self.hold.iter().all(kind_ok)
            && self.queue.iter().all(kind_ok)
            && self.bag.iter().all(kind_ok)
            && self.queue.len() >= NEXT_SHOWN
            && self.queue.len() <= 20
            && self.bag.len() <= 7
            && self.start_level >= 1
            && (self.over || self.fits(&self.cur))
    }

    /// Next piece from the 7-bag (a shuffled set of all seven, refilled when empty).
    fn take(&mut self) -> u8 {
        if self.bag.is_empty() {
            self.bag = (0..pieces::KINDS).collect();
            self.rng.shuffle(&mut self.bag);
        }
        self.bag.pop().unwrap_or(0)
    }

    fn refill(&mut self) {
        while self.queue.len() < NEXT_SHOWN + 1 {
            let k = self.take();
            self.queue.push(k);
        }
    }

    fn cell(&self, x: i32, y: i32) -> u8 {
        if x < 0 || x >= W || y >= H {
            return 1; // walls and floor are solid
        }
        if y < 0 { 0 } else { self.board[(y * W + x) as usize] }
    }

    fn fits(&self, p: &Piece) -> bool {
        p.cells().iter().all(|&(x, y)| self.cell(x, y) == 0)
    }

    /// Speed level: starts by difficulty, +1 per 10 lines.
    pub fn speed_level(&self) -> u32 {
        self.start_level + self.lines / 10
    }

    fn gravity_ms(&self) -> u32 {
        GRAVITY[(self.speed_level() as usize - 1).min(GRAVITY.len() - 1)]
    }

    fn grounded(&self) -> bool {
        !self.fits(&Piece { y: self.cur.y + 1, ..self.cur })
    }

    /// Where the current piece would land.
    pub fn ghost(&self) -> Piece {
        let mut p = self.cur;
        while self.fits(&Piece { y: p.y + 1, ..p }) {
            p.y += 1;
        }
        p
    }

    /// Resting on the stack: a successful move buys more time, up to `MAX_RESETS` times.
    fn moved(&mut self) {
        if self.grounded() && self.resets < MAX_RESETS {
            self.resets += 1;
            self.lock_acc = 0;
        }
    }

    fn try_move(&mut self, dx: i32, dy: i32) -> bool {
        let p = Piece { x: self.cur.x + dx, y: self.cur.y + dy, ..self.cur };
        if self.over || !self.fits(&p) {
            return false;
        }
        self.cur = p;
        if dy == 0 {
            self.moved();
        }
        true
    }

    fn rotate(&mut self, cw: bool) -> bool {
        if self.over {
            return false;
        }
        let rot = (self.cur.rot + if cw { 1 } else { 3 }) % 4;
        for (dx, dy) in pieces::kicks(self.cur.kind, self.cur.rot, cw) {
            let p = Piece { rot, x: self.cur.x + dx, y: self.cur.y + dy, ..self.cur };
            if self.fits(&p) {
                self.cur = p;
                self.moved();
                return true;
            }
        }
        false
    }

    fn spawn_next(&mut self) {
        let k = self.queue.remove(0);
        self.refill();
        self.cur = Piece::spawn(k);
        self.hold_used = false;
        self.acc = 0;
        self.lock_acc = 0;
        self.resets = 0;
        if !self.fits(&self.cur) {
            self.end();
        }
    }

    fn end(&mut self) {
        self.over = true;
        self.best = self.best.max(self.score);
    }

    /// Fix the current piece into the board, clear lines, score, spawn the next piece.
    fn lock(&mut self) {
        for (x, y) in self.cur.cells() {
            if y >= 0 && y < H && x >= 0 && x < W {
                self.board[(y * W + x) as usize] = self.cur.kind + 1;
            }
        }
        self.moves += 1;
        let cleared = self.clear_lines();
        if cleared > 0 {
            let base = [0, 100, 300, 500, 800][cleared as usize];
            self.score += base * self.speed_level() as u64;
            self.lines += cleared;
        }
        self.best = self.best.max(self.score);
        self.spawn_next();
    }

    /// Remove full rows. Returns how many.
    fn clear_lines(&mut self) -> u32 {
        let w = W as usize;
        let rows: Vec<&[u8]> = self.board.chunks(w).filter(|r| r.iter().any(|&c| c == 0)).collect();
        let cleared = H as u32 - rows.len() as u32;
        if cleared == 0 {
            return 0;
        }
        let mut next = vec![0u8; cleared as usize * w];
        next.extend(rows.into_iter().flatten());
        self.board = next;
        cleared
    }

    fn hard_drop(&mut self) {
        let g = self.ghost();
        self.score += 2 * (g.y - self.cur.y) as u64;
        self.cur = g;
        self.lock();
    }

    fn hold(&mut self) -> bool {
        if self.over || self.hold_used {
            return false;
        }
        let kind = self.cur.kind;
        match self.hold.replace(kind) {
            Some(old) => {
                self.cur = Piece::spawn(old);
                self.acc = 0;
                self.lock_acc = 0;
                self.resets = 0;
                if !self.fits(&self.cur) {
                    self.end();
                }
            }
            None => self.spawn_next(),
        }
        self.hold_used = true;
        true
    }

    fn restart(&mut self) {
        let seed = self.rng.next_u64();
        *self = Blocks::fresh(self.level, seed, self.best);
    }
}

fn short(n: u64) -> String {
    if n >= 1000 { format!("{:.1}k", n as f64 / 1000.0) } else { n.to_string() }
}

impl Game for Blocks {
    fn key(&mut self, k: GameKey) -> bool {
        if self.over {
            if matches!(k, GameKey::Enter | GameKey::Space) {
                self.restart();
                return true;
            }
            return false;
        }
        match k {
            GameKey::Left | GameKey::Char('a') => self.try_move(-1, 0),
            GameKey::Right | GameKey::Char('d') => self.try_move(1, 0),
            GameKey::Down | GameKey::Char('s') => {
                let ok = self.try_move(0, 1);
                if ok {
                    self.score += 1;
                    self.acc = 0;
                }
                ok
            }
            GameKey::Up | GameKey::Char('x') | GameKey::Char('w') => self.rotate(true),
            GameKey::Char('z') => self.rotate(false),
            GameKey::Space => {
                self.hard_drop();
                true
            }
            GameKey::Char('c') | GameKey::Tab => self.hold(),
            _ => false,
        }
    }

    fn tick(&mut self, dt_ms: u32) -> bool {
        if self.over {
            return false;
        }
        let g = self.gravity_ms();
        self.acc = self.acc.saturating_add(dt_ms);
        let mut changed = false;
        while self.acc >= g {
            if !self.try_move(0, 1) {
                self.acc = g; // grounded: keep the gravity timer full, lock delay runs below
                break;
            }
            self.acc -= g;
            changed = true;
        }
        if self.grounded() {
            self.lock_acc = self.lock_acc.saturating_add(dt_ms);
            if self.lock_acc >= LOCK_MS {
                self.lock();
                return true;
            }
        } else {
            self.lock_acc = 0;
        }
        changed
    }

    fn draw(&self, buf: &mut Buffer, area: Rect) {
        view::draw(self, buf, area);
    }

    fn status(&self) -> String {
        if self.best == 0 { "–".to_string() } else { format!("best {}", short(self.best)) }
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        vec![
            ("←→", "move"),
            ("↑ x / z", "rotate"),
            ("↓", "soft drop"),
            ("space", "hard drop"),
            ("c", "hold"),
        ]
    }

    fn save(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }

    fn level(&self) -> Level {
        self.level
    }

    /// Applies from the next game; the running game keeps its speed curve.
    fn set_level(&mut self, l: Level) {
        self.level = l;
    }

    fn outcome(&self) -> Option<Outcome> {
        self.over.then_some(Outcome::Score(self.score))
    }

    fn realtime(&self) -> bool {
        true
    }

    fn moves(&self) -> u32 {
        self.moves
    }

    fn facts(&self) -> Vec<(String, String)> {
        vec![
            ("score".to_string(), self.score.to_string()),
            ("lines".to_string(), self.lines.to_string()),
            ("level".to_string(), self.speed_level().to_string()),
            ("speed".to_string(), format!("{} ms/row", self.gravity_ms())),
        ]
    }
}
