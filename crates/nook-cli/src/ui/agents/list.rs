//! List mode: a compact table of every agent.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::{AgentsView, CardStatus};
use crate::glyphs::{Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{muted_on, put_in, put_to};
use crate::ui::draw::{fill, st, truncate};
use crate::ui::fmt;

/// Column x offsets and widths for a table `w` wide: name, status, model, tokens, time.
fn columns(w: u16) -> [(u16, u16); 5] {
    let name = if w >= 90 { 22 } else { 16 };
    let status = 10;
    let model = if w >= 90 { 24 } else { 0 };
    let tokens = 9;
    let time = 8;
    let mut x = 2;
    let mut out = [(0, 0); 5];
    for (i, cw) in [name, status, model, tokens, time].into_iter().enumerate() {
        out[i] = (x, cw);
        x += cw;
    }
    out
}

pub(super) fn draw_list(buf: &mut Buffer, area: Rect, v: &AgentsView) {
    if area.height < 2 || area.width < 30 {
        return;
    }
    let cols = columns(area.width);
    let now_x = cols[4].0 + cols[4].1 + 1;
    let head = st(MUTED, BG_PANE);
    let y = area.y + 1;
    for (i, name) in ["agent", "status", "model", "tokens", "time"].iter().enumerate() {
        if cols[i].1 > 0 {
            put_in(buf, area, area.x + cols[i].0, y, &name.to_uppercase(), head);
        }
    }
    put_in(buf, area, area.x + now_x, y, "NOW", head);

    if v.cards.is_empty() {
        put_in(
            buf,
            area,
            area.x + 2,
            y + 2,
            "No agents yet. They appear here when Claude starts one.",
            st(MUTED, BG_PANE),
        );
        return;
    }
    // Keep the selected row visible.
    let cap = area.height.saturating_sub(2) as usize;
    let sel = v.cards.iter().position(|c| c.selected).unwrap_or(0);
    let first = if sel >= cap { sel + 1 - cap } else { 0 };
    for (n, c) in v.cards.iter().skip(first).take(cap).enumerate() {
        let ry = y + 1 + n as u16;
        let bg = if c.selected { LINE } else { BG_PANE };
        if c.selected {
            fill(buf, Rect { y: ry, height: 1, ..area }, LINE);
            put_in(buf, area, area.x, ry, g(Glyph::BarLeft), st(ACCENT, LINE));
        }
        let muted = muted_on(bg);
        let name = format!("{}{}", "  ".repeat(c.depth as usize), c.name);
        let status_color = if c.selected && c.status.color() == MUTED { TEXT_2 } else { c.status.color() };
        let name_color = if c.status == CardStatus::Running { TEXT } else { TEXT_2 };
        let cell = |k: usize, s: &str, fg, buf: &mut Buffer| {
            if cols[k].1 > 1 {
                let t = truncate(s, cols[k].1 - 1);
                put_to(buf, area, area.x + cols[k].0, ry, &t, st(fg, bg), area.right());
            }
        };
        cell(0, &name, name_color, buf);
        cell(1, &c.status.label(), status_color, buf);
        cell(2, &c.model_line, muted, buf);
        cell(3, &c.tokens.map_or_else(|| "–".into(), fmt::tokens), muted, buf);
        cell(4, c.elapsed.as_deref().unwrap_or("–"), muted, buf);
        let nw = area.width.saturating_sub(now_x + 2);
        put_to(buf, area, area.x + now_x, ry, &truncate(&c.now, nw), st(TEXT_2, bg), area.right());
    }
}
