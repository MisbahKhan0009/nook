//! Codebreaker, a Mastermind-like: 4 pegs, 10 guesses, black/white feedback. Two modes
//! (`Tab`): you guess the bot's code, or you set a code and the bot guesses it with Knuth's
//! minimax algorithm (6 colours, repeats allowed, never more than 5 guesses).

mod rules;
#[cfg(test)]
mod tests;
mod view;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde::{Deserialize, Serialize};

use crate::game::{Game, GameKey, Level, Meta, Outcome};
use crate::rng::Rng;
use rules::{Code, Feedback, MAX_GUESSES, PEGS};

pub fn meta() -> Meta {
    Meta {
        id: "codebreaker",
        name: "Codebreaker",
        mode: "you guess or bot guesses",
        new,
        load,
    }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(Codebreaker::fresh(level, seed))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let mut g: Codebreaker = serde_json::from_value(v.clone()).ok()?;
    g.rebuild()?;
    Some(Box::new(g))
}

/// Milliseconds between the bot's guesses, so you can watch it think.
const BOT_PAUSE_MS: u32 = 700;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Mode {
    /// You guess the bot's code.
    You,
    /// The bot guesses your code.
    Bot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Phase {
    /// Bot mode: you are entering your secret code.
    Setup,
    Play,
    Done,
}

/// (colours, repeats allowed, hints allowed) for a level in "you guess" mode.
fn params(level: Level) -> (u8, bool, u8) {
    match level {
        Level::Easy => (5, false, 2),
        Level::Normal => (6, false, 0),
        Level::Hard => (8, true, 0),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Codebreaker {
    mode: Mode,
    phase: Phase,
    colours: u8,
    dups: bool,
    /// The bot's code (You mode) or your code (Bot mode).
    secret: Code,
    guesses: Vec<(Code, Feedback)>,
    /// The code being entered (your guess, or your secret in Setup).
    cur: Vec<Option<u8>>,
    pos: usize,
    revealed: Vec<bool>,
    hints_left: u8,
    result: Option<Outcome>,
    wins: u32,
    losses: u32,
    bot_games: u32,
    bot_guess_total: u32,
    acc: u32,
    level: Level,
    rng: Rng,
    /// Codes the bot still thinks possible (rebuilt from the guesses on load).
    #[serde(skip)]
    cands: Vec<Code>,
}

impl Codebreaker {
    fn fresh(level: Level, seed: u64) -> Codebreaker {
        let mut g = Codebreaker {
            mode: Mode::You,
            phase: Phase::Play,
            colours: 6,
            dups: false,
            secret: [0; PEGS],
            guesses: Vec::new(),
            cur: vec![None; PEGS],
            pos: 0,
            revealed: vec![false; PEGS],
            hints_left: 0,
            result: None,
            wins: 0,
            losses: 0,
            bot_games: 0,
            bot_guess_total: 0,
            acc: 0,
            level,
            rng: Rng::new(seed),
            cands: Vec::new(),
        };
        g.new_round(Mode::You);
        g
    }

    fn new_round(&mut self, mode: Mode) {
        self.mode = mode;
        self.guesses.clear();
        self.cur = vec![None; PEGS];
        self.pos = 0;
        self.revealed = vec![false; PEGS];
        self.result = None;
        self.acc = 0;
        match mode {
            Mode::You => {
                let (colours, dups, hints) = params(self.level);
                (self.colours, self.dups, self.hints_left) = (colours, dups, hints);
                self.secret = self.random_code();
                self.phase = Phase::Play;
                self.cands.clear();
            }
            Mode::Bot => {
                (self.colours, self.dups, self.hints_left) = (6, true, 0);
                self.secret = [0; PEGS];
                self.phase = Phase::Setup;
                self.cands = rules::all_codes(6, true);
            }
        }
    }

    fn random_code(&mut self) -> Code {
        let mut code = [0u8; PEGS];
        if self.dups {
            for p in code.iter_mut() {
                *p = self.rng.range(0, self.colours as i64) as u8;
            }
        } else {
            let mut pool: Vec<u8> = (0..self.colours).collect();
            self.rng.shuffle(&mut pool);
            code.copy_from_slice(&pool[..PEGS]);
        }
        code
    }

    /// After loading: check the data and rebuild the bot's candidate list.
    fn rebuild(&mut self) -> Option<()> {
        let ok_code = |c: &Code, n: u8| c.iter().all(|&p| p < n);
        if !(PEGS as u8..=8).contains(&self.colours)
            || self.cur.len() != PEGS
            || self.revealed.len() != PEGS
            || self.pos >= PEGS
            || self.guesses.len() > MAX_GUESSES
            || self.cur.iter().flatten().any(|&p| p >= self.colours)
            || self.hints_left > 2
            || (self.mode == Mode::Bot && (self.colours != 6 || !self.dups))
        {
            return None;
        }
        let secret_known = self.mode == Mode::You || self.phase != Phase::Setup;
        if secret_known && !ok_code(&self.secret, self.colours) {
            return None;
        }
        if secret_known
            && !self.dups
            && (0..PEGS).any(|i| self.secret[..i].contains(&self.secret[i]))
        {
            return None;
        }
        if self.phase == Phase::Setup && (!self.guesses.is_empty() || self.mode == Mode::You) {
            return None;
        }
        for (code, fb) in &self.guesses {
            if !ok_code(code, self.colours)
                || (secret_known && rules::score(&self.secret, code) != *fb)
            {
                return None;
            }
        }
        self.cands.clear();
        if self.mode == Mode::Bot {
            self.cands = rules::all_codes(6, true);
            for (code, fb) in &self.guesses {
                rules::narrow(&mut self.cands, code, *fb);
            }
        }
        Some(())
    }

    fn full(&self) -> Option<Code> {
        let mut code = [0u8; PEGS];
        for (slot, c) in code.iter_mut().zip(&self.cur) {
            *slot = (*c)?;
        }
        Some(code)
    }

    /// Record a guess against the secret and settle the round if it is over.
    fn push_guess(&mut self, code: Code) {
        let fb = rules::score(&self.secret, &code);
        self.guesses.push((code, fb));
        if fb.0 as usize == PEGS {
            self.phase = Phase::Done;
            match self.mode {
                Mode::You => {
                    self.wins += 1;
                    self.result = Some(Outcome::Won);
                }
                Mode::Bot => {
                    self.bot_games += 1;
                    self.bot_guess_total += self.guesses.len() as u32;
                    self.result = Some(Outcome::Score(self.guesses.len() as u64));
                }
            }
        } else if self.guesses.len() >= MAX_GUESSES {
            self.phase = Phase::Done;
            self.losses += 1;
            self.result = Some(Outcome::Lost);
        }
    }

    fn bot_move(&mut self) {
        let all = rules::all_codes(6, true);
        let guess = rules::knuth_guess(&self.cands, &all);
        self.push_guess(guess);
        if let Some(&(code, fb)) = self.guesses.last() {
            rules::narrow(&mut self.cands, &code, fb);
        }
    }

    fn edit(&mut self, k: GameKey) -> bool {
        let n = self.colours;
        match k {
            GameKey::Left if self.pos > 0 => self.pos -= 1,
            GameKey::Right if self.pos + 1 < PEGS => self.pos += 1,
            GameKey::Up | GameKey::Down => {
                let slot = &mut self.cur[self.pos];
                *slot = Some(match (*slot, k == GameKey::Up) {
                    (None, true) => 0,
                    (None, false) => n - 1,
                    (Some(c), true) => (c + 1) % n,
                    (Some(c), false) => (c + n - 1) % n,
                });
            }
            GameKey::Digit(d) if d >= 1 && d <= n => {
                self.cur[self.pos] = Some(d - 1);
                self.pos = (self.pos + 1).min(PEGS - 1);
            }
            GameKey::Backspace => {
                if self.cur[self.pos].is_none() && self.pos > 0 {
                    self.pos -= 1;
                }
                self.cur[self.pos] = None;
            }
            GameKey::Enter | GameKey::Space => return self.submit(),
            _ => return false,
        }
        true
    }

    fn submit(&mut self) -> bool {
        let Some(code) = self.full() else {
            return false;
        };
        self.cur = vec![None; PEGS];
        self.pos = 0;
        match self.phase {
            Phase::Setup => {
                self.secret = code;
                self.phase = Phase::Play;
            }
            _ => self.push_guess(code),
        }
        true
    }

    fn hint(&mut self) -> bool {
        if self.mode != Mode::You || self.phase != Phase::Play || self.hints_left == 0 {
            return false;
        }
        let hidden: Vec<usize> = (0..PEGS).filter(|&i| !self.revealed[i]).collect();
        if hidden.is_empty() {
            return false;
        }
        let i = hidden[self.rng.range(0, hidden.len() as i64) as usize];
        self.revealed[i] = true;
        self.hints_left -= 1;
        true
    }
}

impl Game for Codebreaker {
    fn key(&mut self, k: GameKey) -> bool {
        if k == GameKey::Tab {
            let other = if self.mode == Mode::You {
                Mode::Bot
            } else {
                Mode::You
            };
            self.new_round(other);
            return true;
        }
        match self.phase {
            Phase::Done => {
                if matches!(k, GameKey::Enter | GameKey::Space) {
                    self.new_round(self.mode);
                    return true;
                }
                false
            }
            Phase::Setup => self.edit(k),
            Phase::Play if self.mode == Mode::You => {
                if k == GameKey::Char('h') {
                    self.hint()
                } else {
                    self.edit(k)
                }
            }
            Phase::Play => false,
        }
    }

    fn tick(&mut self, dt_ms: u32) -> bool {
        if self.mode != Mode::Bot || self.phase != Phase::Play {
            return false;
        }
        self.acc = self.acc.saturating_add(dt_ms);
        if self.acc < BOT_PAUSE_MS {
            return false;
        }
        self.acc = 0;
        self.bot_move();
        true
    }

    fn draw(&self, buf: &mut Buffer, area: Rect) {
        view::draw(self, buf, area);
    }

    fn status(&self) -> String {
        match (self.phase, self.result) {
            (_, Some(Outcome::Won)) => format!("won in {}", self.guesses.len()),
            (_, Some(Outcome::Lost)) => "lost".to_string(),
            (_, Some(Outcome::Score(n))) => format!("bot: {n} guesses"),
            _ if self.guesses.is_empty() => "–".to_string(),
            _ => format!("◐ guess {}/{}", self.guesses.len(), MAX_GUESSES),
        }
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        let mut h = match (self.mode, self.phase) {
            (_, Phase::Done) => vec![("enter", "new round")],
            (Mode::Bot, Phase::Play) => Vec::new(),
            (Mode::Bot, Phase::Setup) => {
                vec![
                    ("1-6", "pick colour"),
                    ("←→", "slot"),
                    ("enter", "lock in code"),
                ]
            }
            (Mode::You, _) => vec![("1-8", "pick colour"), ("↑↓", "cycle"), ("enter", "guess")],
        };
        if self.mode == Mode::You && self.hints_left > 0 && self.phase == Phase::Play {
            h.push(("h", "hint"));
        }
        h.push((
            "tab",
            if self.mode == Mode::You {
                "bot guesses"
            } else {
                "you guess"
            },
        ));
        h
    }

    fn save(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }

    fn level(&self) -> Level {
        self.level
    }

    /// Applies from the next round; the current round keeps its colours.
    fn set_level(&mut self, l: Level) {
        self.level = l;
    }

    fn outcome(&self) -> Option<Outcome> {
        self.result
    }

    fn realtime(&self) -> bool {
        false
    }

    fn moves(&self) -> u32 {
        self.guesses.len() as u32
    }

    fn facts(&self) -> Vec<(String, String)> {
        let mode = if self.mode == Mode::You {
            "you guess"
        } else {
            "bot guesses"
        };
        let mut f = vec![
            ("mode".to_string(), mode.to_string()),
            (
                "code".to_string(),
                format!(
                    "{} colours, {}",
                    self.colours,
                    if self.dups { "repeats" } else { "no repeats" }
                ),
            ),
            (
                "guesses".to_string(),
                format!("{}/{}", self.guesses.len(), MAX_GUESSES),
            ),
            (
                "record".to_string(),
                format!("{}W {}L", self.wins, self.losses),
            ),
        ];
        if self.mode == Mode::Bot {
            f.push((
                "bot knows".to_string(),
                format!("{} possible", self.cands.len()),
            ));
            if self.bot_games > 0 {
                let avg = self.bot_guess_total as f64 / self.bot_games as f64;
                f.push(("bot average".to_string(), format!("{avg:.1} guesses")));
            }
        } else if self.hints_left > 0 {
            f.push(("hints left".to_string(), self.hints_left.to_string()));
        }
        f
    }
}
