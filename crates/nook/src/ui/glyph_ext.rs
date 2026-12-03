//! Box-drawing and extra glyphs for the agents and bg screens, with the same ASCII
//! fallback switch as `glyphs` (`glyphs::is_ascii()`).
#![allow(dead_code)]

use crate::glyphs;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ext {
    TopLeft,
    TopRight,
    BotLeft,
    BotRight,
    /// Solid horizontal rule.
    H,
    /// Solid vertical rule.
    V,
    /// Dashed horizontal (queued card).
    DashH,
    /// Dashed vertical.
    DashV,
    TeeDown,
    TeeUp,
    Cross,
    /// The `›` prompt mark.
    Chevron,
}

const ALL: [(Ext, &str, &str); 12] = [
    (Ext::TopLeft, "┌", "+"),
    (Ext::TopRight, "┐", "+"),
    (Ext::BotLeft, "└", "+"),
    (Ext::BotRight, "┘", "+"),
    (Ext::H, "─", "-"),
    (Ext::V, "│", "|"),
    (Ext::DashH, "┄", "-"),
    (Ext::DashV, "┆", ":"),
    (Ext::TeeDown, "┬", "+"),
    (Ext::TeeUp, "┴", "+"),
    (Ext::Cross, "┼", "+"),
    (Ext::Chevron, "›", ">"),
];

/// The glyph's text for the current mode.
pub fn x(e: Ext) -> &'static str {
    let row = ALL.iter().find(|r| r.0 == e).expect("every Ext is in ALL");
    if glyphs::is_ascii() { row.2 } else { row.1 }
}

/// Unicode text and ASCII fallback for every extra glyph (for the font check).
pub fn all() -> Vec<(&'static str, &'static str)> {
    ALL.iter().map(|r| (r.1, r.2)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_has_a_fallback() {
        for (u, a) in all() {
            assert!(!u.is_empty() && a.is_ascii() && a.len() == 1);
        }
    }
}
