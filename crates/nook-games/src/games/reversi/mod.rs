//! Reversi: you (black, first) against a bot (white). Rules on bitboards in `rules.rs`, the bot
//! in `bot.rs` (on a `Thinker`, polled from `tick`), drawing in `view.rs`.
//!
//! Keys: arrows move the cursor, Enter/Space plays the square under the cursor if it is legal
//! (legal squares are marked), Enter starts a new game when it is over. A side with no legal
//! move passes automatically.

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
use rules::{BOT, PASS, YOU, count, legal, name, parse_square, play};

const MAX_PLIES: usize = 200;

pub fn meta() -> Meta {
    Meta { id: "reversi", name: "Reversi", mode: "you vs bot", new, load }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(Reversi::fresh(level, seed))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let mut g = Reversi::from_save(v)?;
    g.start_thinking();
    Some(Box::new(g))
}

pub(super) struct Reversi {
    /// Your discs (black) and the bot's (white).
    pub you: u64,
    pub bot: u64,
    pub turn: i8,
    /// `(side, square)`; square `PASS` marks a pass.
    pub hist: Vec<(i8, u8)>,
    level: Level,
    seed: u64,
    pub cursor: (u8, u8),
    pub over: Option<(Outcome, String)>,
    thinker: Option<Thinker<Option<u8>>>,
    /// Test hook: `(max depth, ms)` replacing the level's limits.
    #[cfg(test)]
    cap: Option<(i32, u64)>,
}

impl Reversi {
    fn fresh(level: Level, seed: u64) -> Reversi {
        let (you, bot) = rules::start();
        Self::from_parts(level, seed, you, bot, YOU)
    }

    fn from_parts(level: Level, seed: u64, you: u64, bot: u64, turn: i8) -> Reversi {
        let mut g = Reversi {
            you,
            bot,
            turn,
            hist: Vec::new(),
            level,
            seed,
            cursor: (3, 2),
            over: None,
            thinker: None,
            #[cfg(test)]
            cap: None,
        };
        g.over = g.judge();
        g
    }

    fn from_save(v: &serde_json::Value) -> Option<Reversi> {
        let level: Level = serde_json::from_value(v.get("level")?.clone()).ok()?;
        let seed = v.get("seed")?.as_u64()?;
        let you = u64::from_str_radix(v.get("you")?.as_str()?, 16).ok()?;
        let bot = u64::from_str_radix(v.get("bot")?.as_str()?, 16).ok()?;
        if you & bot != 0 {
            return None;
        }
        let turn = match v.get("turn")?.as_i64()? {
            1 => YOU,
            -1 => BOT,
            _ => return None,
        };
        let list = v.get("moves")?.as_array()?;
        if list.len() > MAX_PLIES {
            return None;
        }
        let mut hist = Vec::new();
        for item in list {
            let s = item.as_str()?;
            let side = match s.chars().next()? {
                'y' => YOU,
                'b' => BOT,
                _ => return None,
            };
            hist.push((side, parse_square(s.get(1..)?)?));
        }
        let mut g = Self::from_parts(level, seed, you, bot, turn);
        g.hist = hist;
        Some(g)
    }

    fn mine(&self, side: i8) -> (u64, u64) {
        if side == YOU { (self.you, self.bot) } else { (self.bot, self.you) }
    }

    /// Your legal squares as a bitboard (empty while it is not your turn).
    pub fn your_moves(&self) -> u64 {
        if self.turn == YOU && self.over.is_none() { legal(self.you, self.bot) } else { 0 }
    }

    fn judge(&self) -> Option<(Outcome, String)> {
        if legal(self.you, self.bot) != 0 || legal(self.bot, self.you) != 0 {
            return None;
        }
        let (y, b) = (count(self.you), count(self.bot));
        let o = match y.cmp(&b) {
            std::cmp::Ordering::Greater => Outcome::Won,
            std::cmp::Ordering::Less => Outcome::Lost,
            std::cmp::Ordering::Equal => Outcome::Draw,
        };
        Some((o, format!("{y}–{b}")))
    }

    /// Play `sq` for the side to move, then handle a forced pass of the other side.
    fn apply(&mut self, sq: u8) {
        let side = self.turn;
        let (me, opp) = self.mine(side);
        let (me, opp) = play(me, opp, sq);
        if side == YOU {
            (self.you, self.bot) = (me, opp);
        } else {
            (self.bot, self.you) = (me, opp);
        }
        self.hist.push((side, sq));
        self.turn = -side;
        self.over = self.judge();
        if self.over.is_none() {
            let (n, o) = self.mine(self.turn);
            if legal(n, o) == 0 {
                self.hist.push((self.turn, PASS));
                self.turn = side;
            }
        }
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
        let (me, opp) = (self.bot, self.you);
        let seed = self.seed ^ (self.hist.len() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.thinker =
            Some(Thinker::spawn(move |cancel| bot::best_move(me, opp, lim, seed, cancel)));
    }

    fn restart(&mut self) {
        let seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *self = Self::fresh(self.level, seed);
    }

    /// Discs placed so far (passes do not count), i.e. the number of the move being played.
    pub fn move_no(&self) -> usize {
        self.hist.iter().filter(|(_, s)| *s != PASS).count() + 1
    }

    pub fn cursor_sq(&self) -> u8 {
        self.cursor.1 * 8 + self.cursor.0
    }
}

impl Game for Reversi {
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
            GameKey::Enter | GameKey::Space => {
                if self.your_moves() & (1u64 << self.cursor_sq()) == 0 {
                    return false;
                }
                self.apply(self.cursor_sq());
                self.start_thinking();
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
            Some(sq) if legal(self.bot, self.you) & (1u64 << sq) != 0 => {
                self.apply(sq);
                // After a pass of yours the bot moves again.
                self.start_thinking();
                true
            }
            _ => false,
        }
    }

    fn draw(&self, buf: &mut Buffer, area: Rect) {
        view::draw(self, buf, area);
    }

    fn status(&self) -> String {
        match &self.over {
            Some((Outcome::Won, _)) => "won".to_string(),
            Some((Outcome::Lost, _)) => "lost".to_string(),
            Some(_) => "draw".to_string(),
            None if self.hist.is_empty() => "–".to_string(),
            None => format!("◐ move {}", self.move_no()),
        }
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        if self.over.is_some() {
            vec![("enter", "new game")]
        } else {
            vec![("↑↓←→", "cursor"), ("enter", "place disc")]
        }
    }

    fn save(&self) -> serde_json::Value {
        let moves: Vec<String> = self
            .hist
            .iter()
            .map(|(side, sq)| format!("{}{}", if *side == YOU { 'y' } else { 'b' }, name(*sq)))
            .collect();
        json!({
            "you": format!("{:016x}", self.you),
            "bot": format!("{:016x}", self.bot),
            "turn": self.turn,
            "moves": moves,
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
        self.over.as_ref().map(|(o, _)| *o)
    }

    fn realtime(&self) -> bool {
        false
    }

    fn moves(&self) -> u32 {
        self.hist.len() as u32
    }

    fn facts(&self) -> Vec<(String, String)> {
        let (y, b) = (count(self.you), count(self.bot));
        let mut facts = vec![
            ("move".to_string(), self.move_no().to_string()),
            ("discs".to_string(), format!("you {y} · bot {b}")),
            ("empty".to_string(), (64 - y - b).to_string()),
        ];
        if self.turn == YOU && self.over.is_none() {
            facts.push(("your moves".to_string(), count(self.your_moves()).to_string()));
        }
        facts
    }
}
