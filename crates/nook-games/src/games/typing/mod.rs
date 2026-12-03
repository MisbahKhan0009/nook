//! Typing race: type the text before the bot does. The clock starts with your first key, the
//! bot starts with you. Wrong characters stay on the line until you backspace them.

mod bot;
mod text;
mod view;

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

use crate::game::{Game, GameKey, Level, Meta, Outcome};
use crate::rng::Rng;
use bot::Bot;

pub fn meta() -> Meta {
    Meta { id: "typing", name: "Typing race", mode: "you vs bot", new, load }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(Typing::fresh(level, seed, 0, 0))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let g: Typing = serde_json::from_value(v.clone()).ok()?;
    g.valid().then(|| Box::new(g) as Box<dyn Game>)
}

/// Words per minute: five characters make a word.
pub(crate) fn wpm(chars: usize, ms: u32) -> u32 {
    if ms == 0 {
        return 0;
    }
    (chars as f64 / 5.0 / (ms as f64 / 60_000.0)).round() as u32
}

/// Share of keystrokes that were right, in percent (100 before the first key).
pub(crate) fn accuracy(keys: u32, errors: u32) -> u32 {
    if keys == 0 { 100 } else { (keys.saturating_sub(errors) * 100 + keys / 2) / keys }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Typing {
    pub text: String,
    pub typed: String,
    /// Character keystrokes so far, and how many of them were wrong when typed.
    pub keys: u32,
    pub errors: u32,
    pub started: bool,
    pub elapsed: u32,
    pub bot: Bot,
    pub result: Option<Outcome>,
    /// Final speed of the finished race, you and the bot.
    pub you_wpm: u32,
    pub bot_wpm: u32,
    pub level: Level,
    pub best_wpm: u32,
    pub wins: u32,
    pub rng: Rng,
}

impl Typing {
    pub(crate) fn fresh(level: Level, seed: u64, best_wpm: u32, wins: u32) -> Typing {
        let mut rng = Rng::new(seed);
        let text = text::pick(level, &mut rng);
        Typing {
            text,
            typed: String::new(),
            keys: 0,
            errors: 0,
            started: false,
            elapsed: 0,
            bot: Bot::new(),
            result: None,
            you_wpm: 0,
            bot_wpm: 0,
            level,
            best_wpm,
            wins,
            rng,
        }
    }

    fn valid(&self) -> bool {
        let (t, y) = (self.text.chars().count(), self.typed.chars().count());
        t > 0 && y <= t && self.bot.pos <= t && self.bot.wrong <= 3 && self.errors <= self.keys
    }

    pub(crate) fn len(&self) -> usize {
        self.text.chars().count()
    }

    /// Characters of the typed line that match the text at the same place.
    pub(crate) fn correct(&self) -> usize {
        self.typed.chars().zip(self.text.chars()).filter(|(a, b)| a == b).count()
    }

    /// Your speed so far (correct characters only).
    pub(crate) fn live_wpm(&self) -> u32 {
        wpm(self.correct(), self.elapsed)
    }

    pub(crate) fn bot_live_wpm(&self) -> u32 {
        wpm(self.bot.pos, self.elapsed)
    }

    fn type_char(&mut self, c: char) -> bool {
        if self.result.is_some() || c.is_control() || self.typed.chars().count() >= self.len() {
            return false;
        }
        self.started = true;
        let at = self.typed.chars().count();
        self.keys += 1;
        if self.text.chars().nth(at) != Some(c) {
            self.errors += 1;
        }
        self.typed.push(c);
        if self.typed == self.text {
            self.you_wpm = wpm(self.len(), self.elapsed);
            self.best_wpm = self.best_wpm.max(self.you_wpm);
            self.wins += 1;
            self.result = Some(Outcome::Won);
        }
        true
    }

    fn restart(&mut self) {
        let seed = self.rng.next_u64();
        *self = Typing::fresh(self.level, seed, self.best_wpm, self.wins);
    }
}

impl Game for Typing {
    fn key(&mut self, k: GameKey) -> bool {
        match k {
            GameKey::Char(c) => self.type_char(c),
            GameKey::Space => self.type_char(' '),
            GameKey::Digit(d) if d < 10 => self.type_char((b'0' + d) as char),
            GameKey::Backspace => {
                self.result.is_none() && self.typed.pop().is_some()
            }
            GameKey::Enter if self.result.is_some() => {
                self.restart();
                true
            }
            GameKey::Tab => {
                self.restart();
                true
            }
            _ => false,
        }
    }

    fn tick(&mut self, dt_ms: u32) -> bool {
        if !self.started || self.result.is_some() {
            return false;
        }
        self.elapsed = self.elapsed.saturating_add(dt_ms);
        let mut rng = self.rng.clone();
        let len = self.len();
        let done = bot::advance(&mut self.bot, self.level, len, dt_ms, &mut rng);
        self.rng = rng;
        if done {
            self.bot_wpm = wpm(self.len(), self.elapsed);
            self.result = Some(Outcome::Lost);
        }
        true
    }

    fn draw(&self, buf: &mut ratatui::buffer::Buffer, area: ratatui::layout::Rect) {
        view::draw(self, buf, area);
    }

    fn status(&self) -> String {
        if self.best_wpm == 0 { "–".to_string() } else { format!("best {} wpm", self.best_wpm) }
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        vec![("type", "the text"), ("⌫", "fix a typo"), ("tab", "new text")]
    }

    fn save(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }

    fn level(&self) -> Level {
        self.level
    }

    /// Applies from the next text; the running race keeps its bot speed.
    fn set_level(&mut self, l: Level) {
        self.level = l;
    }

    fn outcome(&self) -> Option<Outcome> {
        self.result
    }

    fn realtime(&self) -> bool {
        true
    }

    fn moves(&self) -> u32 {
        self.keys
    }

    fn facts(&self) -> Vec<(String, String)> {
        let you = if self.result.is_some() { self.you_wpm.max(self.live_wpm()) } else { self.live_wpm() };
        let bot = if self.bot_wpm > 0 { self.bot_wpm } else { self.bot_live_wpm() };
        vec![
            ("you".to_string(), format!("{you} wpm · acc {}%", accuracy(self.keys, self.errors))),
            ("bot".to_string(), format!("{bot} wpm (target {})", bot::target_wpm(self.level))),
            ("text".to_string(), format!("{} words", self.text.split(' ').count())),
            ("wins".to_string(), self.wins.to_string()),
        ]
    }
}
