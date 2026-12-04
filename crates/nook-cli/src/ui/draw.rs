//! Small drawing helpers shared by the widgets. Everything clips to the buffer.
#![allow(dead_code)]

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Foreground + background in one call.
pub fn st(fg: Color, bg: Color) -> Style {
    Style::new().fg(fg).bg(bg)
}

pub fn bold(s: Style) -> Style {
    s.add_modifier(Modifier::BOLD)
}

/// Display width in cells.
pub fn width(s: &str) -> u16 {
    UnicodeWidthStr::width(s).min(u16::MAX as usize) as u16
}

/// Paint `area` with a background and blank text (clipped to the buffer).
pub fn fill(buf: &mut Buffer, area: Rect, bg: Color) {
    let area = area.intersection(buf.area);
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            let cell = &mut buf[(x, y)];
            cell.reset();
            cell.set_bg(bg);
        }
    }
}

/// Write `s` at (x, y), never past column `limit` (exclusive). Returns the next free x.
pub fn put(buf: &mut Buffer, x: u16, y: u16, s: &str, style: Style, limit: u16) -> u16 {
    let limit = limit.min(buf.area.right());
    if y < buf.area.top() || y >= buf.area.bottom() || x >= limit || x < buf.area.left() {
        return x;
    }
    let (nx, _) = buf.set_stringn(x, y, s, (limit - x) as usize, style);
    nx
}

/// Cut `s` to `max` cells, ending in `…` when something was dropped.
pub fn truncate(s: &str, max: u16) -> String {
    if width(s) <= max {
        return s.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut used = 0u16;
    for ch in s.chars() {
        let cw = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
        if used + cw > max - 1 {
            break;
        }
        out.push(ch);
        used += cw;
    }
    out.push('…');
    out
}

/// One row of `area` (clipped), for callers that carve rows out of a pane.
pub fn row(area: Rect, dy: u16) -> Rect {
    Rect { x: area.x, y: area.y.saturating_add(dy), width: area.width, height: 1 }
}
