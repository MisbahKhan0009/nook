//! Mancala (Kalah): 6 pits a side, 4 seeds each. Last seed in your store gives an extra turn;
//! last seed in an empty pit of yours captures the opposite pit. When a side is empty the
//! other side keeps its remaining seeds; most seeds in the store wins.

mod bot;
mod rules;
#[cfg(test)]
mod tests;
mod view;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde::{Deserialize, Serialize};

use crate::game::{Game, GameKey, Level, Meta, Outcome};
use crate::rng::Rng;
use rules::{Board, PITS, store};

/// Pause before each bot move so it can be followed.
const BOT_DELAY_MS: u32 = 600;

pub fn meta() -> Meta {
    Meta {
        id: "mancala",
        name: "Mancala",
        mode: "you vs bot",
        new,
        load,
    }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(Mancala::fresh(level, seed))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let g: Mancala = serde_json::from_value(v.clone()).ok()?;
    g.valid().then(|| Box::new(g) as Box<dyn Game>)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Mancala {
    /// See `rules`: your pits 0-5, your store 6, bot pits 7-12, bot store 13.
    pits: Vec<u8>,
    /// 0 = you, 1 = bot.
    turn: usize,
    /// Selected pit of yours, 0..=5.
    cursor: usize,
    /// None while playing; 1 you, 2 bot, 3 draw.
    result: Option<u8>,
    /// Where the last seed landed.
    last: Option<usize>,
    /// What the last move did, e.g. "you captured 5".
    note: String,
    moves: u32,
    wait: u32,
    level: Level,
    rng: Rng,
}

impl Mancala {
    fn fresh(level: Level, seed: u64) -> Mancala {
        Mancala {
            pits: Board::new().p.to_vec(),
            turn: 0,
            cursor: 2,
            result: None,
            last: None,
            note: String::new(),
            moves: 0,
            wait: 0,
            level,
            rng: Rng::new(seed),
        }
    }

    fn valid(&self) -> bool {
        Board::from_slice(&self.pits).is_some()
            && self.turn < 2
            && self.cursor < PITS
            && self.result.is_none_or(|r| (1..=3).contains(&r))
            && self.last.is_none_or(|i| i < 14)
    }

    fn board(&self) -> Board {
        Board::from_slice(&self.pits).unwrap_or_else(Board::new)
    }

    /// Play pit `i` for the side to move. False if it is empty or the game is over.
    fn play(&mut self, i: usize) -> bool {
        if self.result.is_some() {
            return false;
        }
        let mut b = self.board();
        let side = self.turn;
        let Some(m) = b.play(side, i) else {
            return false;
        };
        self.pits = b.p.to_vec();
        self.last = Some(m.last);
        self.moves += 1;
        self.wait = 0;
        let who = if side == 0 { "you" } else { "bot" };
        self.note = if m.over {
            String::new()
        } else if m.captured > 0 {
            format!("{who} captured {}", m.captured - 1)
        } else if m.extra {
            format!("{who} go again")
        } else {
            String::new()
        };
        if m.over {
            let (a, c) = (b.p[store(0)], b.p[store(1)]);
            self.result = Some(if a > c {
                1
            } else if c > a {
                2
            } else {
                3
            });
        } else if !m.extra {
            self.turn = 1 - side;
        }
        true
    }

    fn restart(&mut self) {
        let seed = self.rng.next_u64();
        *self = Mancala::fresh(self.level, seed);
    }

    fn bot_move(&mut self) {
        let blunder = if self.level == Level::Easy { 0.3 } else { 0.0 };
        let b = self.board();
        let depth = bot::depth_for(self.level);
        if let Some(i) = bot::best_move(&b, depth, blunder, &mut self.rng) {
            self.play(i);
        }
    }
}

impl Game for Mancala {
    fn key(&mut self, k: GameKey) -> bool {
        match k {
            GameKey::Left if self.cursor > 0 => self.cursor -= 1,
            GameKey::Right if self.cursor + 1 < PITS => self.cursor += 1,
            GameKey::Digit(d @ 1..=6) if self.cursor != d as usize - 1 => {
                self.cursor = d as usize - 1
            }
            GameKey::Enter | GameKey::Space => {
                if self.result.is_some() {
                    self.restart();
                    return true;
                }
                return self.turn == 0 && self.play(self.cursor);
            }
            _ => return false,
        }
        true
    }

    fn tick(&mut self, dt_ms: u32) -> bool {
        if self.result.is_some() || self.turn != 1 {
            return false;
        }
        self.wait = self.wait.saturating_add(dt_ms);
        if self.wait < BOT_DELAY_MS {
            return false;
        }
        self.bot_move();
        true
    }

    fn draw(&self, buf: &mut Buffer, area: Rect) {
        view::draw(self, buf, area);
    }

    fn status(&self) -> String {
        match (self.result, self.moves) {
            (Some(1), _) => "won".to_string(),
            (Some(2), _) => "lost".to_string(),
            (Some(_), _) => "draw".to_string(),
            (None, 0) => "–".to_string(),
            (None, n) => format!("◐ move {n}"),
        }
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        vec![
            ("←→", "pit"),
            ("1-6", "pit"),
            ("enter", "sow (restart when over)"),
        ]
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
        self.result.map(|r| match r {
            1 => Outcome::Won,
            2 => Outcome::Lost,
            _ => Outcome::Draw,
        })
    }

    fn realtime(&self) -> bool {
        false
    }

    fn moves(&self) -> u32 {
        self.moves
    }

    fn facts(&self) -> Vec<(String, String)> {
        let b = self.board();
        let turn = match self.result {
            Some(_) => "over",
            None if self.turn == 0 => "you",
            None => "bot",
        };
        vec![
            ("turn".to_string(), turn.to_string()),
            (
                "store".to_string(),
                format!("you {} · bot {}", b.p[store(0)], b.p[store(1)]),
            ),
            (
                "on board".to_string(),
                format!("you {} · bot {}", b.seeds_on(0), b.seeds_on(1)),
            ),
            (
                "bot depth".to_string(),
                bot::depth_for(self.level).to_string(),
            ),
        ]
    }
}
