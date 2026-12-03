//! Go 9x9: you are black (first), the bot is white with komi 6.5. Captures, simple ko, no
//! suicide, pass with `x`; two passes in a row end the game and area scoring decides.
//! Dead stones are not detected: every stone left on the board counts as alive, so capture
//! dead stones before passing. The bot thinks on a background `Thinker` polled from `tick`.

mod bot;
mod rules;
#[cfg(test)]
mod tests;
mod view;

use std::sync::atomic::AtomicBool;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde::{Deserialize, Serialize};

use crate::game::{Game, GameKey, Level, Meta, Outcome};
use crate::rng::Rng;
use crate::thinker::Thinker;
use rules::{CELLS, N, Position};

pub fn meta() -> Meta {
    Meta {
        id: "go",
        name: "Go 9×9",
        mode: "you vs bot",
        new,
        load,
    }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(Go::fresh(level, seed))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let g: Go = serde_json::from_value(v.clone()).ok()?;
    g.valid().then(|| Box::new(g) as Box<dyn Game>)
}

#[derive(Serialize, Deserialize)]
struct Go {
    /// Row-major (`y * 9 + x`); 0 empty, 1 black (you), 2 white (bot).
    cells: Vec<u8>,
    /// The point the next player may not play (simple ko).
    ko: Option<usize>,
    /// Stones captured by black (you) and by white (bot).
    caps: [u32; 2],
    /// Colour to move: 1 = you, 2 = bot.
    turn: u8,
    /// Passes in a row (2 ends the game).
    passes: u8,
    cx: usize,
    cy: usize,
    /// The last stone placed (None after a pass or at the start).
    last: Option<usize>,
    /// Short message for the last event, e.g. "bot passed".
    note: String,
    /// Final score margin doubled (positive: you win); `Some` once the game is over.
    final2: Option<i32>,
    moves: u32,
    level: Level,
    rng: Rng,
    /// The bot's search in flight; never saved, restarted from `tick` after a load.
    #[serde(skip)]
    thinker: Option<Thinker<Option<usize>>>,
}

impl Go {
    fn fresh(level: Level, seed: u64) -> Go {
        Go {
            cells: vec![0; CELLS],
            ko: None,
            caps: [0; 2],
            turn: 1,
            passes: 0,
            cx: N / 2,
            cy: N / 2,
            last: None,
            note: String::new(),
            final2: None,
            moves: 0,
            level,
            rng: Rng::new(seed),
            thinker: None,
        }
    }

    fn valid(&self) -> bool {
        self.cells.len() == CELLS
            && self.cells.iter().all(|&v| v <= 2)
            && (1..=2).contains(&self.turn)
            && self.passes <= 2
            && self.cx < N
            && self.cy < N
            && self.ko.is_none_or(|i| i < CELLS && self.cells[i] == 0)
            && self.last.is_none_or(|i| i < CELLS)
    }

    fn position(&self) -> Position {
        let mut c = [0u8; CELLS];
        c.copy_from_slice(&self.cells);
        Position {
            c,
            ko: self.ko,
            caps: self.caps,
        }
    }

    fn store(&mut self, p: &Position) {
        self.cells = p.c.to_vec();
        self.ko = p.ko;
        self.caps = p.caps;
    }

    fn over(&self) -> bool {
        self.final2.is_some()
    }

    fn who(&self) -> &'static str {
        if self.turn == 1 { "you" } else { "bot" }
    }

    /// Place a stone for the side to move.
    fn place(&mut self, i: usize) -> Result<(), rules::Illegal> {
        let mut p = self.position();
        let captured = p.play(i, self.turn)?;
        self.store(&p);
        self.last = Some(i);
        self.passes = 0;
        self.moves += 1;
        self.note = match captured {
            0 => String::new(),
            n => format!("{} captured {n}", self.who()),
        };
        self.turn = 3 - self.turn;
        Ok(())
    }

    /// Pass for the side to move; two passes end the game.
    fn pass(&mut self) {
        let mut p = self.position();
        p.pass();
        self.store(&p);
        self.last = None;
        self.passes += 1;
        self.moves += 1;
        self.note = format!("{} passed", self.who());
        if self.passes >= 2 {
            self.final2 = Some(p.margin2());
        }
        self.turn = 3 - self.turn;
    }

    fn restart(&mut self) {
        let seed = self.rng.next_u64();
        *self = Go::fresh(self.level, seed);
    }

    fn start_thinking(&mut self) {
        let pos = self.position();
        let opp_passed = self.passes >= 1;
        let ms = bot::cap_ms(self.level);
        let seed = self.rng.next_u64();
        self.thinker = Some(Thinker::spawn(move |cancel: &AtomicBool| {
            bot::think(&pos, 2, opp_passed, ms, u32::MAX, cancel, seed)
        }));
    }
}

impl Game for Go {
    fn key(&mut self, k: GameKey) -> bool {
        match k {
            GameKey::Left if self.cx > 0 => self.cx -= 1,
            GameKey::Right if self.cx + 1 < N => self.cx += 1,
            GameKey::Up if self.cy > 0 => self.cy -= 1,
            GameKey::Down if self.cy + 1 < N => self.cy += 1,
            GameKey::Enter | GameKey::Space => {
                if self.over() {
                    self.restart();
                    return true;
                }
                if self.turn != 1 {
                    return false;
                }
                if let Err(e) = self.place(self.cy * N + self.cx) {
                    self.note = e.text().to_string();
                }
                return true;
            }
            GameKey::Char('x') if !self.over() && self.turn == 1 => self.pass(),
            _ => return false,
        }
        true
    }

    fn tick(&mut self, _dt_ms: u32) -> bool {
        if self.over() || self.turn != 2 {
            return false;
        }
        let Some(t) = self.thinker.as_mut() else {
            self.start_thinking();
            return false;
        };
        let Some(choice) = t.try_take() else {
            if !t.pending() {
                self.thinker = None; // the search thread died: start over next tick
            }
            return false;
        };
        self.thinker = None;
        match choice {
            Some(i) if self.place(i).is_ok() => {}
            _ => self.pass(),
        }
        true
    }

    fn draw(&self, buf: &mut Buffer, area: Rect) {
        view::draw(self, buf, area);
    }

    fn status(&self) -> String {
        match (self.final2, self.moves) {
            (Some(m), _) if m > 0 => "won".to_string(),
            (Some(_), _) => "lost".to_string(),
            (None, 0) => "–".to_string(),
            (None, n) => format!("◐ move {n}"),
        }
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        vec![
            ("↑↓←→", "move cursor"),
            ("enter", "place stone"),
            ("x", "pass"),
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
        self.final2
            .map(|m| if m > 0 { Outcome::Won } else { Outcome::Lost })
    }

    fn realtime(&self) -> bool {
        false
    }

    fn moves(&self) -> u32 {
        self.moves
    }

    fn facts(&self) -> Vec<(String, String)> {
        let last = match (self.last, self.moves) {
            (Some(i), _) => format!("{}{}", (b'a' + (i % N) as u8) as char, N - i / N),
            (None, 0) => "–".to_string(),
            (None, _) => "pass".to_string(),
        };
        let (b, w) = self.position().area();
        let turn = match self.final2 {
            Some(_) => "over",
            None => self.who(),
        };
        vec![
            ("turn".to_string(), turn.to_string()),
            (
                "captures".to_string(),
                format!("you {} · bot {}", self.caps[0], self.caps[1]),
            ),
            ("komi".to_string(), "6.5 to bot".to_string()),
            ("area est".to_string(), format!("you {b} · bot {w}+6.5")),
            ("last move".to_string(), last),
        ]
    }
}
