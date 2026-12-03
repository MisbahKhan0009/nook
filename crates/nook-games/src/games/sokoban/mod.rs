//! Sokoban: push every box onto a goal. 50 original levels (see `levels.rs`), undo, restart,
//! best moves per level. The save holds the level, positions, the move history and the best
//! list; the board itself is rebuilt from the level number.

mod levels;
mod rules;
#[cfg(test)]
mod solver;
#[cfg(test)]
mod tests;
mod view;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde::{Deserialize, Serialize};

use crate::game::{Game, GameKey, Level, Meta, Outcome};
use crate::rng::Rng;
use levels::TOTAL;
use rules::Board;

pub fn meta() -> Meta {
    Meta {
        id: "sokoban",
        name: "Sokoban",
        mode: "solo",
        new,
        load,
    }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(Sokoban::fresh(level, seed))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let mut s: Sokoban = serde_json::from_value(v.clone()).ok()?;
    s.rebuild()?;
    Some(Box::new(s))
}

/// First level of each difficulty band.
fn band_start(l: Level) -> usize {
    match l {
        Level::Easy => 0,
        Level::Normal => 15,
        Level::Hard => 30,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sokoban {
    idx: usize,
    player: usize,
    boxes: Vec<usize>,
    /// Every move of the current level: direction (0 up, 1 down, 2 left, 3 right), pushed.
    hist: Vec<(u8, bool)>,
    total_moves: u32,
    /// Fewest moves per level, `null` until solved.
    best: Vec<Option<u32>>,
    solved: bool,
    level: Level,
    rng: Rng,
    #[serde(skip)]
    board: Board,
}

impl Sokoban {
    fn fresh(level: Level, seed: u64) -> Sokoban {
        let mut rng = Rng::new(seed);
        let idx = (band_start(level) + rng.range(0, 5) as usize).min(TOTAL - 1);
        let mut s = Sokoban {
            idx,
            player: 0,
            boxes: Vec::new(),
            hist: Vec::new(),
            total_moves: 0,
            best: vec![None; TOTAL],
            solved: false,
            level,
            rng,
            board: Board::default(),
        };
        s.enter(idx);
        s
    }

    /// Start level `idx` from its initial position.
    fn enter(&mut self, idx: usize) {
        self.idx = idx.min(TOTAL - 1);
        self.board = levels::board(self.idx);
        self.player = self.board.player;
        self.boxes = self.board.boxes.clone();
        self.hist.clear();
        self.solved = false;
    }

    /// After loading: rebuild the board and check the saved moves really lead to the saved
    /// position. `None` if the data does not hold together.
    fn rebuild(&mut self) -> Option<()> {
        if self.idx >= TOTAL || self.best.len() != TOTAL || self.hist.len() > 100_000 {
            return None;
        }
        self.board = levels::board(self.idx);
        if !self.board.sane(&self.boxes, self.player) {
            return None;
        }
        let (mut boxes, mut player) = (self.board.boxes.clone(), self.board.player);
        for &(d, pushed) in &self.hist {
            if d > 3 || rules::step(&self.board, &mut boxes, &mut player, d as usize)? != pushed {
                return None;
            }
        }
        let (mut a, mut b) = (boxes, self.boxes.clone());
        a.sort_unstable();
        b.sort_unstable();
        (player == self.player && a == b && self.solved == rules::solved(&self.board, &self.boxes))
            .then_some(())
    }

    fn pushes(&self) -> usize {
        self.hist.iter().filter(|h| h.1).count()
    }

    fn walk(&mut self, d: usize) -> bool {
        if self.solved {
            return false;
        }
        let Some(pushed) = rules::step(&self.board, &mut self.boxes, &mut self.player, d) else {
            return false;
        };
        self.hist.push((d as u8, pushed));
        self.total_moves += 1;
        if rules::solved(&self.board, &self.boxes) {
            self.solved = true;
            let moves = self.hist.len() as u32;
            let slot = &mut self.best[self.idx];
            *slot = Some(slot.map_or(moves, |b| b.min(moves)));
        }
        true
    }

    fn undo(&mut self) -> bool {
        if self.solved {
            return false;
        }
        let Some((d, pushed)) = self.hist.pop() else {
            return false;
        };
        rules::unstep(
            &self.board,
            &mut self.boxes,
            &mut self.player,
            d as usize,
            pushed,
        );
        true
    }

    fn all_clear(&self) -> bool {
        self.solved && self.idx == TOTAL - 1
    }
}

impl Game for Sokoban {
    fn key(&mut self, k: GameKey) -> bool {
        match k {
            GameKey::Up | GameKey::Char('k') => self.walk(0),
            GameKey::Down | GameKey::Char('j') => self.walk(1),
            GameKey::Left | GameKey::Char('h') => self.walk(2),
            GameKey::Right | GameKey::Char('l') => self.walk(3),
            GameKey::Char('u') | GameKey::Backspace => self.undo(),
            GameKey::Char('r') => {
                let idx = self.idx;
                self.enter(idx);
                true
            }
            GameKey::Char(']') => {
                self.enter((self.idx + 1) % TOTAL);
                true
            }
            GameKey::Char('[') => {
                self.enter((self.idx + TOTAL - 1) % TOTAL);
                true
            }
            GameKey::Enter | GameKey::Space if self.solved => {
                self.enter((self.idx + 1) % TOTAL);
                true
            }
            _ => false,
        }
    }

    fn tick(&mut self, _dt_ms: u32) -> bool {
        false
    }

    fn draw(&self, buf: &mut Buffer, area: Rect) {
        view::draw(self, buf, area);
    }

    fn status(&self) -> String {
        if self.total_moves == 0 && self.best.iter().all(Option::is_none) {
            "–".to_string()
        } else {
            format!("◐ level {}", self.idx + 1)
        }
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        vec![
            ("↑↓←→", "push"),
            ("u", "undo"),
            ("r", "restart"),
            ("[ ]", "level"),
            ("enter", "next when solved"),
        ]
    }

    fn save(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }

    fn level(&self) -> Level {
        self.level
    }

    /// Picks the starting band of the next game; the running game keeps its level.
    fn set_level(&mut self, l: Level) {
        self.level = l;
    }

    fn outcome(&self) -> Option<Outcome> {
        self.all_clear().then_some(Outcome::Won)
    }

    fn realtime(&self) -> bool {
        false
    }

    fn moves(&self) -> u32 {
        self.total_moves
    }

    fn facts(&self) -> Vec<(String, String)> {
        let on = self.boxes.iter().filter(|&&b| self.board.goal[b]).count();
        let best = self.best[self.idx].map_or("–".to_string(), |b| b.to_string());
        vec![
            ("level".to_string(), format!("{}/{}", self.idx + 1, TOTAL)),
            ("moves".to_string(), self.hist.len().to_string()),
            ("pushes".to_string(), self.pushes().to_string()),
            (
                "boxes home".to_string(),
                format!("{}/{}", on, self.boxes.len()),
            ),
            ("best moves".to_string(), best),
        ]
    }
}
