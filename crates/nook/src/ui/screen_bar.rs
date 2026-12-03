//! Top bar and section headers for the full-screen launcher, repos and time screens
//! (each design draws its own top bar: `◆ nook  <title>` and a right-side note).
#![allow(dead_code)]

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::boxes::hrule;
use super::draw::{bold, fill, put, st, width};
use super::boxes::put_to;
use crate::glyphs::{Glyph, g};
use crate::theme::*;

#[derive(Clone, Debug, Default)]
pub struct ScreenTopBar {
    /// `no workspace open`, `clone or create`, `time`.
    pub title: String,
    /// Tab labels (the time screen: `day week month`); empty for none.
    pub tabs: Vec<String>,
    pub active: Option<usize>,
    /// Right-side note: `claude 2.1 · pwsh 7.4`, `github · 2 accounts`, `Nov 30 – Dec 6`.
    pub right: String,
    pub clock: String,
}

/// Draw the bar into a 1-row `area`. Returns the tab hit boxes `(rect, tab index)`.
pub fn screen_top_bar(buf: &mut Buffer, area: Rect, m: &ScreenTopBar) -> Vec<(Rect, usize)> {
    let area = area.intersection(buf.area);
    if area.is_empty() {
        return Vec::new();
    }
    let area = Rect { height: 1, ..area };
    fill(buf, area, BG_BAR);
    let (y, end) = (area.y, area.right());
    let mut hits = Vec::new();
    let mut x = put(buf, area.x, y, &format!(" {} nook", g(Glyph::Diamond)), bold(st(ACCENT, BG_BAR)), end);
    x = put(buf, x, y, &format!("  {}", m.title), st(MUTED, BG_BAR), end);
    if !m.tabs.is_empty() {
        x = put(buf, x, y, "  ", st(MUTED, BG_BAR), end);
    }
    for (i, tab) in m.tabs.iter().enumerate() {
        let on = m.active == Some(i);
        let mut s = if on { st(TEXT, BG_PANE) } else { st(MUTED, BG_BAR) };
        if on {
            s = bold(s);
        }
        let start = x;
        x = put(buf, x, y, &format!(" {tab} "), s, end);
        if x > start {
            hits.push((Rect { x: start, y, width: x - start, height: 1 }, i));
        }
    }
    // Right side: note then clock; the note is dropped when it would touch the left side.
    let cw = width(&m.clock);
    let nw = width(&m.right);
    let full = nw + if nw > 0 && cw > 0 { 2 } else { 0 } + cw + 1;
    let (note, rw) = if end.saturating_sub(x) > full + 2 { (true, full) } else { (false, cw + 1) };
    let mut rx = end.saturating_sub(rw).max(x + 1);
    if note {
        rx = put(buf, rx, y, &m.right, st(MUTED, BG_BAR), end);
        if nw > 0 && cw > 0 {
            rx = put(buf, rx, y, "  ", st(MUTED, BG_BAR), end);
        }
    }
    put(buf, rx, y, &m.clock, st(MUTED, BG_BAR), end);
    hits
}

/// A section title at `x0 + 2` with optional right text, and a `LINE` rule on the row below
/// (2 rows in all), across `x0..x1`. The design draws these as an uppercase muted label with
/// a bottom border.
pub fn rule_header(
    buf: &mut Buffer,
    clip: Rect,
    (x0, x1): (u16, u16),
    y: u16,
    title: &str,
    title_color: Color,
    right: Option<(&str, Color)>,
) {
    let after = put_to(buf, clip, x0 + 2, y, &title.to_uppercase(), st(title_color, BG_PANE), x1);
    if let Some((text, color)) = right {
        let rw = width(text);
        if rw > 0 && x1 >= rw + 2 && x1 - rw - 2 > after {
            put_to(buf, clip, x1 - rw - 2, y, text, st(color, BG_PANE), x1);
        }
    }
    hrule(buf, clip, x0, x1, y + 1);
}

#[cfg(test)]
#[path = "screen_bar_tests.rs"]
mod tests;
