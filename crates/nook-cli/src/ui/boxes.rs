//! Boxes, clipped text and word wrapping shared by the agents and bg screens.
#![allow(dead_code)]

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use unicode_width::UnicodeWidthChar;

use super::draw::{fill, put, st, width};
use super::glyph_ext::{Ext, x as gx};
use crate::theme::*;

/// `put` that also refuses rows outside `clip` and columns past its right edge.
pub fn put_in(buf: &mut Buffer, clip: Rect, x: u16, y: u16, s: &str, style: Style) -> u16 {
    if y < clip.top() || y >= clip.bottom() || x < clip.left() {
        return x;
    }
    put(buf, x, y, s, style, clip.right())
}

/// Like `put_in` with an explicit right limit (exclusive).
pub fn put_to(buf: &mut Buffer, clip: Rect, x: u16, y: u16, s: &str, style: Style, limit: u16) -> u16 {
    if y < clip.top() || y >= clip.bottom() || x < clip.left() {
        return x;
    }
    put(buf, x, y, s, style, limit.min(clip.right()))
}

/// Right-align `s` so it ends at `end` (exclusive). Returns its start column.
pub fn put_right(buf: &mut Buffer, clip: Rect, end: u16, y: u16, s: &str, style: Style) -> u16 {
    let sx = end.saturating_sub(width(s));
    put_in(buf, clip, sx, y, s, style);
    sx
}

/// Foreground for "muted" text on `bg`: MUTED is not allowed on `LINE`.
pub fn muted_on(bg: Color) -> Color {
    if bg == LINE { TEXT_2 } else { MUTED }
}

/// Filled rectangle with a 1-cell border. Skipped when it does not fit in `clip`.
pub fn boxed(buf: &mut Buffer, clip: Rect, r: Rect, border: Color, bg: Color, dashed: bool) -> bool {
    if r.width < 2 || r.height < 2 || r.intersection(clip) != r || r.intersection(buf.area) != r {
        return false;
    }
    fill(buf, r, bg);
    let s = st(border, bg);
    let (h, v) = if dashed { (gx(Ext::DashH), gx(Ext::DashV)) } else { (gx(Ext::H), gx(Ext::V)) };
    let (x0, x1) = (r.x, r.right() - 1);
    let (y0, y1) = (r.y, r.bottom() - 1);
    for x in x0 + 1..x1 {
        put(buf, x, y0, h, s, x + 1);
        put(buf, x, y1, h, s, x + 1);
    }
    for y in y0 + 1..y1 {
        put(buf, x0, y, v, s, x0 + 1);
        put(buf, x1, y, v, s, x1 + 1);
    }
    put(buf, x0, y0, gx(Ext::TopLeft), s, x0 + 1);
    put(buf, x1, y0, gx(Ext::TopRight), s, x1 + 1);
    put(buf, x0, y1, gx(Ext::BotLeft), s, x0 + 1);
    put(buf, x1, y1, gx(Ext::BotRight), s, x1 + 1);
    true
}

/// Word-wrap to `w` cells; over-long words are broken. Newlines start new lines.
pub fn wrap(s: &str, w: u16) -> Vec<String> {
    let w = w.max(1);
    let mut out = Vec::new();
    for para in s.lines() {
        let mut cur = String::new();
        for word in para.split_whitespace() {
            let mut word = word.to_string();
            while width(&word) > w {
                let mut head = String::new();
                let mut used = 0;
                for ch in word.chars() {
                    let cw = UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
                    if used + cw > w {
                        break;
                    }
                    head.push(ch);
                    used += cw;
                }
                if head.is_empty() {
                    break;
                }
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                word = word[head.len()..].to_string();
                out.push(head);
            }
            if cur.is_empty() {
                cur = word;
            } else if width(&cur) + 1 + width(&word) <= w {
                cur.push(' ');
                cur.push_str(&word);
            } else {
                out.push(std::mem::replace(&mut cur, word));
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
    }
    out
}

/// Horizontal rule `LINE` on `BG_PANE` across `x0..x1` at row `y`.
pub fn hrule(buf: &mut Buffer, clip: Rect, x0: u16, x1: u16, y: u16) {
    for x in x0..x1 {
        put_in(buf, clip, x, y, gx(Ext::H), st(LINE, BG_PANE));
    }
}
