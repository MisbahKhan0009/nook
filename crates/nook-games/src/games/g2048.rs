//! 2048: 4×4 sliding tiles. Turn-based (no `tick` needed). Merging follows the usual rules: a
//! tile merges at most once per move and the leading pair merges first.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use serde::{Deserialize, Serialize};

use crate::draw;
use crate::game::{Game, GameKey, Level, Meta, Outcome};
use crate::pal;
use crate::rng::Rng;

const N: usize = 4;
const TILE_W: u16 = 8;
const TILE_H: u16 = 3;

pub fn meta() -> Meta {
    Meta { id: "g2048", name: "2048", mode: "solo", new, load }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(G2048::fresh(level, seed, 0))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let g: G2048 = serde_json::from_value(v.clone()).ok()?;
    g.valid().then(|| Box::new(g) as Box<dyn Game>)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dir {
    Up,
    Down,
    Left,
    Right,
}

/// Slide one line towards index 0. Returns the new line and the points gained.
fn slide_line(line: [u32; N]) -> ([u32; N], u64) {
    let mut out = [0u32; N];
    let mut gain = 0u64;
    let mut n = 0;
    let mut last_merged = true; // nothing to merge into yet
    for v in line.into_iter().filter(|&v| v != 0) {
        if !last_merged && n > 0 && out[n - 1] == v {
            out[n - 1] = v * 2;
            gain += (v * 2) as u64;
            last_merged = true;
        } else {
            out[n] = v;
            n += 1;
            last_merged = false;
        }
    }
    (out, gain)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct G2048 {
    grid: [[u32; N]; N],
    score: u64,
    best: u64,
    /// A 2048 tile has been made (keep playing is always allowed).
    won: bool,
    over: bool,
    level: Level,
    moves: u32,
    rng: Rng,
}

impl G2048 {
    fn fresh(level: Level, seed: u64, best: u64) -> G2048 {
        let mut g = G2048 {
            grid: [[0; N]; N],
            score: 0,
            best,
            won: false,
            over: false,
            level,
            moves: 0,
            rng: Rng::new(seed),
        };
        g.spawn();
        g.spawn();
        g
    }

    fn valid(&self) -> bool {
        self.grid
            .iter()
            .flatten()
            .all(|&v| v == 0 || (v >= 2 && v.is_power_of_two() && v <= 1 << 17))
    }

    fn four_chance(&self) -> f64 {
        match self.level {
            Level::Easy => 0.05,
            Level::Normal => 0.1,
            Level::Hard => 0.2,
        }
    }

    fn spawn(&mut self) {
        let free: Vec<(usize, usize)> = (0..N)
            .flat_map(|r| (0..N).map(move |c| (r, c)))
            .filter(|&(r, c)| self.grid[r][c] == 0)
            .collect();
        if free.is_empty() {
            return;
        }
        let (r, c) = free[self.rng.range(0, free.len() as i64) as usize];
        let four = self.rng.chance(self.four_chance());
        self.grid[r][c] = if four { 4 } else { 2 };
    }

    fn stuck(&self) -> bool {
        for r in 0..N {
            for c in 0..N {
                let v = self.grid[r][c];
                let right = c + 1 < N && self.grid[r][c + 1] == v;
                let down = r + 1 < N && self.grid[r + 1][c] == v;
                if v == 0 || right || down {
                    return false;
                }
            }
        }
        true
    }

    /// Cell coordinates of line `i`, in sliding order for `d`.
    fn line_cells(i: usize, d: Dir) -> [(usize, usize); N] {
        std::array::from_fn(|j| match d {
            Dir::Left => (i, j),
            Dir::Right => (i, N - 1 - j),
            Dir::Up => (j, i),
            Dir::Down => (N - 1 - j, i),
        })
    }

    /// Apply a move. Returns true if any tile moved or merged.
    fn shift(&mut self, d: Dir) -> bool {
        if self.over {
            return false;
        }
        let mut moved = false;
        let mut gain = 0;
        for i in 0..N {
            let cells = Self::line_cells(i, d);
            let line: [u32; N] = std::array::from_fn(|j| self.grid[cells[j].0][cells[j].1]);
            let (out, g) = slide_line(line);
            if out != line {
                moved = true;
                for j in 0..N {
                    self.grid[cells[j].0][cells[j].1] = out[j];
                }
            }
            gain += g;
        }
        if !moved {
            return false;
        }
        self.score += gain;
        self.best = self.best.max(self.score);
        self.moves += 1;
        if self.grid.iter().flatten().any(|&v| v >= 2048) {
            self.won = true;
        }
        self.spawn();
        if self.stuck() {
            self.over = true;
        }
        true
    }

    fn restart(&mut self) {
        let seed = self.rng.next_u64();
        *self = G2048::fresh(self.level, seed, self.best);
    }
}

fn short(n: u64) -> String {
    if n >= 1000 { format!("{:.1}k", n as f64 / 1000.0) } else { n.to_string() }
}

fn tile_colors(v: u32) -> (Color, Color) {
    match v {
        0 => (pal::BG_PANE, pal::MUTED),
        2 => (pal::SELECT, pal::TEXT),
        4 => (pal::MUTED, pal::BG_BAR),
        8 => (pal::INFO, pal::BG_BAR),
        16 => (pal::ACCENT_DIM, pal::TEXT),
        32 => (pal::ACCENT, pal::BG_BAR),
        64 => (pal::WARN, pal::BG_BAR),
        128 => (pal::DANGER, pal::BG_BAR),
        _ => (pal::TEXT, pal::BG_BAR),
    }
}

impl Game for G2048 {
    fn key(&mut self, k: GameKey) -> bool {
        let d = match k {
            GameKey::Up | GameKey::Char('w') | GameKey::Char('k') => Dir::Up,
            GameKey::Down | GameKey::Char('s') | GameKey::Char('j') => Dir::Down,
            GameKey::Left | GameKey::Char('a') | GameKey::Char('h') => Dir::Left,
            GameKey::Right | GameKey::Char('d') | GameKey::Char('l') => Dir::Right,
            GameKey::Enter | GameKey::Space if self.over => {
                self.restart();
                return true;
            }
            _ => return false,
        };
        self.shift(d)
    }

    fn tick(&mut self, _dt_ms: u32) -> bool {
        false
    }

    fn draw(&self, buf: &mut Buffer, area: Rect) {
        let (bw, bh) = (N as u16 * TILE_W + 2, N as u16 * TILE_H + 2);
        if draw::too_small(buf, area, bw, bh) {
            return;
        }
        let outer = draw::centered(area, bw, bh);
        let title = if self.won {
            format!("score {} · 2048!", self.score)
        } else {
            format!("score {}", self.score)
        };
        draw::frame(buf, outer, Some(&title));
        for r in 0..N {
            for c in 0..N {
                let v = self.grid[r][c];
                let (bg, fg) = tile_colors(v);
                let (x, y) = (outer.x + 1 + c as u16 * TILE_W, outer.y + 1 + r as u16 * TILE_H);
                let st = Style::new().fg(fg).bg(bg);
                draw::fill(buf, Rect::new(x + 1, y, TILE_W - 2, TILE_H), ' ', st);
                if v != 0 {
                    let t = v.to_string();
                    let tx = x + (TILE_W - t.len() as u16) / 2;
                    draw::put(buf, outer, tx, y + 1, &t, st.bold());
                }
            }
        }
        if self.over {
            let msg = format!(" game over · score {} · enter to restart ", self.score);
            let y = outer.y + outer.height / 2;
            draw::put_centered(buf, outer, y, &msg, Style::new().fg(pal::TEXT).bg(pal::LINE));
        }
    }

    fn status(&self) -> String {
        if self.best == 0 { "–".to_string() } else { format!("best {}", short(self.best)) }
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        vec![("↑↓←→", "slide"), ("wasd", "slide"), ("enter", "restart when stuck")]
    }

    fn save(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }

    fn level(&self) -> Level {
        self.level
    }

    /// Changes how often a 4 spawns, from the next spawn.
    fn set_level(&mut self, l: Level) {
        self.level = l;
    }

    fn outcome(&self) -> Option<Outcome> {
        self.over.then_some(Outcome::Score(self.score))
    }

    fn realtime(&self) -> bool {
        false
    }

    fn moves(&self) -> u32 {
        self.moves
    }

    fn facts(&self) -> Vec<(String, String)> {
        let top = self.grid.iter().flatten().copied().max().unwrap_or(0);
        vec![
            ("score".to_string(), self.score.to_string()),
            ("best tile".to_string(), top.to_string()),
            ("2048".to_string(), if self.won { "reached" } else { "not yet" }.to_string()),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty() -> G2048 {
        let mut g = G2048::fresh(Level::Normal, 1, 0);
        g.grid = [[0; N]; N];
        g
    }

    #[test]
    fn merge_rules() {
        assert_eq!(slide_line([2, 2, 2, 2]), ([4, 4, 0, 0], 8));
        assert_eq!(slide_line([2, 2, 4, 4]), ([4, 8, 0, 0], 12));
        assert_eq!(slide_line([4, 2, 2, 0]), ([4, 4, 0, 0], 4));
        assert_eq!(slide_line([2, 2, 2, 0]), ([4, 2, 0, 0], 4));
        assert_eq!(slide_line([0, 0, 0, 2]), ([2, 0, 0, 0], 0));
        assert_eq!(slide_line([2, 4, 2, 4]), ([2, 4, 2, 4], 0));
    }

    #[test]
    fn no_double_merge() {
        // 2,2,4 -> 4,4 (the new 4 must not merge with the existing 4)
        assert_eq!(slide_line([2, 2, 4, 0]), ([4, 4, 0, 0], 4));
        assert_eq!(slide_line([4, 4, 8, 0]), ([8, 8, 0, 0], 8));
    }

    #[test]
    fn directions_and_spawn() {
        let mut g = empty();
        g.grid[0][3] = 2;
        g.grid[3][0] = 4;
        assert!(g.shift(Dir::Left));
        assert_eq!(g.grid[0][0], 2);
        assert_eq!(g.grid[3][0], 4);
        let tiles = g.grid.iter().flatten().filter(|&&v| v != 0).count();
        assert_eq!(tiles, 3, "one tile spawned");
        let mut g = empty();
        g.grid[0][0] = 2;
        g.grid[1][0] = 2;
        assert!(g.shift(Dir::Down));
        assert_eq!(g.grid[3][0], 4);
        assert_eq!(g.score, 4);
    }

    #[test]
    fn invalid_move_changes_nothing() {
        let mut g = empty();
        g.grid[0][0] = 2;
        let before = g.save();
        assert!(!g.shift(Dir::Left));
        assert!(!g.shift(Dir::Up));
        assert_eq!(g.save(), before);
        assert_eq!(g.moves, 0);
    }

    #[test]
    fn game_over_detection() {
        let mut g = empty();
        g.grid = [[2, 4, 2, 4], [4, 2, 4, 2], [2, 4, 2, 4], [4, 2, 4, 2]];
        assert!(g.stuck());
        g.grid[3][3] = 4;
        assert!(!g.stuck());
        // a move that fills the last gap with no merges left ends the game
        g.grid = [[2, 4, 2, 4], [4, 2, 4, 2], [2, 4, 2, 4], [0, 2, 4, 2]];
        g.rng = Rng::new(0);
        assert!(g.shift(Dir::Right) || g.shift(Dir::Left));
        assert!(g.over || !g.stuck());
        g.grid = [[2, 4, 2, 4], [4, 2, 4, 2], [2, 4, 2, 4], [4, 2, 4, 2]];
        g.over = true;
        assert_eq!(g.outcome(), Some(Outcome::Score(g.score)));
        assert!(!g.key(GameKey::Left));
        assert!(g.key(GameKey::Enter));
        assert!(!g.over);
    }

    #[test]
    fn win_at_2048_keeps_playing() {
        let mut g = empty();
        g.grid[0][0] = 1024;
        g.grid[0][1] = 1024;
        assert!(g.shift(Dir::Left));
        assert!(g.won && !g.over);
        assert_eq!(g.score, 2048);
        assert_eq!(g.best, 2048);
        assert_eq!(g.status(), "best 2.0k");
        assert!(g.key(GameKey::Right) || g.key(GameKey::Down));
    }

    #[test]
    fn save_load_roundtrip() {
        let mut g = G2048::fresh(Level::Hard, 5, 0);
        g.shift(Dir::Left);
        g.shift(Dir::Up);
        let v = g.save();
        let back = load(&v).expect("loads");
        assert_eq!(back.save(), v);
        let mut bad = v.clone();
        bad["grid"][0][0] = serde_json::json!(3);
        assert!(load(&bad).is_none());
    }

    #[test]
    fn random_play_never_panics() {
        let mut g = G2048::fresh(Level::Normal, 11, 0);
        let mut r = Rng::new(3);
        let keys = [GameKey::Up, GameKey::Down, GameKey::Left, GameKey::Right, GameKey::Enter];
        for _ in 0..5000 {
            g.key(keys[r.range(0, 5) as usize]);
            g.tick(16);
        }
        assert!(g.moves > 0);
    }

    #[test]
    fn draws_at_any_size() {
        let mut g = G2048::fresh(Level::Normal, 2, 0);
        g.grid[0][0] = 2048;
        g.grid[0][1] = 131072;
        g.over = true;
        for (w, h) in [(0, 0), (1, 1), (10, 4), (34, 14), (80, 24), (200, 60)] {
            let a = Rect::new(0, 0, w, h);
            let mut buf = Buffer::empty(a);
            g.draw(&mut buf, a);
        }
        let a = Rect::new(0, 0, 80, 24);
        let mut buf = Buffer::empty(a);
        g.draw(&mut buf, a);
        let text: String = buf.content().iter().map(|c| c.symbol()).collect();
        assert!(text.contains("2048") && text.contains("game over"));
    }
}
