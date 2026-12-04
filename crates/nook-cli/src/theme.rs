//! The nook palette (PLAN section 5). Use these constants and no other colors.
#![allow(dead_code)]

use nook_core::palette::{self as p, Rgb};
use ratatui::style::Color;

const fn rgb(c: Rgb) -> Color {
    Color::Rgb(c.0, c.1, c.2)
}

pub const BG_BAR: Color = rgb(p::BG_BAR);
pub const BG_PANE: Color = rgb(p::BG_PANE);
pub const LINE: Color = rgb(p::LINE);
pub const SELECT: Color = rgb(p::SELECT);
pub const TEXT: Color = rgb(p::TEXT);
pub const TEXT_2: Color = rgb(p::TEXT_2);
pub const MUTED: Color = rgb(p::MUTED);
pub const ACCENT: Color = rgb(p::ACCENT);
pub const ACCENT_DIM: Color = rgb(p::ACCENT_DIM);
pub const WARN: Color = rgb(p::WARN);
pub const DANGER: Color = rgb(p::DANGER);
pub const INFO: Color = rgb(p::INFO);

// Extra diff colors that come from design/Review.dc.html (not in the PLAN palette).
/// Background of added diff rows.
pub const DIFF_ADD_BG: Color = rgb(p::DIFF_ADD_BG);
/// Line numbers on changed diff rows.
pub const LINE_NO: Color = rgb(p::LINE_NO);

/// `#rrggbb` for an RGB color; other variants have no hex form and give an empty string.
pub fn hex(c: Color) -> String {
    match c {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip() {
        assert_eq!(hex(ACCENT), "#7ab86b");
        assert_eq!(hex(BG_BAR), "#14181f");
        assert_eq!(hex(DANGER), "#d97a6c");
    }
}
