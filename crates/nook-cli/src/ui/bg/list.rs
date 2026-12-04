//! Left column: the processes Claude started.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::ProcView;
use crate::glyphs::{Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{hrule, muted_on, put_in, put_right, put_to, wrap};
use crate::ui::draw::{fill, st, truncate, width};
use crate::ui::headers::pane_header;

pub const FOOTER: &str = "Shown the moment Claude runs a command in the background. Nothing runs hidden.";
/// Rows per item: two lines and a separator.
const ITEM_H: u16 = 3;

/// Draw into `area`; the last column is the border and stays untouched.
pub(super) fn draw_list(buf: &mut Buffer, area: Rect, procs: &[ProcView]) {
    let area = Rect { width: area.width.saturating_sub(1), ..area };
    if area.width < 10 || area.height < 2 {
        return;
    }
    pane_header(buf, Rect { height: 1, ..area }, "Processes Claude started", "this session", false);

    // Footer pinned to the bottom when there is room.
    let lines = wrap(FOOTER, area.width.saturating_sub(4));
    let footer_h = lines.len() as u16 + 1;
    let show_footer = area.height >= footer_h + 6;
    let list_bottom = if show_footer { area.bottom() - footer_h } else { area.bottom() };
    if show_footer {
        hrule(buf, area, area.x, area.right(), list_bottom);
        for (i, l) in lines.iter().enumerate() {
            put_in(buf, area, area.x + 2, list_bottom + 1 + i as u16, l, st(MUTED, BG_PANE));
        }
    }

    let top = area.y + 1;
    if procs.is_empty() {
        put_in(buf, area, area.x + 2, top + 1, "No background processes yet.", st(MUTED, BG_PANE));
        return;
    }
    let cap = (list_bottom.saturating_sub(top) / ITEM_H).max(1) as usize;
    let sel = procs.iter().position(|p| p.selected).unwrap_or(0);
    let first = if sel >= cap { sel + 1 - cap } else { 0 };
    for (n, p) in procs.iter().skip(first).enumerate() {
        let y = top + n as u16 * ITEM_H;
        if y + 2 > list_bottom {
            break;
        }
        draw_item(buf, area, y, p);
        if y + 2 < list_bottom {
            hrule(buf, area, area.x, area.right(), y + 2);
        }
    }
}

fn draw_item(buf: &mut Buffer, area: Rect, y: u16, p: &ProcView) {
    let bg = if p.selected { LINE } else { BG_PANE };
    if p.selected {
        fill(buf, Rect { y, height: 2, ..area }, LINE);
        put_in(buf, area, area.x, y, g(Glyph::BarLeft), st(ACCENT, LINE));
        put_in(buf, area, area.x, y + 1, g(Glyph::BarLeft), st(ACCENT, LINE));
    }
    let color = p.icon_state.color();
    let color = if p.selected && color == MUTED { TEXT_2 } else { color };
    let end = area.right() - 2;
    let x0 = area.x + 2;
    let sw = width(&p.state_text);
    let x = put_in(buf, area, x0, y, p.icon_state.icon(), st(color, bg));
    let cmd = truncate(&p.cmd, end.saturating_sub(x + 1 + sw + 2));
    put_to(buf, area, x + 1, y, &cmd, st(TEXT, bg), end);
    put_right(buf, area, end, y, &p.state_text, st(color, bg));

    let muted = muted_on(bg);
    let meta_w = width(&p.meta);
    let by = truncate(&p.by, end.saturating_sub(x0 + meta_w + 2));
    put_to(buf, area, x0, y + 1, &by, st(muted, bg), end);
    put_right(buf, area, end, y + 1, &p.meta, st(muted, bg));
}
