//! Pane headers, section headers and the vertical border cell.
#![allow(dead_code)]

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::draw::{fill, put, st, width};
use crate::glyphs::{Glyph, g};
use crate::theme::*;

/// 1-row pane header: uppercase title (accent when active), right text muted.
pub fn pane_header(buf: &mut Buffer, area: Rect, title: &str, right: &str, active: bool) {
    let area = area.intersection(buf.area);
    if area.is_empty() {
        return;
    }
    fill(buf, Rect { height: 1, ..area }, BG_PANE);
    let y = area.y;
    let end = area.right();
    let fg = if active { ACCENT } else { MUTED };
    let tx = area.x + 2;
    let after = put(buf, tx, y, &title.to_uppercase(), st(fg, BG_PANE), end);
    let rw = width(right);
    if rw > 0 && end >= rw + 2 {
        let rx = end - rw - 2;
        // Skip the right text rather than draw it over the title.
        if rx > after {
            put(buf, rx, y, right, st(MUTED, BG_PANE), end);
        }
    }
}

/// Full-row `LINE` header. MUTED is not allowed on `LINE`, so it becomes `TEXT_2`.
pub fn section_header(buf: &mut Buffer, area: Rect, title: &str, right: Option<(&str, Color)>) {
    let area = area.intersection(buf.area);
    if area.is_empty() {
        return;
    }
    fill(buf, Rect { height: 1, ..area }, LINE);
    let y = area.y;
    let end = area.right();
    let after = put(buf, area.x + 2, y, &title.to_uppercase(), st(TEXT_2, LINE), end);
    if let Some((text, color)) = right {
        let color = if color == MUTED { TEXT_2 } else { color };
        let rw = width(text);
        if rw > 0 && end >= rw + 2 {
            let rx = end - rw - 2;
            if rx > after {
                put(buf, rx, y, text, st(color, LINE), end);
            }
        }
    }
}

/// A `│` border cell in `LINE` on `BG_PANE` for rows `y0..y1` (end exclusive).
pub fn vline(buf: &mut Buffer, x: u16, y0: u16, y1: u16) {
    let b = buf.area;
    if x < b.left() || x >= b.right() {
        return;
    }
    for y in y0.max(b.top())..y1.min(b.bottom()) {
        put(buf, x, y, g(Glyph::VLine), st(LINE, BG_PANE), x + 1);
    }
}
