//! Gomoku: 15x15, you (1) against the bot (2), first to five in a row wins (six or more also
//! counts). You move first.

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
use rules::{Board, N, idx};

/// Pause before the bot places its stone, so the move is visible.
const BOT_DELAY_MS: u32 = 350;

pub fn meta() -> Meta {
    Meta {
        id: "gomoku",
        name: "Gomoku",
        mode: "you vs bot",
        new,
        load,
    }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(Gomoku::fresh(level, seed))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let g: Gomoku = serde_json::from_value(v.clone()).ok()?;
    g.valid().then(|| Box::new(g) as Box<dyn Game>)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Gomoku {
    /// Row-major (`y * 15 + x`); 0 empty, 1 you, 2 bot.
    cells: Vec<u8>,
    /// 1 = you, 2 = bot.
    turn: u8,
    cx: usize,
    cy: usize,
    /// None while playing; 1 or 2 = that player won; 3 = draw.
    result: Option<u8>,
    /// The winning line, for highlighting.
    line: Vec<usize>,
    last: Option<usize>,
    moves: u32,
    wait: u32,
    level: Level,
    rng: Rng,
}

impl Gomoku {
    fn fresh(level: Level, seed: u64) -> Gomoku {
        Gomoku {
            cells: vec![0; N * N],
            turn: 1,
            cx: N / 2,
            cy: N / 2,
            result: None,
            line: Vec::new(),
            last: None,
            moves: 0,
            wait: 0,
            level,
            rng: Rng::new(seed),
        }
    }

    fn valid(&self) -> bool {
        Board::from_slice(&self.cells).is_some()
            && (1..=2).contains(&self.turn)
            && self.cx < N
            && self.cy < N
            && self.result.is_none_or(|r| (1..=3).contains(&r))
            && self.line.iter().all(|&i| i < N * N)
            && self.last.is_none_or(|i| i < N * N)
    }

    fn board(&self) -> Board {
        Board {
            c: self.cells.clone(),
        }
    }

    /// Place a stone for the player to move. False if the cell is taken or the game is over.
    fn play(&mut self, x: usize, y: usize) -> bool {
        if self.result.is_some() || x >= N || y >= N || self.cells[idx(x, y)] != 0 {
            return false;
        }
        let p = self.turn;
        self.cells[idx(x, y)] = p;
        self.last = Some(idx(x, y));
        self.moves += 1;
        self.wait = 0;
        let b = self.board();
        let line = b.five_line(x, y);
        if !line.is_empty() {
            self.result = Some(p);
            self.line = line;
        } else if b.full() {
            self.result = Some(3);
        } else {
            self.turn = 3 - p;
        }
        true
    }

    fn restart(&mut self) {
        let seed = self.rng.next_u64();
        *self = Gomoku::fresh(self.level, seed);
    }
}

impl Game for Gomoku {
    fn key(&mut self, k: GameKey) -> bool {
        match k {
            GameKey::Left if self.cx > 0 => self.cx -= 1,
            GameKey::Right if self.cx + 1 < N => self.cx += 1,
            GameKey::Up if self.cy > 0 => self.cy -= 1,
            GameKey::Down if self.cy + 1 < N => self.cy += 1,
            GameKey::Enter | GameKey::Space => {
                if self.result.is_some() {
                    self.restart();
                    return true;
                }
                return self.turn == 1 && self.play(self.cx, self.cy);
            }
            _ => return false,
        }
        true
    }

    fn tick(&mut self, dt_ms: u32) -> bool {
        if self.result.is_some() || self.turn != 2 {
            return false;
        }
        self.wait = self.wait.saturating_add(dt_ms);
        if self.wait < BOT_DELAY_MS {
            return false;
        }
        let b = self.board();
        if let Some((x, y)) = bot::best_move(&b, 2, self.level, &mut self.rng) {
            self.play(x, y);
        }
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
            ("↑↓←→", "move cursor"),
            ("enter", "place stone (restart when over)"),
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
        let turn = match self.result {
            Some(_) => "over",
            None if self.turn == 1 => "you",
            None => "bot",
        };
        let last = match self.last {
            Some(i) => format!("{}{}", (b'a' + (i % N) as u8) as char, i / N + 1),
            None => "–".to_string(),
        };
        vec![
            ("turn".to_string(), turn.to_string()),
            ("last move".to_string(), last),
            (
                "cursor".to_string(),
                format!("{}{}", (b'a' + self.cx as u8) as char, self.cy + 1),
            ),
        ]
    }
}
