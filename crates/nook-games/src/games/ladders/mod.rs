//! Snakes and Ladders on the fixed classic 10×10 board: you (green) against three bots.
//! Dice only: nobody makes a choice, so the bot level changes nothing. Exact roll to reach 100.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde::{Deserialize, Serialize};

use crate::game::{Game, GameKey, Level, Meta, Outcome};
use crate::rng::Rng;

#[cfg(test)]
mod tests;
mod view;

const GOAL: u8 = 100;
/// Time a bot waits before each roll.
const BOT_DELAY_MS: u32 = 500;
const LOG_MAX: usize = 5;
const PLAYERS: usize = 4;
pub const NAMES: [&str; 4] = ["you", "amber", "red", "blue"];

/// `(from, to)`: ladders go up.
pub const LADDERS: [(u8, u8); 9] =
    [(1, 38), (4, 14), (9, 31), (21, 42), (28, 84), (36, 44), (51, 67), (71, 91), (80, 100)];
/// `(from, to)`: snakes go down.
pub const SNAKES: [(u8, u8); 10] = [
    (16, 6),
    (47, 26),
    (49, 11),
    (56, 53),
    (62, 19),
    (64, 60),
    (87, 24),
    (93, 73),
    (95, 75),
    (98, 78),
];

pub fn meta() -> Meta {
    Meta { id: "ladders", name: "Snakes & Ladders", mode: "you vs 3 bots", new, load }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(Ladders::fresh(level, seed, PLAYERS))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let g: Ladders = serde_json::from_value(v.clone()).ok()?;
    g.valid().then(|| Box::new(g) as Box<dyn Game>)
}

/// Where a square sends you: the far end of a ladder or snake, or the square itself.
pub fn jump(square: u8) -> u8 {
    LADDERS.iter().chain(SNAKES.iter()).find(|j| j.0 == square).map_or(square, |j| j.1)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct LogEntry {
    p: u8,
    text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Ladders {
    /// Square of each player, 0 = not on the board yet.
    pos: Vec<u8>,
    turn: u8,
    /// Last roll (0 before the first one).
    die: u8,
    winner: Option<u8>,
    moves: u32,
    acc: u32,
    log: Vec<LogEntry>,
    level: Level,
    rng: Rng,
}

impl Ladders {
    fn fresh(level: Level, seed: u64, players: usize) -> Ladders {
        Ladders {
            pos: vec![0; players],
            turn: 0,
            die: 0,
            winner: None,
            moves: 0,
            acc: 0,
            log: Vec::new(),
            level,
            rng: Rng::new(seed),
        }
    }

    fn valid(&self) -> bool {
        let n = self.pos.len();
        (2..=PLAYERS).contains(&n)
            && self.pos.iter().all(|&p| p <= GOAL)
            && (self.turn as usize) < n
            && self.die <= 6
            && self.log.len() <= LOG_MAX
            && self.log.iter().all(|l| (l.p as usize) < n)
            && match self.winner {
                Some(w) => (w as usize) < n && self.pos[w as usize] == GOAL,
                None => self.pos.iter().all(|&p| p < GOAL),
            }
    }

    fn say(&mut self, p: usize, text: String) {
        self.log.push(LogEntry { p: p as u8, text });
        if self.log.len() > LOG_MAX {
            self.log.remove(0);
        }
    }

    /// The player on turn rolls and moves.
    fn roll(&mut self) {
        if self.winner.is_some() {
            return;
        }
        let p = self.turn as usize;
        let d = self.rng.range(1, 7) as u8;
        self.die = d;
        self.moves += 1;
        let from = self.pos[p];
        let to = from + d;
        if to > GOAL {
            self.say(p, format!("rolled {d}, needs an exact roll"));
        } else {
            let end = jump(to);
            self.pos[p] = end;
            let text = match end.cmp(&to) {
                std::cmp::Ordering::Greater => format!("rolled {d}, climbed {to} → {end}"),
                std::cmp::Ordering::Less => format!("rolled {d}, slid {to} → {end}"),
                std::cmp::Ordering::Equal => format!("rolled {d} → {end}"),
            };
            self.say(p, text);
            if end == GOAL {
                self.winner = Some(p as u8);
                return;
            }
        }
        self.turn = ((p + 1) % self.pos.len()) as u8;
        self.acc = 0;
    }
}

impl Game for Ladders {
    fn key(&mut self, k: GameKey) -> bool {
        if self.winner.is_some() || self.turn != 0 || !matches!(k, GameKey::Space | GameKey::Enter)
        {
            return false;
        }
        self.roll();
        true
    }

    fn tick(&mut self, dt_ms: u32) -> bool {
        if self.winner.is_some() || self.turn == 0 {
            return false;
        }
        self.acc = self.acc.saturating_add(dt_ms);
        if self.acc < BOT_DELAY_MS {
            return false;
        }
        self.acc = 0;
        self.roll();
        true
    }

    fn draw(&self, buf: &mut Buffer, area: Rect) {
        self.render(buf, area);
    }

    fn status(&self) -> String {
        match (self.winner, self.moves) {
            (Some(0), _) => "won".to_string(),
            (Some(_), _) => "lost".to_string(),
            (None, 0) => "–".to_string(),
            (None, n) => format!("◐ move {n}"),
        }
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        vec![("space", "roll")]
    }

    fn save(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }

    fn level(&self) -> Level {
        self.level
    }

    fn set_level(&mut self, l: Level) {
        self.level = l;
    }

    fn outcome(&self) -> Option<Outcome> {
        self.winner.map(|w| if w == 0 { Outcome::Won } else { Outcome::Lost })
    }

    fn realtime(&self) -> bool {
        false
    }

    fn moves(&self) -> u32 {
        self.moves
    }

    fn facts(&self) -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = self
            .pos
            .iter()
            .enumerate()
            .map(|(p, &sq)| {
                (NAMES[p].to_string(), if sq == 0 { "start".to_string() } else { sq.to_string() })
            })
            .collect();
        v.push(("rolls".to_string(), self.moves.to_string()));
        v
    }
}
