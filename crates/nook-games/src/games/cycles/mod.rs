//! Light cycles: you against 1-3 bots in an arena. Trails stay, any crash loses the round.
//! Real-time: `tick` accumulates milliseconds and runs whole steps, like Snake.

mod bot;
mod view;

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

use crate::game::{Game, GameKey, Level, Meta, Outcome};
use crate::rng::Rng;

pub(crate) const W: i32 = 36;
pub(crate) const H: i32 = 18;

pub fn meta() -> Meta {
    Meta { id: "cycles", name: "Light cycles", mode: "you vs 1-3 bots", new, load }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(Cycles::fresh(level, seed, 1, 0, 0))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let g: Cycles = serde_json::from_value(v.clone()).ok()?;
    g.valid().then(|| Box::new(g) as Box<dyn Game>)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Dir {
    Up,
    Down,
    Left,
    Right,
}

impl Dir {
    pub(crate) const ALL: [Dir; 4] = [Dir::Up, Dir::Right, Dir::Down, Dir::Left];

    pub(crate) fn delta(self) -> (i32, i32) {
        match self {
            Dir::Up => (0, -1),
            Dir::Down => (0, 1),
            Dir::Left => (-1, 0),
            Dir::Right => (1, 0),
        }
    }

    pub(crate) fn opposite(self) -> Dir {
        match self {
            Dir::Up => Dir::Down,
            Dir::Down => Dir::Up,
            Dir::Left => Dir::Right,
            Dir::Right => Dir::Left,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Cyc {
    pub x: i32,
    pub y: i32,
    pub dir: Dir,
    pub alive: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Cycles {
    pub w: i32,
    pub h: i32,
    /// 0 empty, otherwise cycle index + 1 (the trail of that cycle).
    pub grid: Vec<u8>,
    /// Index 0 is you.
    pub cyc: Vec<Cyc>,
    /// Turns waiting for the next steps (max 2).
    pub queue: Vec<Dir>,
    pub level: Level,
    pub acc: u32,
    pub round: u32,
    pub wins: u32,
    pub losses: u32,
    pub result: Option<Outcome>,
    pub moves: u32,
    pub rng: Rng,
}

fn bots_for(level: Level) -> usize {
    match level {
        Level::Easy => 1,
        Level::Normal => 2,
        Level::Hard => 3,
    }
}

impl Cycles {
    pub(crate) fn fresh(level: Level, seed: u64, round: u32, wins: u32, losses: u32) -> Cycles {
        let (w, h) = (W, H);
        let starts = [
            (3, h / 2, Dir::Right),
            (w - 4, h / 2, Dir::Left),
            (w / 2, 2, Dir::Down),
            (w / 2, h - 3, Dir::Up),
        ];
        let n = 1 + bots_for(level);
        let mut g = Cycles {
            w,
            h,
            grid: vec![0; (w * h) as usize],
            cyc: Vec::new(),
            queue: Vec::new(),
            level,
            acc: 0,
            round,
            wins,
            losses,
            result: None,
            moves: 0,
            rng: Rng::new(seed),
        };
        for (i, &(x, y, dir)) in starts.iter().take(n).enumerate() {
            g.cyc.push(Cyc { x, y, dir, alive: true });
            g.grid[(y * w + x) as usize] = i as u8 + 1;
        }
        g
    }

    fn valid(&self) -> bool {
        let inside = |c: &Cyc| c.x >= 0 && c.y >= 0 && c.x < self.w && c.y < self.h;
        (6..=100).contains(&self.w)
            && (6..=100).contains(&self.h)
            && self.grid.len() == (self.w * self.h) as usize
            && (2..=4).contains(&self.cyc.len())
            && self.cyc.iter().all(inside)
            && self.grid.iter().all(|&v| (v as usize) <= self.cyc.len())
            && self.queue.len() <= 2
    }

    pub(crate) fn idx(&self, x: i32, y: i32) -> usize {
        (y * self.w + x) as usize
    }

    pub(crate) fn free(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.w && y < self.h && self.grid[self.idx(x, y)] == 0
    }

    /// Milliseconds per step, by level.
    pub(crate) fn step_ms(&self) -> u32 {
        match self.level {
            Level::Easy => 130,
            Level::Normal => 100,
            Level::Hard => 80,
        }
    }

    /// One simultaneous move of every living cycle.
    pub(crate) fn step(&mut self) {
        if self.result.is_some() {
            return;
        }
        if !self.queue.is_empty() {
            let d = self.queue.remove(0);
            if d != self.cyc[0].dir.opposite() {
                self.cyc[0].dir = d;
            }
        }
        let mut rng = self.rng.clone();
        for i in 1..self.cyc.len() {
            if self.cyc[i].alive {
                self.cyc[i].dir = bot::choose(self, i, &mut rng);
            }
        }
        self.rng = rng;
        let next: Vec<(i32, i32)> = self
            .cyc
            .iter()
            .map(|c| {
                let (dx, dy) = c.dir.delta();
                (c.x + dx, c.y + dy)
            })
            .collect();
        let mut crashed = vec![false; self.cyc.len()];
        for i in 0..self.cyc.len() {
            if !self.cyc[i].alive {
                continue;
            }
            let (x, y) = next[i];
            crashed[i] = !self.free(x, y)
                || (0..self.cyc.len()).any(|j| j != i && self.cyc[j].alive && next[j] == (x, y));
        }
        for i in 0..self.cyc.len() {
            if !self.cyc[i].alive {
                continue;
            }
            if crashed[i] {
                self.cyc[i].alive = false;
            } else {
                let (x, y) = next[i];
                self.cyc[i].x = x;
                self.cyc[i].y = y;
                let at = self.idx(x, y);
                self.grid[at] = i as u8 + 1;
            }
        }
        self.moves += 1;
        self.check_end();
    }

    pub(crate) fn check_end(&mut self) {
        let you = self.cyc[0].alive;
        let bots = self.cyc.iter().skip(1).filter(|c| c.alive).count();
        if you && bots == 0 {
            self.result = Some(Outcome::Won);
            self.wins += 1;
        } else if !you {
            self.result = Some(if bots == 0 { Outcome::Draw } else { Outcome::Lost });
            self.losses += 1;
        }
    }

    fn next_round(&mut self) {
        let seed = self.rng.next_u64();
        *self = Cycles::fresh(self.level, seed, self.round + 1, self.wins, self.losses);
    }
}

impl Game for Cycles {
    fn key(&mut self, k: GameKey) -> bool {
        let d = match k {
            GameKey::Up | GameKey::Char('w') => Dir::Up,
            GameKey::Down | GameKey::Char('s') => Dir::Down,
            GameKey::Left | GameKey::Char('a') => Dir::Left,
            GameKey::Right | GameKey::Char('d') => Dir::Right,
            GameKey::Enter | GameKey::Space if self.result.is_some() => {
                self.next_round();
                return true;
            }
            _ => return false,
        };
        let last = self.queue.last().copied().unwrap_or(self.cyc[0].dir);
        if self.result.is_some() || d == last || d == last.opposite() || self.queue.len() >= 2 {
            return false;
        }
        self.queue.push(d);
        true
    }

    fn tick(&mut self, dt_ms: u32) -> bool {
        if self.result.is_some() {
            return false;
        }
        self.acc = self.acc.saturating_add(dt_ms);
        let mut changed = false;
        while self.result.is_none() && self.acc >= self.step_ms() {
            self.acc -= self.step_ms();
            self.step();
            changed = true;
        }
        changed
    }

    fn draw(&self, buf: &mut ratatui::buffer::Buffer, area: ratatui::layout::Rect) {
        view::draw(self, buf, area);
    }

    fn status(&self) -> String {
        if self.result.is_none() {
            format!("◐ round {}", self.round)
        } else {
            format!("{} won · {} lost", self.wins, self.losses)
        }
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        vec![("↑↓←→", "steer"), ("wasd", "steer"), ("enter", "next round")]
    }

    fn save(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }

    fn level(&self) -> Level {
        self.level
    }

    /// Applies from the next round (bot count and speed are fixed for a round).
    fn set_level(&mut self, l: Level) {
        self.level = l;
    }

    fn outcome(&self) -> Option<Outcome> {
        self.result
    }

    fn realtime(&self) -> bool {
        true
    }

    fn moves(&self) -> u32 {
        self.moves
    }

    fn facts(&self) -> Vec<(String, String)> {
        let alive = self.cyc.iter().filter(|c| c.alive).count();
        vec![
            ("round".to_string(), self.round.to_string()),
            ("record".to_string(), format!("{} · {}", self.wins, self.losses)),
            ("riders".to_string(), format!("{alive} of {} alive", self.cyc.len())),
            ("speed".to_string(), format!("{} ms/step", self.step_ms())),
        ]
    }
}
