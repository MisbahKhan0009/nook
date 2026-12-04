//! Month mode: a calendar grid shaded like the heatmap.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::{MonthCal, heat_color};
use crate::glyphs::{Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{put_in, put_to};
use crate::ui::draw::{bold, fill, st, truncate, width};

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// Rows needed for `cal` at the given cell height (weekday header included).
pub(super) fn rows_needed(cal: Option<&MonthCal>, cell_h: u16) -> u16 {
    let weeks = cal.map_or(5, |c| (c.first_weekday as usize % 7 + c.days.len()).div_ceil(7)) as u16;
    1 + weeks * cell_h
}

/// Draw the grid in `(x, y, w)`, `avail` rows tall. Returns the rows used.
pub(super) fn draw_calendar(buf: &mut Buffer, clip: Rect, x: u16, y: u16, w: u16, avail: u16, cal: Option<&MonthCal>) -> u16 {
    let Some(cal) = cal.filter(|c| !c.days.is_empty()) else {
        put_in(buf, clip, x, y, "–", st(MUTED, BG_PANE));
        return 1;
    };
    let cell_h = if rows_needed(Some(cal), 2) <= avail { 2 } else { 1 };
    let cw = (w.saturating_sub(6) / 7).max(1);
    let pitch = cw + 1;
    for (i, d) in WEEKDAYS.iter().enumerate() {
        let label = if cw < 3 { &d[..1] } else { d };
        let lx = x + i as u16 * pitch + cw.saturating_sub(width(label)) / 2;
        put_to(buf, clip, lx, y, label, st(MUTED, BG_PANE), x + i as u16 * pitch + cw);
    }
    let first = cal.first_weekday as usize % 7;
    for (n, d) in cal.days.iter().enumerate() {
        let slot = first + n;
        let (col, week) = ((slot % 7) as u16, (slot / 7) as u16);
        let r = Rect { x: x + col * pitch, y: y + 1 + week * cell_h, width: cw, height: cell_h };
        if r.intersection(clip) != r {
            continue;
        }
        let bg = heat_color(d.level);
        fill(buf, r, bg);
        let fg = match d.level {
            0 => TEXT_2,
            3 => BG_BAR,
            _ => TEXT,
        };
        let num = (n + 1).to_string();
        let style = if d.today { bold(st(fg, bg)) } else { st(fg, bg) };
        let nx = put_to(buf, clip, r.x + 1, r.y, &num, style, r.right());
        if d.today {
            let dot = if d.level == 3 { BG_BAR } else { ACCENT };
            put_to(buf, clip, nx + 1, r.y, g(Glyph::Dot), st(dot, bg), r.right());
        }
        if cell_h == 2 && !d.text.is_empty() {
            put_to(buf, clip, r.x + 1, r.y + 1, &truncate(&d.text, cw.saturating_sub(1)), st(fg, bg), r.right());
        }
    }
    rows_needed(Some(cal), cell_h)
}
