//! The `Game` trait, its small value types and the registry entry `Meta`.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde::{Deserialize, Serialize};

/// Keys a game sees. The host (nook) keeps Esc, `n`, `d`, `p` and `m` for itself and maps the
/// rest. Letters arrive as `Char` (lower case unless shifted), `0`-`9` as `Digit`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameKey {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Space,
    Backspace,
    Tab,
    Char(char),
    Digit(u8),
}

/// Bot strength (and, for solo games, speed or difficulty).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Easy,
    Normal,
    Hard,
}

impl Level {
    /// Easy, then Normal, then Hard, then back to Easy (the `d` key).
    pub fn next(self) -> Level {
        match self {
            Level::Easy => Level::Normal,
            Level::Normal => Level::Hard,
            Level::Hard => Level::Easy,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Level::Easy => "easy",
            Level::Normal => "normal",
            Level::Hard => "hard",
        }
    }
}

/// How a finished game ended. `Score` is for solo games without a win (Snake, Blocks...).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Won,
    Lost,
    Draw,
    Score(u64),
}

/// One game. Implementations must be cheap to draw (`draw` runs every frame) and never block:
/// heavy bots use `Thinker`. Everything must be deterministic from the seed given to `new`.
pub trait Game: Send {
    /// Handle a key. Returns true if the game state changed (so the host redraws and autosaves).
    fn key(&mut self, k: GameKey) -> bool;

    /// Advance time by `dt_ms` (capped by the host, never called while paused or hidden).
    /// Real-time games move here; turn-based games run bot turns and poll `Thinker`s here.
    /// Returns true if something visible changed.
    fn tick(&mut self, dt_ms: u32) -> bool;

    /// Draw into `area` of `buf` (the board area, below the host's header). Must not panic for
    /// any size, including 0x0; use `draw::too_small` when the board does not fit.
    fn draw(&self, buf: &mut Buffer, area: Rect);

    /// Short list text, e.g. `◐ move 22`, `best 1.2k`, `–` when there is nothing to show.
    fn status(&self) -> String;

    /// Key hints for the board footer as `(key, action)` pairs, e.g. `("↑↓←→", "steer")`.
    fn hints(&self) -> Vec<(&'static str, &'static str)>;

    /// The full state as JSON. `Meta::load` must rebuild an equal game from it.
    fn save(&self) -> serde_json::Value;

    /// Current bot level.
    fn level(&self) -> Level;

    /// Change the bot level (takes effect from the next move, or the next game for solo games).
    fn set_level(&mut self, l: Level);

    /// `Some` once the game is over.
    fn outcome(&self) -> Option<Outcome>;

    /// True if the game needs `tick` at up to 30 fps (the host also autosaves it every 5 s).
    /// Turn-based games return false and are ticked slowly (bot turns, thinking).
    fn realtime(&self) -> bool;

    /// Moves played so far (shown as `autosaved move N`).
    fn moves(&self) -> u32;

    /// Per-game lines for the right panel "This game", e.g. `("home", "1 · 0 · 2 · 0")`.
    fn facts(&self) -> Vec<(String, String)>;
}

/// A registry entry.
pub struct Meta {
    /// File-name safe id, used for `~/.nook/games/<id>.json`.
    pub id: &'static str,
    /// Name shown in the list and the board header.
    pub name: &'static str,
    /// Mode text for the header, e.g. `solo`, `you vs 3 bots`.
    pub mode: &'static str,
    /// New game for a level and seed.
    pub new: fn(Level, u64) -> Box<dyn Game>,
    /// Rebuild a game from `Game::save` output; `None` if the data is invalid.
    pub load: fn(&serde_json::Value) -> Option<Box<dyn Game>>,
}
