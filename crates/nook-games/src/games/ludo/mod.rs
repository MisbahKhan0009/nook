//! Ludo: you (green) against three bots (amber, red, blue). Standard rules: six to leave the
//! yard, safe squares, capture sends a token home, home column, exact roll to finish.
//! Layout: `rules` (state transitions), `bot` (move choice), `view` (drawing).

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde::{Deserialize, Serialize};

use crate::game::{Game, GameKey, Level, Meta, Outcome};
use crate::rng::Rng;

mod bot;
mod rules;
#[cfg(test)]
mod tests;
mod view;

/// Time a bot waits before each of its two steps (roll, then move).
const BOT_DELAY_MS: u32 = 500;
const LOG_MAX: usize = 6;

pub fn meta() -> Meta {
    Meta { id: "ludo", name: "Ludo", mode: "you vs 3 bots", new, load }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(Ludo::fresh(level, seed))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let g: Ludo = serde_json::from_value(v.clone()).ok()?;
    g.valid().then(|| Box::new(g) as Box<dyn Game>)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Phase {
    Roll,
    Pick,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct LogEntry {
    p: u8,
    text: String,
}

/// `tokens[player][token]`: -1 in the yard, 0..=50 on the player's own path round the ring,
/// 51..=55 in the home column, 56 home. Player 0 is the human.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Ludo {
    tokens: [[i8; 4]; 4],
    turn: u8,
    phase: Phase,
    die: u8,
    sixes: u8,
    winner: Option<u8>,
    moves: u32,
    acc: u32,
    log: Vec<LogEntry>,
    level: Level,
    rng: Rng,
}

impl Ludo {
    fn fresh(level: Level, seed: u64) -> Ludo {
        Ludo {
            tokens: [[-1; 4]; 4],
            turn: 0,
            phase: Phase::Roll,
            die: 0,
            sixes: 0,
            winner: None,
            moves: 0,
            acc: 0,
            log: Vec::new(),
            level,
            rng: Rng::new(seed),
        }
    }

    fn valid(&self) -> bool {
        let tokens_ok = self.tokens.iter().flatten().all(|t| (-1..=rules::HOME).contains(t));
        let winner_ok = match self.winner {
            Some(w) => w < 4 && self.tokens[w as usize].iter().all(|&t| t == rules::HOME),
            None => self.tokens.iter().all(|r| r.iter().any(|&t| t != rules::HOME)),
        };
        tokens_ok
            && winner_ok
            && self.turn < 4
            && self.die <= 6
            && self.sixes <= 2
            && self.log.len() <= LOG_MAX
            && self.log.iter().all(|l| l.p < 4)
            && (self.phase == Phase::Roll
                || (self.die >= 1 && !self.legal(self.turn as usize, self.die).is_empty()))
    }

    fn home_counts(&self) -> [usize; 4] {
        let mut c = [0; 4];
        for (p, row) in self.tokens.iter().enumerate() {
            c[p] = row.iter().filter(|&&t| t == rules::HOME).count();
        }
        c
    }

    /// Human move options right now (empty unless it is the human's pick).
    fn human_options(&self) -> Vec<usize> {
        if self.winner.is_none() && self.turn == 0 && self.phase == Phase::Pick {
            self.legal(0, self.die)
        } else {
            Vec::new()
        }
    }
}

impl Game for Ludo {
    fn key(&mut self, k: GameKey) -> bool {
        if self.winner.is_some() || self.turn != 0 {
            return false;
        }
        match (k, self.phase) {
            (GameKey::Space | GameKey::Enter, Phase::Roll) => {
                self.roll();
                true
            }
            (GameKey::Space | GameKey::Enter, Phase::Pick) => {
                let opts = self.legal(0, self.die);
                opts.first().is_some_and(|&t| self.choose(t))
            }
            (GameKey::Digit(n @ 1..=4), Phase::Pick) => self.choose(n as usize - 1),
            _ => false,
        }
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
        self.bot_step();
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
        vec![("space", "roll"), ("1-4", "token")]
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
        let h = self.home_counts();
        let yard = self.tokens[0].iter().filter(|&&t| t < 0).count();
        vec![
            ("home".to_string(), format!("{} · {} · {} · {}", h[0], h[1], h[2], h[3])),
            ("your yard".to_string(), yard.to_string()),
            ("turn".to_string(), rules::NAMES[self.turn as usize].to_string()),
        ]
    }
}
