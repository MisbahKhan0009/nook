//! Middle column: search box and the repo table.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::{RepoRow, ReposView};
use crate::glyphs::{Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{boxed, put_in, put_right, put_to};
use crate::ui::draw::{bold, fill, st, truncate, width};
use crate::ui::glyph_ext::{Ext, x as gx};

const LANG_W: u16 = 11;
const VIS_W: u16 = 10;
const UPD_W: u16 = 14;
const GAP: u16 = 2;
const NAME_MIN: u16 = 20;

/// Which optional columns fit, as (lang, visibility, updated).
fn columns(avail: u16) -> (bool, bool, bool) {
    let mut c = (true, true, true);
    let need = |c: (bool, bool, bool)| {
        let mut w = 0;
        for (on, cw) in [(c.0, LANG_W), (c.1, VIS_W), (c.2, UPD_W)] {
            if on {
                w += cw + GAP;
            }
        }
        w
    };
    while avail < NAME_MIN + need(c) {
        if c.0 {
            c.0 = false;
        } else if c.1 {
            c.1 = false;
        } else if c.2 {
            c.2 = false;
        } else {
            break;
        }
    }
    c
}

pub(super) fn draw_list(buf: &mut Buffer, area: Rect, v: &ReposView) {
    if area.width < 12 || area.height < 4 {
        return;
    }
    // Search box.
    let bx = area.x + 2;
    let bw = area.width - 4;
    let end = bx + bw - 2;
    if boxed(buf, area, Rect { x: bx, y: area.y, width: bw, height: 3 }, SELECT, BG_BAR, false) {
        let y = area.y + 1;
        put_in(buf, area, bx + 2, y, gx(Ext::Chevron), st(ACCENT, BG_BAR));
        let count_w = width(&v.count_text);
        let room = if count_w > 0 && bw > count_w + 12 { end - count_w - 2 } else { end };
        if v.search.is_empty() {
            put_to(buf, area, bx + 4, y, "search your repos", st(MUTED, BG_BAR), room);
        } else {
            let x = put_to(buf, area, bx + 4, y, &v.search, st(TEXT, BG_BAR), room);
            put_to(buf, area, x, y, g(Glyph::BarLeft), st(ACCENT, BG_BAR), room);
        }
        if room < end {
            put_right(buf, area, end, y, &v.count_text, st(MUTED, BG_BAR));
        }
    }

    // Column layout.
    let pad = if area.width >= 80 { 4 } else { 2 };
    let tx = area.x + pad;
    let right = area.right().saturating_sub(pad);
    let (lang, vis, upd) = columns(right.saturating_sub(tx));
    let mut cursor = right;
    let mut vis_x = right;
    let mut lang_x = right;
    if upd {
        cursor -= UPD_W + GAP;
    }
    if vis {
        vis_x = cursor - VIS_W;
        cursor = vis_x - GAP;
    }
    if lang {
        lang_x = cursor - LANG_W;
        cursor = lang_x - GAP;
    }
    let name_end = cursor;

    let hy = area.y + 3;
    let dim = st(MUTED, BG_PANE);
    put_to(buf, area, tx, hy, "REPOSITORY", dim, name_end);
    if lang {
        put_to(buf, area, lang_x, hy, "LANG", dim, lang_x + LANG_W);
    }
    if vis {
        put_to(buf, area, vis_x, hy, "VISIBILITY", dim, vis_x + VIS_W);
    }
    if upd {
        put_right(buf, area, right, hy, "UPDATED", dim);
    }

    // Rows, with one status row at the bottom for an error or a refresh in progress.
    let status = v.error.as_deref().map(|e| (e.to_string(), DANGER)).or_else(|| {
        (v.loading && !v.rows.is_empty()).then(|| ("refreshing…".to_string(), MUTED))
    });
    let top = area.y + 4;
    let bottom = area.bottom() - u16::from(status.is_some());
    if let Some((text, fg)) = &status {
        put_to(buf, area, tx, bottom, &truncate(text, right.saturating_sub(tx)), st(*fg, BG_PANE), right);
    }
    if v.rows.is_empty() {
        let (text, fg) = if v.loading { ("loading repos…", MUTED) } else { ("No repos for this owner.", MUTED) };
        if v.error.is_none() || v.loading {
            put_in(buf, area, tx, top + 1, text, st(fg, BG_PANE));
        }
        return;
    }
    let cap = bottom.saturating_sub(top).max(1) as usize;
    let sel = v.rows.iter().position(|r| r.selected).unwrap_or(0);
    let first = if sel >= cap { sel + 1 - cap } else { 0 };
    for (n, r) in v.rows.iter().skip(first).take(cap).enumerate() {
        let y = top + n as u16;
        if y >= bottom {
            break;
        }
        draw_row(buf, area, y, r, [tx, name_end, lang_x, vis_x, right], (lang, vis, upd));
    }
}

fn draw_row(buf: &mut Buffer, area: Rect, y: u16, r: &RepoRow, xs: [u16; 5], cols: (bool, bool, bool)) {
    let [tx, name_end, lang_x, vis_x, right] = xs;
    let bg = if r.selected { LINE } else { BG_PANE };
    if r.selected {
        fill(buf, Rect { y, height: 1, ..area }, LINE);
        put_in(buf, area, area.x, y, g(Glyph::BarLeft), st(ACCENT, LINE));
    }
    let dim = if r.selected { TEXT_2 } else { MUTED };
    // Local repos get a check mark; the others are indented so the names line up.
    let x = if r.local {
        let x = put_to(buf, area, tx, y, g(Glyph::Check), st(ACCENT, bg), name_end);
        put_to(buf, area, x, y, " ", st(ACCENT, bg), name_end)
    } else {
        tx + 2
    };
    let name_w = name_end.saturating_sub(x);
    let name = truncate(&r.name, name_w);
    let style = if r.selected { bold(st(TEXT, bg)) } else { st(TEXT, bg) };
    let nx = put_to(buf, area, x, y, &name, style, name_end);
    if !r.desc.is_empty() && nx + 3 < name_end {
        put_to(buf, area, nx + 2, y, &truncate(&r.desc, name_end - nx - 2), st(dim, bg), name_end);
    }
    if cols.0 {
        put_to(buf, area, lang_x, y, &truncate(&r.lang, LANG_W), st(dim, bg), lang_x + LANG_W);
    }
    if cols.1 {
        let (text, fg) = if r.private { ("private", WARN) } else { ("public", dim) };
        put_to(buf, area, vis_x, y, text, st(fg, bg), vis_x + VIS_W);
    }
    if cols.2 {
        put_right(buf, area, right, y, &truncate(&r.updated, UPD_W), st(dim, bg));
    }
}
