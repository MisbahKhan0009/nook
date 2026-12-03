//! Nonograms: fill the grid so every row and column matches its clue. Bundled pictures plus a
//! generator, every puzzle checked for a single solution by the line solver in `solver.rs`.

mod puzzles;
mod solver;
#[cfg(test)]
mod tests;
mod view;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde::{Deserialize, Serialize};

use crate::game::{Game, GameKey, Level, Meta, Outcome};
use crate::rng::Rng;
use solver::{Clues, E, F, U};

pub fn meta() -> Meta {
    Meta {
        id: "nonograms",
        name: "Nonograms",
        mode: "solo",
        new,
        load,
    }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(Nonograms::fresh(level, seed, 0))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let mut g: Nonograms = serde_json::from_value(v.clone()).ok()?;
    g.rebuild()?;
    Some(Box::new(g))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Nonograms {
    w: usize,
    h: usize,
    /// The hidden picture.
    sol: Vec<bool>,
    /// What you have marked: `U` nothing, `F` filled, `E` marked empty.
    cells: Vec<u8>,
    cx: usize,
    cy: usize,
    name: String,
    solved: bool,
    moves: u32,
    puzzles_solved: u32,
    level: Level,
    rng: Rng,
    #[serde(skip)]
    clues: Clues,
}

impl Nonograms {
    fn fresh(level: Level, seed: u64, puzzles_solved: u32) -> Nonograms {
        let mut rng = Rng::new(seed);
        let p = puzzles::pick(level, &mut rng);
        let mut g = Nonograms {
            w: p.w,
            h: p.h,
            cells: vec![U; p.w * p.h],
            cx: 0,
            cy: 0,
            name: p.name,
            solved: false,
            moves: 0,
            puzzles_solved,
            level,
            rng,
            clues: Clues::default(),
            sol: p.sol,
        };
        g.clues = solver::clues(&g.sol, g.w, g.h);
        g
    }

    fn rebuild(&mut self) -> Option<()> {
        let n = self.w.checked_mul(self.h)?;
        if !(1..=30).contains(&self.w)
            || !(1..=30).contains(&self.h)
            || self.sol.len() != n
            || self.cells.len() != n
            || self.cx >= self.w
            || self.cy >= self.h
            || self.cells.iter().any(|&c| c > E)
        {
            return None;
        }
        self.clues = solver::clues(&self.sol, self.w, self.h);
        (self.solved == self.is_complete()).then_some(())
    }

    fn filled_line(&self, row: Option<usize>, col: Option<usize>) -> Vec<bool> {
        match (row, col) {
            (Some(y), _) => (0..self.w)
                .map(|x| self.cells[y * self.w + x] == F)
                .collect(),
            (_, Some(x)) => (0..self.h)
                .map(|y| self.cells[y * self.w + x] == F)
                .collect(),
            _ => Vec::new(),
        }
    }

    fn row_done(&self, y: usize) -> bool {
        solver::runs(self.filled_line(Some(y), None).into_iter()) == self.clues.rows[y]
    }

    fn col_done(&self, x: usize) -> bool {
        solver::runs(self.filled_line(None, Some(x)).into_iter()) == self.clues.cols[x]
    }

    /// Every row and column clue is met by the filled cells.
    fn is_complete(&self) -> bool {
        (0..self.h).all(|y| self.row_done(y)) && (0..self.w).all(|x| self.col_done(x))
    }

    fn set(&mut self, v: u8) -> bool {
        if self.solved {
            return false;
        }
        let i = self.cy * self.w + self.cx;
        let new = if self.cells[i] == v { U } else { v };
        self.cells[i] = new;
        self.moves += 1;
        if self.is_complete() {
            self.solved = true;
            self.puzzles_solved += 1;
        }
        true
    }

    fn next_puzzle(&mut self) {
        let seed = self.rng.next_u64();
        *self = Nonograms::fresh(self.level, seed, self.puzzles_solved);
    }

    fn lines_done(&self) -> usize {
        (0..self.h).filter(|&y| self.row_done(y)).count()
            + (0..self.w).filter(|&x| self.col_done(x)).count()
    }
}

impl Game for Nonograms {
    fn key(&mut self, k: GameKey) -> bool {
        match k {
            GameKey::Left | GameKey::Char('h') if self.cx > 0 => self.cx -= 1,
            GameKey::Right | GameKey::Char('l') if self.cx + 1 < self.w => self.cx += 1,
            GameKey::Up | GameKey::Char('k') if self.cy > 0 => self.cy -= 1,
            GameKey::Down | GameKey::Char('j') if self.cy + 1 < self.h => self.cy += 1,
            GameKey::Space | GameKey::Char('f') if !self.solved => return self.set(F),
            GameKey::Char('x') if !self.solved => return self.set(E),
            GameKey::Backspace | GameKey::Char('c') if !self.solved => {
                let i = self.cy * self.w + self.cx;
                if self.cells[i] == U {
                    return false;
                }
                self.cells[i] = U;
                self.moves += 1;
            }
            GameKey::Char('r') if !self.solved => {
                if self.cells.iter().all(|&c| c == U) {
                    return false;
                }
                self.cells.fill(U);
            }
            GameKey::Enter | GameKey::Space if self.solved => self.next_puzzle(),
            _ => return false,
        }
        true
    }

    fn tick(&mut self, _dt_ms: u32) -> bool {
        false
    }

    fn draw(&self, buf: &mut Buffer, area: Rect) {
        view::draw(self, buf, area);
    }

    fn status(&self) -> String {
        if self.solved {
            "solved".to_string()
        } else if self.moves == 0 {
            "–".to_string()
        } else {
            format!("◐ {}×{}", self.w, self.h)
        }
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        vec![
            ("↑↓←→", "move"),
            ("space", "fill"),
            ("x", "mark empty"),
            ("bksp", "clear"),
            ("r", "clear all"),
            ("enter", "next when solved"),
        ]
    }

    fn save(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }

    fn level(&self) -> Level {
        self.level
    }

    /// Picks the size of the next puzzle; the current one stays.
    fn set_level(&mut self, l: Level) {
        self.level = l;
    }

    fn outcome(&self) -> Option<Outcome> {
        self.solved.then_some(Outcome::Won)
    }

    fn realtime(&self) -> bool {
        false
    }

    fn moves(&self) -> u32 {
        self.moves
    }

    fn facts(&self) -> Vec<(String, String)> {
        let filled = self.cells.iter().filter(|&&c| c == F).count();
        let total = self.sol.iter().filter(|&&s| s).count();
        vec![
            (
                "puzzle".to_string(),
                format!("{}×{} {}", self.w, self.h, self.name),
            ),
            ("filled".to_string(), format!("{filled}/{total}")),
            (
                "lines done".to_string(),
                format!("{}/{}", self.lines_done(), self.w + self.h),
            ),
            ("solved".to_string(), self.puzzles_solved.to_string()),
        ]
    }
}
