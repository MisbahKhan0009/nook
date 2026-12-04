//! Commit box at the bottom of the right column.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use unicode_width::UnicodeWidthChar;

use super::ReviewView;
use crate::glyphs::{self, Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{boxed, put_in, put_to, wrap};
use crate::ui::draw::{fill, st, truncate, width};
use crate::ui::glyph_ext::{Ext, x as gx};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    /// Box with header, message, hints and status.
    Full,
    /// Box without the hints line.
    NoHints,
    /// One message row (and one status row), no box.
    Compact,
    Hidden,
}

/// Rows the diff box keeps at least when the commit box is sized.
const MIN_DIFF: u16 = 6;

/// Status text wrapped to `w`, at most 3 rows (the last one is cut with `…`).
fn status_lines(v: &ReviewView, w: u16) -> Vec<String> {
    let Some((msg, _)) = &v.commit.status else { return Vec::new() };
    let mut lines = wrap(msg, w);
    if lines.len() > 3 {
        let rest = lines.split_off(2).join(" ");
        lines.push(truncate(&rest, w));
    }
    lines
}

/// Pick the richest layout that leaves the diff at least `MIN_DIFF` rows of `avail`.
/// Returns the mode and the rows it takes.
pub(super) fn plan(v: &ReviewView, area_w: u16, avail: u16) -> (Mode, u16) {
    let sr = status_lines(v, area_w.saturating_sub(8)).len() as u16;
    for (mode, h) in [(Mode::Full, 5 + sr), (Mode::NoHints, 4 + sr), (Mode::Compact, 1 + sr.min(1))] {
        if avail >= h + MIN_DIFF {
            return (mode, h);
        }
    }
    (Mode::Hidden, 0)
}

/// The last `max` cells of `s`.
pub(super) fn tail(s: &str, max: u16) -> String {
    let mut out: Vec<char> = Vec::new();
    let mut w = 0;
    for c in s.chars().rev() {
        let cw = UnicodeWidthChar::width(c).unwrap_or(0) as u16;
        if w + cw > max {
            break;
        }
        w += cw;
        out.push(c);
    }
    out.iter().rev().collect()
}

/// Draw into `r` (full width of the commit area, `r.height` rows from `plan`).
pub(super) fn draw(buf: &mut Buffer, clip: Rect, r: Rect, mode: Mode, v: &ReviewView) {
    let c = &v.commit;
    match mode {
        Mode::Hidden => {}
        Mode::Compact => {
            message_line(buf, clip, r.x, r.y, r.width, v, BG_PANE);
            if r.height > 1 {
                draw_status(buf, clip, r.x, r.y + 1, r.width, v);
            }
        }
        Mode::Full | Mode::NoHints => {
            let border = if c.focused { ACCENT } else { SELECT };
            if !boxed(buf, clip, r, border, BG_PANE, false) {
                return;
            }
            let (x, end) = (r.x + 2, r.right() - 2);
            let w = end.saturating_sub(x);
            let after = put_in(buf, clip, x, r.y + 1, "COMMIT", st(MUTED, BG_PANE));
            let who = "author: you · drafted by Claude, edit freely";
            let ww = width(who);
            if end >= ww && end - ww > after + 1 {
                put_in(buf, clip, end - ww, r.y + 1, who, st(MUTED, BG_PANE));
            }
            message_line(buf, clip, x, r.y + 2, w, v, BG_PANE);
            let mut sy = r.y + 3;
            if mode == Mode::Full {
                let mut hx = x;
                let first = ("^enter", " commit reviewed files");
                // Windows Terminal sends Ctrl+Shift+Enter like Ctrl+Enter, so push is its own key.
                let second = ("P", " push after commit");
                hx = put_to(buf, clip, hx, sy, first.0, st(TEXT, BG_PANE), end);
                hx = put_to(buf, clip, hx, sy, first.1, st(MUTED, BG_PANE), end);
                let need = 3 + width(second.0) + width(second.1);
                if hx + need <= end {
                    hx = put_to(buf, clip, hx + 3, sy, second.0, st(TEXT, BG_PANE), end);
                    put_to(buf, clip, hx, sy, second.1, st(MUTED, BG_PANE), end);
                }
                sy += 1;
            }
            draw_status(buf, clip, x, sy, w, v);
        }
    }
}

fn draw_status(buf: &mut Buffer, clip: Rect, x: u16, y: u16, w: u16, v: &ReviewView) {
    let Some((_, err)) = &v.commit.status else { return };
    let color = if *err { DANGER } else { ACCENT };
    for (i, l) in status_lines(v, w).iter().enumerate() {
        put_to(buf, clip, x, y + i as u16, l, st(color, BG_PANE), x + w);
    }
}

/// `› message`, with the draft placeholder and the typing cursor.
fn message_line(buf: &mut Buffer, clip: Rect, x: u16, y: u16, w: u16, v: &ReviewView, bg: Color) {
    let c = &v.commit;
    let end = x + w;
    fill(buf, Rect { x, y, width: w, height: 1 }, bg);
    let nx = put_to(buf, clip, x, y, gx(Ext::Chevron), st(ACCENT, bg), end) + 1;
    let cursor = |buf: &mut Buffer, cx: u16| {
        put_to(buf, clip, cx, y, g(Glyph::BarLeft), st(ACCENT, bg), end);
    };
    let flat: String = c.text.replace(['\r', '\n'], " ");
    if c.drafting {
        let s = if glyphs::is_ascii() { "drafting..." } else { "drafting…" };
        put_to(buf, clip, nx, y, s, st(MUTED, bg), end);
    } else if flat.is_empty() {
        if c.focused {
            cursor(buf, nx);
        } else {
            put_to(buf, clip, nx, y, "d ask Claude for a draft", st(MUTED, bg), end);
        }
    } else if c.focused {
        let shown = tail(&flat, end.saturating_sub(nx + 1));
        let cx = put_to(buf, clip, nx, y, &shown, st(TEXT, bg), end);
        cursor(buf, cx);
    } else {
        put_to(buf, clip, nx, y, &truncate(&flat, end.saturating_sub(nx)), st(TEXT, bg), end);
    }
}
