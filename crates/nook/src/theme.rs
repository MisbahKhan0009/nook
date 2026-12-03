//! The nook palette (PLAN section 5). Use these constants and no other colors.
#![allow(dead_code)]

use ratatui::style::Color;

pub const BG_BAR: Color = Color::Rgb(0x14, 0x18, 0x1F);
pub const BG_PANE: Color = Color::Rgb(0x1A, 0x1F, 0x29);
pub const LINE: Color = Color::Rgb(0x26, 0x2D, 0x38);
pub const SELECT: Color = Color::Rgb(0x32, 0x39, 0x44);
pub const TEXT: Color = Color::Rgb(0xD3, 0xD8, 0xDF);
pub const TEXT_2: Color = Color::Rgb(0xBB, 0xC1, 0xCB);
pub const MUTED: Color = Color::Rgb(0x85, 0x8D, 0x9A);
pub const ACCENT: Color = Color::Rgb(0x7A, 0xB8, 0x6B);
pub const ACCENT_DIM: Color = Color::Rgb(0x4B, 0x66, 0x50);
pub const WARN: Color = Color::Rgb(0xD4, 0xA3, 0x5A);
pub const DANGER: Color = Color::Rgb(0xD9, 0x7A, 0x6C);
pub const INFO: Color = Color::Rgb(0x8F, 0xA3, 0xBF);

// Extra diff colors that come from design/Review.dc.html (not in the PLAN palette).
/// Background of added diff rows.
pub const DIFF_ADD_BG: Color = Color::Rgb(0x1F, 0x2A, 0x24);
/// Line numbers on changed diff rows.
pub const LINE_NO: Color = Color::Rgb(0x9A, 0xA2, 0xAE);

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
