//! The per-prompt chip: ` 18.2k tok · $0.31 · 42s ` on `BG_BAR`.

use ratatui::buffer::Buffer;
use ratatui::style::Color;

use super::draw::{put, st, width};
use super::fmt::{secs as fmt_secs, tokens as fmt_tokens, usd};
use crate::theme::*;

/// Chip text as colored parts (padding spaces included).
fn parts(tokens: u64, cost: Option<f64>, secs: Option<f64>) -> Vec<(String, Color)> {
    let sep = || (" · ".to_string(), MUTED);
    let mut v = vec![(format!(" {} tok", fmt_tokens(tokens)), MUTED)];
    if let Some(c) = cost {
        v.push(sep());
        v.push((usd(c), TEXT));
    }
    if let Some(s) = secs {
        v.push(sep());
        v.push((fmt_secs(s), MUTED));
    }
    v.push((" ".to_string(), MUTED));
    v
}

/// Width of the chip in cells.
pub fn chip_width(tokens: u64, cost: Option<f64>, secs: Option<f64>) -> u16 {
    parts(tokens, cost, secs).iter().map(|(t, _)| width(t)).sum()
}

/// Draw the chip so it ends just before column `right_x` (exclusive), on row `y`.
pub fn draw_chip(buf: &mut Buffer, right_x: u16, y: u16, tokens: u64, cost: Option<f64>, secs: Option<f64>) {
    let w = chip_width(tokens, cost, secs);
    let mut x = right_x.saturating_sub(w);
    for (text, color) in parts(tokens, cost, secs) {
        x = put(buf, x, y, &text, st(color, BG_BAR), right_x);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;

    fn text(b: &Buffer, x0: u16, x1: u16) -> String {
        (x0..x1).map(|x| b[(x, 0)].symbol()).collect()
    }

    #[test]
    fn chip_text_and_colors() {
        let mut b = Buffer::empty(Rect::new(0, 0, 60, 1));
        let w = chip_width(18_200, Some(0.31), Some(42.0));
        assert_eq!(w, 25);
        draw_chip(&mut b, 50, 0, 18_200, Some(0.31), Some(42.0));
        assert_eq!(text(&b, 50 - w, 50), " 18.2k tok · $0.31 · 42s ");
        assert_eq!(b[(50 - w, 0)].bg, BG_BAR);
        assert_eq!(b[(50 - w + 1, 0)].fg, MUTED);
        assert_eq!(b[(50 - w + 13, 0)].symbol(), "$");
        assert_eq!(b[(50 - w + 13, 0)].fg, TEXT);
        assert_eq!(b[(50, 0)].bg, ratatui::style::Color::Reset);
    }

    #[test]
    fn unknown_parts_are_omitted() {
        let mut b = Buffer::empty(Rect::new(0, 0, 30, 1));
        draw_chip(&mut b, 30, 0, 950, None, None);
        assert_eq!(text(&b, 30 - chip_width(950, None, None), 30), " 950 tok ");
    }
}
