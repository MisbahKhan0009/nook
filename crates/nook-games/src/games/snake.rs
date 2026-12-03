//! Snake, the reference game. Copy its shape for a new game: a serde state struct, `new` and
//! `load` in `meta()`, `tick(dt)` for real-time movement (an accumulator, never wall-clock time,
//! so pausing and tests are exact), `draw` clipped through the `draw` helpers, and a save that
//! carries the seed state (`Rng`) so a loaded game continues the same way.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use serde::{Deserialize, Serialize};

use crate::draw;
use crate::game::{Game, GameKey, Level, Meta, Outcome};
use crate::pal;
use crate::rng::Rng;

/// Fixed board size in cells; each cell is drawn 2 characters wide.
const W: i32 = 30;
const H: i32 = 16;
const MIN_STEP_MS: u32 = 45;

pub fn meta() -> Meta {
    Meta { id: "snake", name: "Snake", mode: "solo", new, load }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(Snake::fresh(level, seed, 0))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let s: Snake = serde_json::from_value(v.clone()).ok()?;
    s.valid().then(|| Box::new(s) as Box<dyn Game>)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Dir {
    Up,
    Down,
    Left,
    Right,
}

impl Dir {
    fn delta(self) -> (i32, i32) {
        match self {
            Dir::Up => (0, -1),
            Dir::Down => (0, 1),
            Dir::Left => (-1, 0),
            Dir::Right => (1, 0),
        }
    }

    fn opposite(self) -> Dir {
        match self {
            Dir::Up => Dir::Down,
            Dir::Down => Dir::Up,
            Dir::Left => Dir::Right,
            Dir::Right => Dir::Left,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Snake {
    w: i32,
    h: i32,
    /// Head first.
    body: Vec<(i32, i32)>,
    dir: Dir,
    /// Turns waiting for the next steps (max 2), so quick double taps are not lost.
    queue: Vec<Dir>,
    food: (i32, i32),
    score: u64,
    best: u64,
    eaten: u32,
    /// Milliseconds since the last step.
    acc: u32,
    dead: bool,
    level: Level,
    moves: u32,
    rng: Rng,
}

impl Snake {
    fn fresh(level: Level, seed: u64, best: u64) -> Snake {
        let mut s = Snake {
            w: W,
            h: H,
            body: vec![(W / 2, H / 2), (W / 2 - 1, H / 2), (W / 2 - 2, H / 2)],
            dir: Dir::Right,
            queue: Vec::new(),
            food: (0, 0),
            score: 0,
            best,
            eaten: 0,
            acc: 0,
            dead: false,
            level,
            moves: 0,
            rng: Rng::new(seed),
        };
        s.place_food();
        s
    }

    fn valid(&self) -> bool {
        let inside = |p: &(i32, i32)| p.0 >= 0 && p.1 >= 0 && p.0 < self.w && p.1 < self.h;
        (4..=100).contains(&self.w)
            && (4..=100).contains(&self.h)
            && !self.body.is_empty()
            && self.body.len() <= (self.w * self.h) as usize
            && self.body.iter().all(inside)
            && inside(&self.food)
            && self.queue.len() <= 2
    }

    /// Milliseconds between steps: starts by level and gets faster with every food.
    fn step_ms(&self) -> u32 {
        let base: u32 = match self.level {
            Level::Easy => 170,
            Level::Normal => 125,
            Level::Hard => 90,
        };
        base.saturating_sub(self.eaten * 4).max(MIN_STEP_MS)
    }

    fn place_food(&mut self) {
        let free: Vec<(i32, i32)> = (0..self.h)
            .flat_map(|y| (0..self.w).map(move |x| (x, y)))
            .filter(|p| !self.body.contains(p))
            .collect();
        if free.is_empty() {
            return; // board full: the next step ends the game
        }
        self.food = free[self.rng.range(0, free.len() as i64) as usize];
    }

    fn turn(&mut self, d: Dir) -> bool {
        let last = self.queue.last().copied().unwrap_or(self.dir);
        if self.dead || d == last || d == last.opposite() || self.queue.len() >= 2 {
            return false;
        }
        self.queue.push(d);
        true
    }

    fn die(&mut self) {
        self.dead = true;
        self.best = self.best.max(self.score);
    }

    /// One move. Returns false if the game is over.
    fn step(&mut self) -> bool {
        if self.dead {
            return false;
        }
        if !self.queue.is_empty() {
            self.dir = self.queue.remove(0);
        }
        let (dx, dy) = self.dir.delta();
        let head = (self.body[0].0 + dx, self.body[0].1 + dy);
        if head.0 < 0 || head.1 < 0 || head.0 >= self.w || head.1 >= self.h {
            self.die();
            return false;
        }
        let eat = head == self.food;
        // The tail moves away this step, unless the snake grows.
        let solid = if eat { self.body.len() } else { self.body.len() - 1 };
        if self.body[..solid].contains(&head) {
            self.die();
            return false;
        }
        self.body.insert(0, head);
        self.moves += 1;
        if eat {
            self.score += 10;
            self.eaten += 1;
            self.best = self.best.max(self.score);
            if self.body.len() >= (self.w * self.h) as usize {
                self.die(); // filled the whole board
                return false;
            }
            self.place_food();
        } else {
            self.body.pop();
        }
        true
    }

    fn restart(&mut self) {
        let seed = self.rng.next_u64();
        *self = Snake::fresh(self.level, seed, self.best);
    }
}

fn short(n: u64) -> String {
    if n >= 1000 { format!("{:.1}k", n as f64 / 1000.0) } else { n.to_string() }
}

impl Game for Snake {
    fn key(&mut self, k: GameKey) -> bool {
        let d = match k {
            GameKey::Up | GameKey::Char('w') => Dir::Up,
            GameKey::Down | GameKey::Char('s') => Dir::Down,
            GameKey::Left | GameKey::Char('a') => Dir::Left,
            GameKey::Right | GameKey::Char('d') => Dir::Right,
            GameKey::Enter | GameKey::Space if self.dead => {
                self.restart();
                return true;
            }
            _ => return false,
        };
        self.turn(d)
    }

    fn tick(&mut self, dt_ms: u32) -> bool {
        if self.dead {
            return false;
        }
        self.acc = self.acc.saturating_add(dt_ms);
        let mut changed = false;
        while !self.dead && self.acc >= self.step_ms() {
            self.acc -= self.step_ms();
            self.step();
            changed = true;
        }
        changed
    }

    fn draw(&self, buf: &mut Buffer, area: Rect) {
        let (bw, bh) = (self.w as u16 * 2 + 2, self.h as u16 + 2);
        if draw::too_small(buf, area, bw, bh) {
            return;
        }
        let outer = draw::centered(area, bw, bh);
        draw::frame(buf, outer, Some(&format!("score {}", self.score)));
        let inner = Rect::new(outer.x + 1, outer.y + 1, outer.width - 2, outer.height - 2);
        draw::fill(buf, inner, ' ', Style::new().bg(pal::BG_BAR));
        let cell = |x: i32, y: i32| (inner.x + x as u16 * 2, inner.y + y as u16);
        let dot = Style::new().fg(pal::LINE).bg(pal::BG_BAR);
        for y in 0..self.h {
            for x in 0..self.w {
                let (cx, cy) = cell(x, y);
                draw::put(buf, inner, cx, cy, "· ", dot);
            }
        }
        let (fx, fy) = cell(self.food.0, self.food.1);
        draw::put(buf, inner, fx, fy, "● ", Style::new().fg(pal::DANGER).bg(pal::BG_BAR));
        for (i, &(x, y)) in self.body.iter().enumerate().rev() {
            let (cx, cy) = cell(x, y);
            let color = if i == 0 { pal::ACCENT } else { pal::ACCENT_DIM };
            draw::put(buf, inner, cx, cy, "██", Style::new().fg(color).bg(pal::BG_BAR));
        }
        if self.dead {
            let msg = format!(" game over · score {} · enter to restart ", self.score);
            let y = inner.y + inner.height / 2;
            draw::put_centered(buf, inner, y, &msg, Style::new().fg(pal::TEXT).bg(pal::LINE));
        }
    }

    fn status(&self) -> String {
        if self.best == 0 { "–".to_string() } else { format!("best {}", short(self.best)) }
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        vec![("↑↓←→", "steer"), ("wasd", "steer"), ("enter", "restart when dead")]
    }

    fn save(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }

    fn level(&self) -> Level {
        self.level
    }

    /// Applies from the next game; the running game keeps its speed curve.
    fn set_level(&mut self, l: Level) {
        self.level = l;
    }

    fn outcome(&self) -> Option<Outcome> {
        self.dead.then_some(Outcome::Score(self.score))
    }

    fn realtime(&self) -> bool {
        true
    }

    fn moves(&self) -> u32 {
        self.moves
    }

    fn facts(&self) -> Vec<(String, String)> {
        vec![
            ("score".to_string(), self.score.to_string()),
            ("length".to_string(), self.body.len().to_string()),
            ("speed".to_string(), format!("{} ms/step", self.step_ms())),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snake() -> Snake {
        let mut s = Snake::fresh(Level::Normal, 1, 0);
        s.food = (0, 0);
        s
    }

    #[test]
    fn moves_forward_without_growing() {
        let mut s = snake();
        let head = s.body[0];
        assert!(s.step());
        assert_eq!(s.body[0], (head.0 + 1, head.1));
        assert_eq!(s.body.len(), 3);
        assert_eq!(s.moves, 1);
    }

    #[test]
    fn eating_grows_scores_and_moves_food() {
        let mut s = snake();
        s.food = (s.body[0].0 + 1, s.body[0].1);
        assert!(s.step());
        assert_eq!(s.body.len(), 4);
        assert_eq!(s.score, 10);
        assert_ne!(s.food, s.body[0]);
        assert!(!s.body.contains(&s.food));
    }

    #[test]
    fn wall_ends_the_game_with_a_score() {
        let mut s = snake();
        s.score = 30;
        s.body = vec![(W - 1, 5), (W - 2, 5), (W - 3, 5)];
        assert!(!s.step());
        assert_eq!(s.outcome(), Some(Outcome::Score(30)));
        assert_eq!(s.status(), "best 30");
    }

    #[test]
    fn hitting_itself_ends_the_game() {
        let mut s = snake();
        s.body = vec![(5, 5), (6, 5), (6, 6), (5, 6), (4, 6), (4, 5), (3, 5)];
        s.dir = Dir::Up;
        s.queue = vec![Dir::Left];
        // head (5,5) moves left to (4,5), which is body
        assert!(!s.step());
        assert!(s.dead);
    }

    #[test]
    fn following_the_tail_is_safe() {
        let mut s = snake();
        s.body = vec![(5, 5), (5, 6), (4, 6), (4, 5)];
        s.dir = Dir::Up;
        s.queue = vec![Dir::Left];
        assert!(s.step(), "moving into the cell the tail leaves is allowed");
    }

    #[test]
    fn cannot_reverse_and_queue_is_bounded() {
        let mut s = snake();
        assert!(!s.key(GameKey::Left));
        assert!(s.key(GameKey::Up));
        assert!(s.key(GameKey::Left));
        assert!(!s.key(GameKey::Down));
        assert_eq!(s.queue.len(), 2);
    }

    #[test]
    fn tick_uses_dt_and_speeds_up() {
        let mut s = snake();
        assert!(!s.tick(s.step_ms() - 1));
        assert!(s.tick(1));
        assert_eq!(s.moves, 1);
        let slow = s.step_ms();
        s.eaten = 10;
        assert!(s.step_ms() < slow);
        s.eaten = 10_000;
        assert_eq!(s.step_ms(), MIN_STEP_MS);
    }

    #[test]
    fn restart_keeps_best() {
        let mut s = snake();
        s.score = 50;
        s.die();
        assert!(s.key(GameKey::Enter));
        assert!(!s.dead);
        assert_eq!(s.best, 50);
        assert_eq!(s.score, 0);
        assert_eq!(s.outcome(), None);
    }

    #[test]
    fn save_load_roundtrip_and_rejects_bad_data() {
        let mut s = snake();
        s.tick(500);
        let v = s.save();
        let back = load(&v).expect("loads");
        assert_eq!(back.save(), v);
        assert!(load(&serde_json::json!({"w": 1})).is_none());
        let mut bad = v.clone();
        bad["food"] = serde_json::json!([999, 0]);
        assert!(load(&bad).is_none());
    }

    #[test]
    fn deterministic_from_seed() {
        let (a, b) = (Snake::fresh(Level::Easy, 9, 0), Snake::fresh(Level::Easy, 9, 0));
        assert_eq!(a.food, b.food);
    }

    #[test]
    fn short_numbers() {
        assert_eq!(short(999), "999");
        assert_eq!(short(1234), "1.2k");
    }
}
