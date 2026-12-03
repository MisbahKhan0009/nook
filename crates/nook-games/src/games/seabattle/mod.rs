//! Sea Battle (Battleship-like): 10x10, the standard fleet, auto or manual placement, shots
//! alternate. Turn-based: `tick` only paces the bot's replies.

mod bot;
pub(crate) mod rules;
mod view;

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

use crate::game::{Game, GameKey, Level, Meta, Outcome};
use crate::rng::Rng;
use rules::{FLEET, Fleet, N, Shot, Ship};

/// Pause before the bot answers, so its shot is visible.
const BOT_WAIT_MS: u32 = 600;

pub fn meta() -> Meta {
    Meta { id: "seabattle", name: "Sea Battle", mode: "you vs bot", new, load }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(SeaBattle::fresh(level, seed, 0, 0))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let g: SeaBattle = serde_json::from_value(v.clone()).ok()?;
    g.valid().then(|| Box::new(g) as Box<dyn Game>)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Phase {
    Place,
    Play,
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Turn {
    You,
    Bot,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct SeaBattle {
    pub mine: Fleet,
    pub theirs: Fleet,
    pub phase: Phase,
    pub turn: Turn,
    /// Cursor: the ship's top-left while placing, the target while playing.
    pub cx: usize,
    pub cy: usize,
    pub horiz: bool,
    pub level: Level,
    pub wait: u32,
    pub my_shots: u32,
    pub bot_shots: u32,
    pub msg: String,
    pub result: Option<Outcome>,
    pub wins: u32,
    /// Fewest shots needed for a win so far (0 = none yet).
    pub best: u32,
    pub rng: Rng,
}

impl SeaBattle {
    pub(crate) fn fresh(level: Level, seed: u64, wins: u32, best: u32) -> SeaBattle {
        let mut rng = Rng::new(seed);
        let theirs = Fleet::random(&mut rng);
        SeaBattle {
            mine: Fleet::empty(),
            theirs,
            phase: Phase::Place,
            turn: Turn::You,
            cx: 0,
            cy: 0,
            horiz: true,
            level,
            wait: 0,
            my_shots: 0,
            bot_shots: 0,
            msg: String::new(),
            result: None,
            wins,
            best,
            rng,
        }
    }

    fn valid(&self) -> bool {
        let full = self.mine.ships.len() == FLEET.len();
        self.mine.valid()
            && self.theirs.valid()
            && self.theirs.ships.len() == FLEET.len()
            && self.cx < N
            && self.cy < N
            && match self.phase {
                Phase::Place => !full,
                _ => full,
            }
    }

    /// The ship being placed (manual placement), at the cursor.
    pub(crate) fn pending(&self) -> Option<Ship> {
        let len = FLEET.get(self.mine.ships.len())?.0;
        Some(Ship { len, x: self.cx, y: self.cy, horiz: self.horiz })
    }

    fn clamp_cursor(&mut self) {
        if self.phase == Phase::Place {
            if let Some(s) = self.pending() {
                let (mx, my) = if s.horiz { (N - s.len, N - 1) } else { (N - 1, N - s.len) };
                self.cx = self.cx.min(mx);
                self.cy = self.cy.min(my);
            }
        }
    }

    fn start_play(&mut self) {
        self.phase = Phase::Play;
        self.turn = Turn::You;
        self.cx = N / 2;
        self.cy = N / 2;
        self.msg = "fire at the enemy waters".to_string();
    }

    fn move_cursor(&mut self, dx: i32, dy: i32) -> bool {
        let nx = (self.cx as i32 + dx).clamp(0, N as i32 - 1) as usize;
        let ny = (self.cy as i32 + dy).clamp(0, N as i32 - 1) as usize;
        let before = (self.cx, self.cy);
        (self.cx, self.cy) = (nx, ny);
        self.clamp_cursor();
        (self.cx, self.cy) != before
    }

    fn place_key(&mut self, k: GameKey) -> bool {
        match k {
            GameKey::Space | GameKey::Char('r') => {
                self.horiz = !self.horiz;
                self.clamp_cursor();
                true
            }
            GameKey::Enter => {
                let Some(s) = self.pending() else { return false };
                if !self.mine.can_place(&s) {
                    self.msg = "ships cannot overlap".to_string();
                    return true;
                }
                self.mine.ships.push(s);
                self.msg.clear();
                if self.mine.ships.len() == FLEET.len() {
                    self.start_play();
                } else {
                    self.clamp_cursor();
                }
                true
            }
            GameKey::Char('a') => {
                let mut rng = self.rng.clone();
                self.mine.fill_random(&mut rng);
                self.rng = rng;
                self.start_play();
                true
            }
            GameKey::Backspace => self.mine.ships.pop().is_some(),
            _ => false,
        }
    }

    fn fire_at_enemy(&mut self) -> bool {
        if self.turn != Turn::You {
            return false;
        }
        let Some(shot) = self.theirs.fire(self.cx, self.cy) else {
            return false;
        };
        self.my_shots += 1;
        self.msg = describe("you", shot);
        if self.theirs.all_sunk() {
            self.finish(Outcome::Won);
        } else {
            self.turn = Turn::Bot;
            self.wait = 0;
        }
        true
    }

    fn bot_fire(&mut self) {
        let mut rng = self.rng.clone();
        let (x, y) = bot::pick(&self.mine, self.level, &mut rng);
        self.rng = rng;
        let Some(shot) = self.mine.fire(x, y) else { return };
        self.bot_shots += 1;
        self.msg = describe("bot", shot);
        if self.mine.all_sunk() {
            self.finish(Outcome::Lost);
        } else {
            self.turn = Turn::You;
        }
    }

    fn finish(&mut self, o: Outcome) {
        self.phase = Phase::Over;
        self.result = Some(o);
        if o == Outcome::Won {
            self.wins += 1;
            self.best = if self.best == 0 { self.my_shots } else { self.best.min(self.my_shots) };
        }
    }
}

fn describe(who: &str, shot: Shot) -> String {
    match shot {
        Shot::Miss => format!("{who}: miss"),
        Shot::Hit => format!("{who}: hit"),
        Shot::Sunk(i) => format!("{who}: sank the {}", FLEET[i].1),
    }
}

impl Game for SeaBattle {
    fn key(&mut self, k: GameKey) -> bool {
        let (dx, dy) = match k {
            GameKey::Up | GameKey::Char('w') => (0, -1),
            GameKey::Down | GameKey::Char('s') => (0, 1),
            GameKey::Left => (-1, 0),
            GameKey::Right => (1, 0),
            _ => (0, 0),
        };
        match self.phase {
            Phase::Place => {
                if (dx, dy) != (0, 0) {
                    return self.move_cursor(dx, dy);
                }
                self.place_key(k)
            }
            Phase::Play => {
                if (dx, dy) != (0, 0) {
                    return self.move_cursor(dx, dy);
                }
                matches!(k, GameKey::Enter | GameKey::Space) && self.fire_at_enemy()
            }
            Phase::Over => {
                if !matches!(k, GameKey::Enter | GameKey::Space) {
                    return false;
                }
                let seed = self.rng.next_u64();
                *self = SeaBattle::fresh(self.level, seed, self.wins, self.best);
                true
            }
        }
    }

    fn tick(&mut self, dt_ms: u32) -> bool {
        if self.phase != Phase::Play || self.turn != Turn::Bot {
            return false;
        }
        self.wait = self.wait.saturating_add(dt_ms);
        if self.wait < BOT_WAIT_MS {
            return false;
        }
        self.wait = 0;
        self.bot_fire();
        true
    }

    fn draw(&self, buf: &mut ratatui::buffer::Buffer, area: ratatui::layout::Rect) {
        view::draw(self, buf, area);
    }

    fn status(&self) -> String {
        match (self.phase, self.result) {
            (Phase::Place, _) => "–".to_string(),
            (Phase::Play, _) => format!("◐ shot {}", self.my_shots),
            (Phase::Over, Some(Outcome::Won)) => format!("won in {}", self.my_shots),
            (Phase::Over, _) => "lost".to_string(),
        }
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        match self.phase {
            Phase::Place => vec![
                ("↑↓←→", "move ship"),
                ("space", "rotate"),
                ("enter", "place"),
                ("a", "auto place"),
                ("⌫", "undo"),
            ],
            Phase::Play => vec![("↑↓←→", "aim"), ("enter", "fire")],
            Phase::Over => vec![("enter", "new game")],
        }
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
        self.result
    }

    fn realtime(&self) -> bool {
        false
    }

    fn moves(&self) -> u32 {
        self.my_shots + self.bot_shots
    }

    fn facts(&self) -> Vec<(String, String)> {
        let hits = self.theirs.shots.iter().filter(|&&s| s == 2).count();
        vec![
            ("your ships".to_string(), format!("{} afloat", self.mine.afloat())),
            ("enemy ships".to_string(), format!("{} afloat", self.theirs.afloat())),
            ("shots".to_string(), format!("{} · {} hits", self.my_shots, hits)),
            (
                "best".to_string(),
                if self.best == 0 { "–".to_string() } else { format!("{} shots", self.best) },
            ),
        ]
    }
}
