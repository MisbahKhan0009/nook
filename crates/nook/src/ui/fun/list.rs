//! Left column: the game list with save text, scrolled to keep the selection in view.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::{FunView, half};
use crate::glyphs::{Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{put_in, put_to};
use crate::ui::draw::{fill, st, truncate, width};
use crate::ui::screen_bar::rule_header;

enum Row<'a> {
    Head(&'a str),
    Item(usize, &'a str, &'a str),
}

/// Draw into `area`; its last column is the border and stays untouched.
pub(super) fn draw_list(buf: &mut Buffer, area: Rect, v: &FunView) {
    if area.width < 8 || area.height < 3 {
        return;
    }
    let (x0, x1) = (area.x, area.right() - 1);
    let clip = Rect { width: area.width - 1, ..area };
    let right = format!("{} · {} saved", v.game_count(), half());
    rule_header(buf, clip, (x0, x1), area.y, "Games", MUTED, Some((&right, MUTED)));

    let mut rows: Vec<Row> = Vec::new();
    let mut flat = 0;
    for grp in &v.groups {
        rows.push(Row::Head(&grp.name));
        for it in &grp.items {
            rows.push(Row::Item(flat, &it.name, &it.save));
            flat += 1;
        }
    }
    let top = area.y + 3;
    let h = area.bottom().saturating_sub(top) as usize;
    if h == 0 || rows.is_empty() {
        return;
    }
    let sel_row = rows.iter().position(|r| matches!(r, Row::Item(i, ..) if *i == v.selected)).unwrap_or(0);
    // Stateless scroll: the selection is always the last row at worst, never off screen.
    let offset = (sel_row + 1).saturating_sub(h).min(rows.len() - 1);
    for (n, row) in rows.iter().skip(offset).take(h).enumerate() {
        let y = top + n as u16;
        match row {
            Row::Head(name) => {
                put_to(buf, clip, x0 + 2, y, &name.to_uppercase(), st(MUTED, BG_PANE), x1);
            }
            Row::Item(i, name, save) => draw_item(buf, clip, (x0, x1), y, name, save, *i == v.selected),
        }
    }
}

fn draw_item(buf: &mut Buffer, clip: Rect, (x0, x1): (u16, u16), y: u16, name: &str, save: &str, live: bool) {
    let bg = if live { SELECT } else { BG_PANE };
    fill(buf, Rect { x: x0, y, width: x1 - x0, height: 1 }.intersection(clip), bg);
    if live {
        put_in(buf, clip, x0, y, g(Glyph::BarLeft), st(ACCENT, bg));
    }
    let save = if save.is_empty() { "–" } else { save };
    let sw = width(save);
    let iw = (x1 - x0).saturating_sub(4);
    let (name_w, show_save) = if sw + 2 < iw { (iw - sw - 1, true) } else { (iw, false) };
    let name_fg = if live { TEXT } else { TEXT_2 };
    put_to(buf, clip, x0 + 2, y, &truncate(name, name_w), st(name_fg, bg), x1);
    if show_save {
        let fg = if live && save != "–" { ACCENT } else { MUTED };
        put_to(buf, clip, x1 - 2 - sw, y, save, st(fg, bg), x1);
    }
}
