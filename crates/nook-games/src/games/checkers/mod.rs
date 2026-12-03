//! Checkers (English draughts): you against a bot. Rules in `rules.rs`, the bot in `bot.rs`
//! (on a `Thinker`, polled from `tick`), drawing in `view.rs`.
//!
//! Keys: arrows move the cursor, Enter/Space selects a piece and then each landing square (a
//! multi-jump is entered hop by hop), Backspace cancels, Enter starts a new game when over.

mod bot;
mod rules;
#[cfg(test)]
mod tests;
mod view;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde_json::json;

use crate::game::{Game, GameKey, Level, Meta, Outcome};
use crate::thinker::Thinker;
use rules::{BOT, Mv, Pos, YOU, idx};

const MAX_PLIES: usize = 4000;

pub fn meta() -> Meta {
    Meta { id: "checkers", name: "Checkers", mode: "you vs bot", new, load }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(Checkers::fresh(level, seed))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let mut g = Checkers::from_save(v)?;
    g.start_thinking();
    Some(Box::new(g))
}

pub(super) struct Checkers {
    pub pos: Pos,
    pub turn: i8,
    since: u32,
    pub hist: Vec<String>,
    pub last: Option<(u8, u8)>,
    level: Level,
    seed: u64,
    pub cursor: (u8, u8),
    /// Squares of the move being entered (start first); empty when nothing is selected.
    pub partial: Vec<u8>,
    pub over: Option<(Outcome, &'static str)>,
    thinker: Option<Thinker<Option<Mv>>>,
    /// Test hook: `(max depth, ms)` replacing the level's limits.
    #[cfg(test)]
    cap: Option<(i32, u64)>,
}

impl Checkers {
    fn fresh(level: Level, seed: u64) -> Checkers {
        Self::from_parts(level, seed, Pos::start(), YOU, 0)
    }

    fn from_parts(level: Level, seed: u64, pos: Pos, turn: i8, since: u32) -> Checkers {
        let mut g = Checkers {
            pos,
            turn,
            since,
            hist: Vec::new(),
            last: None,
            level,
            seed,
            cursor: (0, 5),
            partial: Vec::new(),
            over: None,
            thinker: None,
            #[cfg(test)]
            cap: None,
        };
        g.over = g.judge();
        g
    }

    fn from_save(v: &serde_json::Value) -> Option<Checkers> {
        let level: Level = serde_json::from_value(v.get("level")?.clone()).ok()?;
        let seed = v.get("seed")?.as_u64()?;
        let pos = Pos::from_text(v.get("board")?.as_str()?)?;
        let turn = match v.get("turn")?.as_i64()? {
            1 => YOU,
            -1 => BOT,
            _ => return None,
        };
        let since = u32::try_from(v.get("since")?.as_u64()?).ok()?;
        let hist: Vec<String> = serde_json::from_value(v.get("hist")?.clone()).ok()?;
        if hist.len() > MAX_PLIES || hist.iter().any(|h| h.len() > 40) {
            return None;
        }
        let last = match v.get("last")?.as_array()?.as_slice() {
            [] => None,
            [a, b] => Some((u8::try_from(a.as_u64()?).ok().filter(|s| *s < 64)?, u8::try_from(b.as_u64()?).ok().filter(|s| *s < 64)?)),
            _ => return None,
        };
        let mut g = Self::from_parts(level, seed, pos, turn, since);
        g.hist = hist;
        g.last = last;
        Some(g)
    }

    fn judge(&self) -> Option<(Outcome, &'static str)> {
        if self.pos.moves(self.turn).is_empty() {
            let why = if self.pos.count(self.turn) == 0 { "no pieces left" } else { "no moves left" };
            let o = if self.turn == YOU { Outcome::Lost } else { Outcome::Won };
            return Some((o, why));
        }
        (self.since >= bot::DRAW_PLIES).then_some((Outcome::Draw, "no progress"))
    }

    fn apply(&mut self, m: &Mv) {
        let reset = m.is_capture() || self.pos.is_man_move(m);
        self.hist.push(m.text());
        self.last = Some((m.from(), m.to()));
        self.pos = self.pos.apply(m, self.turn);
        self.since = if reset { 0 } else { self.since + 1 };
        self.turn = -self.turn;
        self.partial.clear();
        self.over = self.judge();
    }

    pub fn bot_to_move(&self) -> bool {
        self.over.is_none() && self.turn == BOT
    }

