//! Connect Four, you (1, accent) against the bot (2, amber). 7 columns, 6 rows.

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
use rules::{Board, H, W, idx};

/// Pause before the bot drops its disc, so the move is visible.
const BOT_DELAY_MS: u32 = 400;

pub fn meta() -> Meta {
    Meta {
        id: "connect4",
        name: "Connect Four",
        mode: "you vs bot",
        new,
        load,
    }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(Connect4::fresh(level, seed))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let g: Connect4 = serde_json::from_value(v.clone()).ok()?;
    g.valid().then(|| Box::new(g) as Box<dyn Game>)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Connect4 {
    /// Row-major, row 0 on top; 0 empty, 1 you, 2 bot.
    cells: Vec<u8>,
    /// 1 = you, 2 = bot.
    turn: u8,
    cursor: usize,
    /// None while playing; 1 or 2 = that player won; 3 = draw.
    result: Option<u8>,
    /// Cells of the winning four (or more), for highlighting.
    line: Vec<usize>,
    last: Option<usize>,
    moves: u32,
    wait: u32,
    level: Level,
    rng: Rng,
}

impl Connect4 {
    fn fresh(level: Level, seed: u64) -> Connect4 {
        Connect4 {
            cells: vec![0; W * H],
            turn: 1,
            cursor: W / 2,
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
            && self.cursor < W
            && self.result.is_none_or(|r| (1..=3).contains(&r))
            && self.line.iter().all(|&i| i < W * H)
            && self.last.is_none_or(|i| i < W * H)
    }

    fn board(&self) -> Board {
        Board::from_slice(&self.cells).unwrap_or_else(Board::empty)
    }

    /// Drop a disc for the player to move. False if the column is full or the game is over.
    fn play(&mut self, col: usize) -> bool {
        if self.result.is_some() {
            return false;
        }
        let mut b = self.board();
        let p = self.turn;
        let Some(r) = b.put(col, p) else { return false };
        self.cells = b.c.to_vec();
        self.last = Some(idx(r, col));
        self.moves += 1;
        self.wait = 0;
        if b.wins_at(r, col) {
            self.result = Some(p);
            self.line = b.win_line(r, col);
        } else if b.full() {
            self.result = Some(3);
        } else {
            self.turn = 3 - p;
        }
        true
    }

    fn restart(&mut self) {
        let seed = self.rng.next_u64();
        *self = Connect4::fresh(self.level, seed);
    }

    fn bot_move(&mut self) {
        let depth = bot::depth_for(self.level);
        let chance = if self.level == Level::Easy { 0.3 } else { 0.0 };
        let b = self.board();
        if let Some(col) = bot::best_move(&b, 2, depth, chance, &mut self.rng) {
            self.play(col);
        }
    }
}

impl Game for Connect4 {
    fn key(&mut self, k: GameKey) -> bool {
        match k {
            GameKey::Left if self.cursor > 0 => self.cursor -= 1,
            GameKey::Right if self.cursor + 1 < W => self.cursor += 1,
            GameKey::Digit(d @ 1..=7) if self.cursor != d as usize - 1 => {
                self.cursor = d as usize - 1
            }
            GameKey::Enter | GameKey::Space => {
                if self.result.is_some() {
                    self.restart();
                    return true;
                }
                return self.turn == 1 && self.play(self.cursor);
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
            ("←→", "column"),
            ("1-7", "column"),
            ("enter", "drop (restart when over)"),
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
        let b = self.board();
        let discs = |p: u8| b.c.iter().filter(|&&x| x == p).count().to_string();
        vec![
            ("turn".to_string(), turn.to_string()),
            ("your discs".to_string(), discs(1)),
            ("bot discs".to_string(), discs(2)),
            (
                "bot depth".to_string(),
                bot::depth_for(self.level).to_string(),
            ),
        ]
    }
}
