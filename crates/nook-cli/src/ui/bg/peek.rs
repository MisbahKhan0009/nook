//! Peek overlay (`alt+``): the process list and the tail of the selected output, over any tab.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::BgView;
use crate::glyphs::{Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{boxed, muted_on, put_in, put_right, put_to};
use crate::ui::draw::{bold, fill, st, truncate, width};
use crate::ui::glyph_ext::{Ext, x as gx};

pub fn peek_overlay(buf: &mut Buffer, area: Rect, v: &BgView) {
    let area = area.intersection(buf.area);
    let w = (area.width * 7 / 10).max(44).min(area.width);
    let h = (area.height * 6 / 10).max(10).min(area.height);
    if w < 24 || h < 6 {
        return;
    }
    let r = Rect { x: area.x + (area.width - w) / 2, y: area.y + (area.height - h) / 2, width: w, height: h };
    if !boxed(buf, area, r, ACCENT, BG_BAR, false) {
        return;
    }
    // Title sits on the top border.
    let title = " BACKGROUND ";
    let tx = put_to(buf, area, r.x + 2, r.y, title, bold(st(ACCENT, BG_BAR)), r.right() - 1);
    let close = truncate("· alt+` to close ", r.right().saturating_sub(tx + 1));
    put_to(buf, area, tx, r.y, &close, st(MUTED, BG_BAR), r.right() - 1);

    let ix = r.x + 2;
    let end = r.right() - 2;
    let inner_top = r.y + 1;
    let inner_bottom = r.bottom() - 1;
    let inner_h = inner_bottom - inner_top;
    if v.procs.is_empty() {
        put_in(buf, area, ix, inner_top + 1, "No background processes yet.", st(MUTED, BG_BAR));
        return;
    }

    // List on top (at most ~40% of the box), a rule, then the output tail.
    let list_rows = (v.procs.len() as u16).min((inner_h * 2 / 5).max(1));
    let sel = v.procs.iter().position(|p| p.selected).unwrap_or(0);
    let first = if sel >= list_rows as usize { sel + 1 - list_rows as usize } else { 0 };
    for (n, p) in v.procs.iter().skip(first).take(list_rows as usize).enumerate() {
        let y = inner_top + n as u16;
        let bg = if p.selected { LINE } else { BG_BAR };
        if p.selected {
            fill(buf, Rect { x: r.x + 1, y, width: r.width - 2, height: 1 }, LINE);
            put_in(buf, area, r.x + 1, y, g(Glyph::BarLeft), st(ACCENT, LINE));
        }
        let color = p.icon_state.color();
        let color = if p.selected && color == MUTED { TEXT_2 } else { color };
        let sw = width(&p.state_text);
        let x = put_in(buf, area, ix, y, p.icon_state.icon(), st(color, bg));
        let cmd = truncate(&p.cmd, end.saturating_sub(x + 1 + sw + 2));
        put_to(buf, area, x + 1, y, &cmd, st(TEXT, bg), end);
        put_right(buf, area, end, y, &p.state_text, st(color, bg));
    }
    let sep_y = inner_top + list_rows;
    if sep_y + 1 >= inner_bottom {
        return;
    }
    for x in r.x + 1..r.right() - 1 {
        put_in(buf, area, x, sep_y, gx(Ext::H), st(LINE, BG_BAR));
    }
    let Some(o) = &v.output else { return };
    let rows = (inner_bottom - sep_y - 1) as usize;
    let start = o.lines.len().saturating_sub(rows);
    for (n, (time, text, err)) in o.lines.iter().skip(start).enumerate() {
        let y = sep_y + 1 + n as u16;
        put_to(buf, area, ix, y, time, st(muted_on(BG_BAR), BG_BAR), end);
        let fg = if *err { WARN } else { TEXT };
        let shown = truncate(text, end.saturating_sub(ix + 10));
        put_to(buf, area, ix + 10, y, &shown, st(fg, BG_BAR), end);
    }
}