    fn start_thinking(&mut self) {
        if !self.bot_to_move() || self.thinker.is_some() {
            return;
        }
        #[allow(unused_mut)]
        let mut lim = bot::limits(self.level);
        #[cfg(test)]
        if let Some((d, ms)) = self.cap {
            lim.max_depth = d;
            lim.ms = ms;
        }
        let (pos, since) = (self.pos, self.since);
        let seed = self.seed ^ (self.hist.len() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.thinker = Some(Thinker::spawn(move |cancel| {
            bot::best_move(&pos, BOT, since, lim, seed, cancel)
        }));
    }

    fn restart(&mut self) {
        let seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *self = Self::fresh(self.level, seed);
    }

    /// Your legal moves that agree with the hops entered so far.
    pub fn candidates(&self) -> Vec<Mv> {
        let n = self.partial.len();
        self.pos
            .moves(YOU)
            .into_iter()
            .filter(|m| m.path().len() > n && m.path()[..n] == self.partial[..])
            .collect()
    }

    /// Squares the next hop may land on (or, with nothing selected, none).
    pub fn next_squares(&self) -> Vec<u8> {
        if self.partial.is_empty() {
            return Vec::new();
        }
        let n = self.partial.len();
        self.candidates().iter().map(|m| m.path()[n]).collect()
    }

    /// True if a capture is forced for you right now.
    pub fn must_capture(&self) -> bool {
        self.turn == YOU && self.pos.moves(YOU).first().is_some_and(Mv::is_capture)
    }

    fn cursor_sq(&self) -> u8 {
        idx(self.cursor.0 as i32, self.cursor.1 as i32) as u8
    }

    fn can_start(&self, sq: u8) -> bool {
        self.pos.b[sq as usize].signum() == YOU && self.pos.moves(YOU).iter().any(|m| m.from() == sq)
    }

    fn choose(&mut self) -> bool {
        let at = self.cursor_sq();
        if self.partial.is_empty() {
            if self.can_start(at) {
                self.partial.push(at);
                return true;
            }
            return false;
        }
        if !self.next_squares().contains(&at) {
            if self.partial.len() == 1 && at == self.partial[0] {
                self.partial.clear();
                return true;
            }
            if self.partial.len() == 1 && self.can_start(at) {
                self.partial = vec![at];
                return true;
            }
            return false;
        }
        self.partial.push(at);
        let done = self.pos.moves(YOU).into_iter().find(|m| m.path() == &self.partial[..]);
        if let Some(m) = done {
            self.apply(&m);
            self.start_thinking();
        }
        true
    }
}

impl Game for Checkers {
    fn key(&mut self, k: GameKey) -> bool {
        if self.over.is_some() {
            if matches!(k, GameKey::Enter | GameKey::Space) {
                self.restart();
                return true;
            }
            return false;
        }
        let (cx, cy) = self.cursor;
        let next = match k {
            GameKey::Left => (cx.saturating_sub(1), cy),
            GameKey::Right => ((cx + 1).min(7), cy),
            GameKey::Up => (cx, cy.saturating_sub(1)),
            GameKey::Down => (cx, (cy + 1).min(7)),
            GameKey::Enter | GameKey::Space if !self.bot_to_move() => return self.choose(),
            GameKey::Backspace if !self.partial.is_empty() => {
                self.partial.clear();
                return true;
            }
            _ => return false,
        };
        let moved = next != self.cursor;
        self.cursor = next;
        moved
    }

    fn tick(&mut self, _dt_ms: u32) -> bool {
        if !self.bot_to_move() {
            return false;
        }
        let Some(t) = self.thinker.as_mut() else {
            self.start_thinking();
            return false;
        };
        let Some(result) = t.try_take() else { return false };
        self.thinker = None;
        match result {
            Some(m) if self.pos.moves(BOT).contains(&m) => {
                self.apply(&m);
                true
            }
            _ => false,
        }
    }

    fn draw(&self, buf: &mut Buffer, area: Rect) {
        view::draw(self, buf, area);
    }

    fn status(&self) -> String {
        match self.over {
            Some((Outcome::Won, _)) => "won".to_string(),
            Some((Outcome::Lost, _)) => "lost".to_string(),
            Some(_) => "draw".to_string(),
            None if self.hist.is_empty() => "–".to_string(),
            None => format!("◐ move {}", self.hist.len() / 2 + 1),
        }
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        if self.over.is_some() {
            vec![("enter", "new game")]
        } else {
            vec![("↑↓←→", "cursor"), ("enter", "pick piece / hop"), ("bksp", "cancel")]
        }
    }

    fn save(&self) -> serde_json::Value {
        json!({
            "board": self.pos.to_text(),
            "turn": self.turn,
            "since": self.since,
            "hist": self.hist,
            "last": self.last.map_or_else(Vec::new, |(a, b)| vec![a, b]),
            "level": self.level,
            "seed": self.seed,
        })
    }

    fn level(&self) -> Level {
        self.level
    }

    /// Applies from the bot's next move.
    fn set_level(&mut self, l: Level) {
        self.level = l;
    }

    fn outcome(&self) -> Option<Outcome> {
        self.over.map(|(o, _)| o)
    }

    fn realtime(&self) -> bool {
        false
    }

    fn moves(&self) -> u32 {
        self.hist.len() as u32
    }

    fn facts(&self) -> Vec<(String, String)> {
        let (y, b) = (self.pos.count(YOU), self.pos.count(BOT));
        let mut facts = vec![
            ("move".to_string(), (self.hist.len() / 2 + 1).to_string()),
            ("pieces".to_string(), format!("you {y} · bot {b}")),
            ("kings".to_string(), format!("you {} · bot {}", self.pos.kings(YOU), self.pos.kings(BOT))),
        ];
        if self.must_capture() {
            facts.push(("capture".to_string(), "forced".to_string()));
        }
        facts
    }
}
