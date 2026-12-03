//! The typing bot: a target speed by level, a speed that drifts in bursts, and now and then a
//! typo it notices a moment later and backspaces away.

use serde::{Deserialize, Serialize};

use crate::game::Level;
use crate::rng::Rng;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Bot {
    /// Correct characters typed so far.
    pub pos: usize,
    /// Wrong characters currently on the line.
    pub wrong: u32,
    /// True while it is backspacing the wrong characters.
    pub fixing: bool,
    /// Milliseconds since its last keystroke.
    pub acc: u32,
    /// Milliseconds until its next keystroke.
    pub wait: u32,
    /// Current speed as a percentage of its target (drifts between 70 and 130).
    pub mult: u32,
    /// Milliseconds left in the current burst.
    pub burst: u32,
}

impl Bot {
    pub(crate) fn new() -> Bot {
        Bot { pos: 0, wrong: 0, fixing: false, acc: 0, wait: 300, mult: 100, burst: 1000 }
    }
}

/// Target speed in words per minute.
pub(crate) fn target_wpm(level: Level) -> u32 {
    match level {
        Level::Easy => 28,
        Level::Normal => 48,
        Level::Hard => 78,
    }
}

fn typo_rate(level: Level) -> f64 {
    match level {
        Level::Easy => 0.06,
        Level::Normal => 0.035,
        Level::Hard => 0.02,
    }
}

/// Run the bot for `dt` ms on a text of `len` characters. Returns true once it has typed the
/// whole text correctly.
pub(crate) fn advance(b: &mut Bot, level: Level, len: usize, dt: u32, rng: &mut Rng) -> bool {
    if b.burst <= dt {
        b.mult = rng.range(70, 131) as u32;
        b.burst = rng.range(600, 1800) as u32;
    } else {
        b.burst -= dt;
    }
    b.acc = b.acc.saturating_add(dt);
    // milliseconds per character at the target speed: 60000 / (wpm * 5)
    let base = 12_000 / target_wpm(level);
    let delay = |pct: u32, mult: u32| (base * 100 / mult.max(1) * pct / 100).max(1);
    while b.acc >= b.wait && !(b.pos >= len && b.wrong == 0) {
        b.acc -= b.wait;
        if b.fixing {
            b.wrong -= 1;
            b.fixing = b.wrong > 0;
            b.wait = delay(60, b.mult);
        } else if b.wrong > 0 {
            if b.wrong < 3 && rng.chance(0.4) {
                b.wrong += 1;
                b.wait = delay(100, b.mult);
            } else {
                b.fixing = true; // it noticed: a short pause, then backspace
                b.wait = delay(150, b.mult);
            }
        } else if b.pos < len && rng.chance(typo_rate(level)) {
            b.wrong = 1;
            b.wait = delay(100, b.mult);
        } else {
            b.pos += 1;
            b.wait = delay(100, b.mult);
        }
    }
    b.pos >= len && b.wrong == 0
}
