//! Territory (Paper.io-style): you and 3 bots each own a block. Step outside it to draw a trail,
//! come back to close the loop and take everything it encloses. Touching a trail kills its owner,
//! your own included; the walls kill too. Win at the target share of the map or when every bot
//! is out. Real-time: `tick` accumulates milliseconds and runs whole steps.

mod bot;
mod rules;
mod view;

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

use crate::game::{Game, GameKey, Level, Meta, Outcome};
use crate::games::cycles::Dir;
use crate::rng::Rng;

pub(crate) const W: i32 = 34;
pub(crate) const H: i32 = 20;

pub fn meta() -> Meta {
    Meta { id: "territory", name: "Territory", mode: "you vs 3 bots", new, load }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(Territory::fresh(level, seed, 0, 0))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let g: Territory = serde_json::from_value(v.clone()).ok()?;
    g.valid().then(|| Box::new(g) as Box<dyn Game>)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Pl {
    pub x: i32,
    pub y: i32,
    pub dir: Dir,
    pub alive: bool,
    /// True while outside its own territory (drawing a trail).
    pub out: bool,
    /// Bot loop planning: steps left in the current leg, legs walked, legs before going home.
    pub leg: u32,
    pub legs: u32,
    pub max_legs: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Territory {
    pub w: i32,
    pub h: i32,
    /// 0 unowned, otherwise player index + 1.
    pub owner: Vec<u8>,
    /// 0 none, otherwise the index + 1 of the player whose trail this is.
    pub trail: Vec<u8>,
    /// Index 0 is you.
    pub pl: Vec<Pl>,
    pub queue: Vec<Dir>,
    pub level: Level,
    pub acc: u32,
    pub moves: u32,
    pub kills: u32,
    /// Best share of the map you have held, in percent.
    pub best: u32,
    pub wins: u32,
    pub result: Option<Outcome>,
    pub rng: Rng,
}

impl Territory {
    pub(crate) fn fresh(level: Level, seed: u64, best: u32, wins: u32) -> Territory {
        let (w, h) = (W, H);
        let starts = [
            (4, 4, Dir::Right),
            (w - 5, h - 5, Dir::Left),
            (w - 5, 4, Dir::Left),
            (4, h - 5, Dir::Right),
        ];
        let mut g = Territory {
            w,
            h,
            owner: vec![0; (w * h) as usize],
            trail: vec![0; (w * h) as usize],
            pl: Vec::new(),
            queue: Vec::new(),
            level,
            acc: 0,
            moves: 0,
            kills: 0,
            best,
            wins,
            result: None,
            rng: Rng::new(seed),
        };
        let max_legs = match level {
            Level::Easy => 2,
            Level::Normal => 3,
            Level::Hard => 4,
        };
        for (i, &(x, y, dir)) in starts.iter().enumerate() {
            g.pl.push(Pl { x, y, dir, alive: true, out: false, leg: 0, legs: 0, max_legs });
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let at = g.idx(x + dx, y + dy);
                    g.owner[at] = i as u8 + 1;
                }
            }
        }
        g
    }

    fn valid(&self) -> bool {
        let n = (self.w * self.h) as usize;
        (6..=100).contains(&self.w)
            && (6..=100).contains(&self.h)
            && self.owner.len() == n
            && self.trail.len() == n
            && self.pl.len() == 4
            && self.pl.iter().all(|p| p.x >= 0 && p.y >= 0 && p.x < self.w && p.y < self.h)
            && self.owner.iter().chain(self.trail.iter()).all(|&v| v <= 4)
            && self.queue.len() <= 2
    }

    pub(crate) fn idx(&self, x: i32, y: i32) -> usize {
        (y * self.w + x) as usize
    }

    pub(crate) fn inside(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.w && y < self.h
    }

    /// Milliseconds per step (everybody moves one cell per step).
    pub(crate) fn step_ms(&self) -> u32 {
        match self.level {
            Level::Easy => 220,
            Level::Normal => 170,
            Level::Hard => 130,
        }
    }

    /// Share of the map owned by player `i`, in percent.
    pub(crate) fn share(&self, i: usize) -> u32 {
        let mine = self.owner.iter().filter(|&&o| o as usize == i + 1).count();
        (mine * 100 / self.owner.len()) as u32
    }

    /// Share you must reach to win.
    pub(crate) fn target(&self) -> u32 {
        match self.level {
            Level::Easy => 30,
            Level::Normal => 40,
            Level::Hard => 50,
        }
    }

    fn restart(&mut self) {
        let seed = self.rng.next_u64();
        *self = Territory::fresh(self.level, seed, self.best, self.wins);
    }
}

impl Game for Territory {
    fn key(&mut self, k: GameKey) -> bool {
        let d = match k {
            GameKey::Up | GameKey::Char('w') => Dir::Up,
            GameKey::Down | GameKey::Char('s') => Dir::Down,
            GameKey::Left | GameKey::Char('a') => Dir::Left,
            GameKey::Right | GameKey::Char('d') => Dir::Right,
            GameKey::Enter | GameKey::Space if self.result.is_some() => {
                self.restart();
                return true;
            }
            _ => return false,
        };
        let last = self.queue.last().copied().unwrap_or(self.pl[0].dir);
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
            format!("◐ {}%", self.share(0))
        } else if self.best == 0 {
            "–".to_string()
        } else {
            format!("best {}%", self.best)
        }
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        vec![("↑↓←→", "steer"), ("wasd", "steer"), ("enter", "new game when over")]
    }

    fn save(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }

    fn level(&self) -> Level {
        self.level
    }

    /// Applies from the next game (speed and target are fixed for a running game).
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
        let bots: Vec<String> = (1..self.pl.len())
            .map(|i| if self.pl[i].alive { format!("{}%", self.share(i)) } else { "out".to_string() })
            .collect();
        vec![
            ("you".to_string(), format!("{}% of {}%", self.share(0), self.target())),
            ("bots".to_string(), bots.join(" · ")),
            ("kills".to_string(), self.kills.to_string()),
            ("best".to_string(), format!("{}%", self.best)),
        ]
    }
}
