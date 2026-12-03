//! Glyphs with ASCII fallbacks, switched globally by `ascii_fallback` in the config.
#![allow(dead_code)]

use std::sync::atomic::{AtomicBool, Ordering};

static ASCII: AtomicBool = AtomicBool::new(false);

/// Turn the ASCII fallback on or off for the whole process.
pub fn set_ascii(on: bool) {
    ASCII.store(on, Ordering::Relaxed);
}

pub fn is_ascii() -> bool {
    ASCII.load(Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    Diamond,
    Dot,
    Circle,
    Check,
    Cross,
    TriRight,
    TriDown,
    BarLeft,
    PaceMark,
    HLine,
    Block,
    TickRight,
    Result,
    Branch,
    Up,
    Down,
    Home,
    Spark4,
    BarFull,
    BarEmpty,
    Square,
    Fisheye,
    VLine,
}

const ALL: [(Glyph, &str, &str, &str); 23] = [
    (Glyph::Diamond, "diamond", "◆", "*"),
    (Glyph::Dot, "dot", "●", "*"),
    (Glyph::Circle, "circle", "○", "o"),
    (Glyph::Check, "check", "✓", "v"),
    (Glyph::Cross, "cross", "✗", "x"),
    (Glyph::TriRight, "tri_right", "▸", ">"),
    (Glyph::TriDown, "tri_down", "▾", "v"),
    (Glyph::BarLeft, "bar_left", "▌", "|"),
    (Glyph::PaceMark, "pace_mark", "┃", "|"),
    (Glyph::HLine, "hline", "━", "-"),
    (Glyph::Block, "block", "█", "#"),
    (Glyph::TickRight, "tick_right", "▕", "|"),
    (Glyph::Result, "result", "⎿", "`-"),
    (Glyph::Branch, "branch", "⎇", "@"),
    (Glyph::Up, "up", "↑", "^"),
    (Glyph::Down, "down", "↓", "v"),
    (Glyph::Home, "home", "⌂", "~"),
    (Glyph::Spark4, "sparkle", "✦", "+"),
    (Glyph::BarFull, "bar_full", "▰", "#"),
    (Glyph::BarEmpty, "bar_empty", "▱", "-"),
    (Glyph::Square, "square", "■", "#"),
    (Glyph::Fisheye, "fisheye", "◉", "@"),
    (Glyph::VLine, "vline", "│", "|"),
];

/// The glyph's text for the current mode.
pub fn g(glyph: Glyph) -> &'static str {
    let row = ALL
        .iter()
        .find(|r| r.0 == glyph)
        .expect("every Glyph is in ALL");
    if is_ascii() { row.3 } else { row.2 }
}

const BRAILLE: [&str; 7] = ["⣀", "⣠", "⣤", "⣴", "⣶", "⣾", "⣿"];
const BRAILLE_ASCII: &str = " .:-=+#";
const SPARK: [&str; 8] = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
const SPARK_ASCII: &str = "_.-=+*#@";

fn pick(unicode: &'static [&'static str], ascii: &'static str, level: u8) -> &'static str {
    let i = (level as usize).min(unicode.len() - 1);
    if is_ascii() { &ascii[i..i + 1] } else { unicode[i] }
}

/// Braille burn-rate cell, level 0..=6 (clamped).
pub fn braille(level: u8) -> &'static str {
    pick(&BRAILLE, BRAILLE_ASCII, level)
}

/// Sparkline cell, level 0..=7 (clamped).
pub fn spark(level: u8) -> &'static str {
    pick(&SPARK, SPARK_ASCII, level)
}

/// Every glyph as (name, unicode, ascii) for the font check.
pub fn all() -> Vec<(&'static str, &'static str, &'static str)> {
    let mut v: Vec<_> = ALL.iter().map(|r| (r.1, r.2, r.3)).collect();
    v.push(("braille", "⣀⣠⣤⣴⣶⣾⣿", BRAILLE_ASCII));
    v.push(("spark", "▁▂▃▄▅▆▇█", SPARK_ASCII));
    v
}

/// `nook dev glyphs`: print every glyph so the terminal font can be checked by eye.
pub fn print_check() {
    println!("{:<12} {:<10} ascii", "name", "glyph");
    for (name, uni, asc) in all() {
        println!("{name:<12} {uni:<10} {asc}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // One test, because the ASCII switch is process-global.
    #[test]
    fn unicode_and_ascii() {
        let _l = crate::ui::ASCII_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_ascii(false);
        assert_eq!(g(Glyph::Diamond), "◆");
        assert_eq!(braille(6), "⣿");
        assert_eq!(braille(99), "⣿");
        assert_eq!(spark(0), "▁");
        set_ascii(true);
        assert_eq!(g(Glyph::Result), "`-");
        assert_eq!(braille(0), " ");
        assert_eq!(spark(7), "@");
        set_ascii(false);
        assert_eq!(all().len(), 25);
    }
}
