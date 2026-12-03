//! Tycoon: a property-trading board game (Monopoly-like, all names and cards original). You
//! (green) against three bots. Roll, buy streets, collect rent, build evenly on full colour
//! sets, buy streets from bots, bankrupt everyone else. After `MAX_ROUNDS` the richest wins.
//! Layout: `board` (squares and cards), `rules` (turn logic), `bot`, `view`.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde::{Deserialize, Serialize};

use crate::game::{Game, GameKey, Level, Meta, Outcome};
use crate::rng::Rng;

mod board;
mod bot;
mod rules;
#[cfg(test)]
mod tests;
mod view;

use board::{CARD_COUNT, Kind, SQUARE_COUNT, SQUARES, START_CASH};

/// Time a bot waits before each of its steps (roll, buy decision, build, end turn).
const BOT_DELAY_MS: u32 = 450;
const LOG_MAX: usize = 6;
/// Round limit: the richest player wins then, so a game cannot run forever.
const MAX_ROUNDS: u32 = 150;
const PLAYERS: usize = 4;
pub const NAMES: [&str; 4] = ["you", "amber", "red", "blue"];

pub fn meta() -> Meta {
    Meta { id: "tycoon", name: "Property tycoon", mode: "you vs 3 bots", new, load }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(Tycoon::fresh(level, seed, PLAYERS))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let g: Tycoon = serde_json::from_value(v.clone()).ok()?;
    g.valid().then(|| Box::new(g) as Box<dyn Game>)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Phase {
    /// The player on turn has to roll.
    Roll,
    /// Landed on a free street: buy or pass.
    Buy,
    /// Rolled and landed: build, trade, then end the turn.
    Manage,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct LogEntry {
    p: u8,
    text: String,
}

/// The human's open offer to buy square `sq` from its owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Trade {
    sq: u8,
    offer: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Tycoon {
    cash: Vec<i32>,
    pos: Vec<u8>,
    /// -1 free, otherwise failed attempts to get out of the lockup (0..=2).
    jail: Vec<i8>,
    out: Vec<bool>,
    /// Owner of each square, -1 for none.
    owner: Vec<i8>,
    houses: Vec<u8>,
    turn: u8,
    phase: Phase,
    dice: (u8, u8),
    /// Doubles rolled in a row this turn.
    doubles: u8,
    /// The last roll was a double: the same player rolls again after managing.
    again: bool,
    round: u32,
    winner: Option<u8>,
    moves: u32,
    acc: u32,
    log: Vec<LogEntry>,
    level: Level,
    rng: Rng,
    deck: Vec<u8>,
    deck_pos: u8,
    /// Which buildable street the human's build key targets.
    pick: u8,
    trade: Option<Trade>,
}

impl Tycoon {
    fn fresh(level: Level, seed: u64, players: usize) -> Tycoon {
        let mut rng = Rng::new(seed);
        let mut deck: Vec<u8> = (0..CARD_COUNT as u8).collect();
        rng.shuffle(&mut deck);
        Tycoon {
            cash: vec![START_CASH; players],
            pos: vec![0; players],
            jail: vec![-1; players],
            out: vec![false; players],
            owner: vec![-1; SQUARE_COUNT],
            houses: vec![0; SQUARE_COUNT],
            turn: 0,
            phase: Phase::Roll,
            dice: (0, 0),
            doubles: 0,
            again: false,
            round: 1,
            winner: None,
            moves: 0,
            acc: 0,
            log: Vec::new(),
            level,
            rng,
            deck,
            deck_pos: 0,
            pick: 0,
            trade: None,
        }
    }

    fn n(&self) -> usize {
        self.pos.len()
    }

    fn valid(&self) -> bool {
        let n = self.n();
        let mut deck = self.deck.clone();
        deck.sort_unstable();
        let squares_ok = (0..SQUARE_COUNT).all(|i| {
            let o = self.owner[i];
            let owned_ok = o == -1 || (board::buyable(i) && (0..n as i8).contains(&o));
            let h_ok = self.houses[i] <= board::MAX_HOUSES
                && (self.houses[i] == 0 || matches!(SQUARES[i].kind, Kind::Prop { .. }));
            owned_ok && h_ok
        });
        (2..=PLAYERS).contains(&n)
            && self.cash.len() == n
            && self.jail.len() == n
            && self.out.len() == n
            && self.owner.len() == SQUARE_COUNT
            && self.houses.len() == SQUARE_COUNT
            && self.pos.iter().all(|&p| (p as usize) < SQUARE_COUNT)
            && self.jail.iter().all(|&j| (-1..=2).contains(&j))
            && self.cash.iter().all(|&c| c >= 0)
            && squares_ok
            && (self.turn as usize) < n
            && (self.winner.is_some() || !self.out[self.turn as usize])
            && self.winner.is_none_or(|w| (w as usize) < n)
            && deck == (0..CARD_COUNT as u8).collect::<Vec<u8>>()
            && (self.deck_pos as usize) < CARD_COUNT
            && self.dice.0 <= 6
            && self.dice.1 <= 6
            && self.doubles <= 2
            && self.log.len() <= LOG_MAX
            && self.log.iter().all(|l| (l.p as usize) < n)
            && self
                .trade
                .is_none_or(|t| (t.sq as usize) < SQUARE_COUNT && board::buyable(t.sq as usize))
            && (self.phase != Phase::Buy || board::buyable(self.pos[self.turn as usize] as usize))
    }

    fn human_turn(&self) -> bool {
        self.winner.is_none() && self.turn == 0
    }

    fn color_prop(&self, p: usize) -> Vec<usize> {
        (0..SQUARE_COUNT).filter(|&i| self.owner[i] == p as i8).collect()
    }
}

impl Game for Tycoon {
    fn key(&mut self, k: GameKey) -> bool {
        if !self.human_turn() {
            return false;
        }
        match (self.phase, k) {
            (Phase::Roll, GameKey::Space | GameKey::Enter) => {
                self.roll();
                true
            }
            (Phase::Buy, GameKey::Char('b')) => self.buy(),
            (Phase::Buy, GameKey::Char('s')) => {
                self.pass_buy();
                true
            }
            (Phase::Manage, GameKey::Space | GameKey::Enter) => {
                self.end_turn();
                true
            }
            (Phase::Manage, GameKey::Tab) => {
                self.pick = self.pick.wrapping_add(1) % 64;
                true
            }
            (Phase::Manage, GameKey::Char('u')) => self.human_build(),
            (Phase::Manage, GameKey::Char('t')) => self.cycle_trade(),
            (Phase::Manage, GameKey::Up) => self.nudge_offer(10),
            (Phase::Manage, GameKey::Down) => self.nudge_offer(-10),
            (Phase::Manage, GameKey::Char('y')) => self.propose(),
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
            (None, _) => format!("◐ round {}", self.round),
        }
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        vec![
            ("space", "roll / end turn"),
            ("b", "buy"),
            ("s", "pass"),
            ("tab u", "pick, build"),
            ("t ↑↓ y", "trade: pick, offer, send"),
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
        self.winner.map(|w| if w == 0 { Outcome::Won } else { Outcome::Lost })
    }

    fn realtime(&self) -> bool {
        false
    }

    fn moves(&self) -> u32 {
        self.moves
    }

    fn facts(&self) -> Vec<(String, String)> {
        let mut v = vec![
            ("round".to_string(), self.round.to_string()),
            ("cash".to_string(), format!("${}", self.cash[0])),
            ("net worth".to_string(), format!("${}", self.net_worth(0))),
        ];
        let mine: Vec<&str> = self.color_prop(0).iter().map(|&i| SQUARES[i].name).collect();
        v.push((
            "owned".to_string(),
            if mine.is_empty() { "none".to_string() } else { mine.join(", ") },
        ));
        for p in 1..self.n() {
            let value =
                if self.out[p] { "bankrupt".to_string() } else { format!("${}", self.cash[p]) };
            v.push((NAMES[p].to_string(), value));
        }
        v
    }
}
