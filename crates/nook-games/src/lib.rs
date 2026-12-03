//! Games for nook's Fun tab. nook depends on this crate and never on a game directly.
//!
//! # Adding or replacing a game
//! - Each game lives in `src/games/<id>.rs` (or `src/games/<id>/mod.rs` plus submodules) and
//!   exposes `pub fn meta() -> Meta`. `games::registry()` lists all 22 in PLAN 8.6 order; touch
//!   only your own files, the registry already points at them.
//! - Implement [`Game`]; read `games/snake.rs` first, it is the reference. Rules of the road:
//!   - State is one serde struct; `save()` is that struct as JSON and `Meta::load` must rebuild
//!     it (return `None` on bad data, never panic). Keep the [`rng::Rng`] in the state.
//!   - No wall-clock time: movement uses the `dt_ms` given to `tick`, so pause, tests and
//!     saves are exact. Turn-based games return `realtime() == false` and use `tick` only for
//!     bot turns; heavy bots run in a [`thinker::Thinker`] and are polled from `tick`.
//!   - `draw` clips to `area` through [`draw`] helpers and never panics (0x0 included).
//!     Use [`draw::too_small`] for a "make the window bigger" message.
//!   - Colors come from [`pal`] only. No file over 500 lines; split into submodules.
//!   - The host owns Esc, `n`, `d`, `p`, `m` and the autosave; the game never touches files.
//! - Tests: unit tests next to the code (rules, win detection, save/load, bot legality). The
//!   crate-level tests already check `new`, `load(save())` and `draw` for every registered game.

// Used by the Chess game (added later); keeps the unused-dependency lint quiet until then.
use shakmaty as _;

pub mod draw;
pub mod game;
pub mod games;
pub mod pal;
pub mod rng;
pub mod thinker;

pub use game::{Game, GameKey, Level, Meta, Outcome};
pub use games::{find, registry};
pub use rng::Rng;
pub use thinker::Thinker;

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;
    use std::collections::HashSet;

    const SIZES: [(u16, u16); 5] = [(0, 0), (1, 1), (10, 4), (80, 24), (200, 60)];

    #[test]
    fn registry_has_22_unique_ids_in_order() {
        let reg = registry();
        assert_eq!(reg.len(), 22);
        let ids: HashSet<_> = reg.iter().map(|m| m.id).collect();
        assert_eq!(ids.len(), 22);
        assert_eq!(reg[0].id, "territory");
        assert_eq!(reg[2].id, "snake");
        assert_eq!(reg[21].id, "nonograms");
        assert!(find("chess").is_some() && find("nope").is_none());
    }

    #[test]
    fn every_game_creates_saves_loads_and_draws() {
        for m in registry() {
            for level in [Level::Easy, Level::Normal, Level::Hard] {
                let mut g = (m.new)(level, 42);
                assert_eq!(g.level(), level, "{}", m.id);
                g.set_level(level.next());
                g.set_level(level);
                let saved = g.save();
                let back = (m.load)(&saved).unwrap_or_else(|| panic!("{} load failed", m.id));
                assert_eq!(back.save(), saved, "{} save round trip", m.id);
                assert_eq!(back.level(), level, "{}", m.id);
                assert!(!back.status().is_empty(), "{}", m.id);
            }
            let g = (m.new)(Level::Normal, 1);
            for (w, h) in SIZES {
                let area = Rect::new(0, 0, w, h);
                let mut buf = Buffer::empty(area);
                g.draw(&mut buf, area);
            }
            assert!((m.load)(&serde_json::json!("garbage")).is_none(), "{}", m.id);
        }
    }

    #[test]
    fn games_survive_keys_and_ticks() {
        let keys = [
            GameKey::Up,
            GameKey::Down,
            GameKey::Left,
            GameKey::Right,
            GameKey::Enter,
            GameKey::Space,
            GameKey::Backspace,
            GameKey::Tab,
            GameKey::Char('x'),
            GameKey::Digit(3),
        ];
        for m in registry() {
            let mut g = (m.new)(Level::Normal, 7);
            for k in keys {
                g.key(k);
                g.tick(33);
            }
            let _ = (g.hints(), g.facts(), g.moves(), g.realtime(), g.outcome());
        }
    }

    #[test]
    fn snake_draws_in_its_board_size() {
        let m = find("snake").unwrap();
        let g = (m.new)(Level::Normal, 1);
        let area = Rect::new(0, 0, 80, 24);
        let mut buf = Buffer::empty(area);
        g.draw(&mut buf, area);
        let text: String = buf.content().iter().map(|c| c.symbol()).collect();
        assert!(text.contains('●') && text.contains('█') && text.contains("score 0"));
        let small = Rect::new(0, 0, 20, 5);
        let mut buf = Buffer::empty(small);
        g.draw(&mut buf, small);
        let text: String = buf.content().iter().map(|c| c.symbol()).collect();
        assert!(text.contains("make the window"));
    }
}
