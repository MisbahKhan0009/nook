//! Left column: owners (accounts and orgs) with their repo counts.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::{ReposFocus, ReposView};
use crate::glyphs::{Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{hrule, put_in, put_right, put_to};
use crate::ui::draw::{fill, st, truncate, width};
use crate::ui::headers::pane_header;

/// Draw into `area`; the last column is the border and stays untouched.
pub(super) fn draw_owners(buf: &mut Buffer, area: Rect, v: &ReposView) {
    let area = Rect { width: area.width.saturating_sub(1), ..area };
    if area.width < 8 || area.height < 2 {
        return;
    }
    pane_header(buf, Rect { height: 1, ..area }, "Owners", "", v.focus == ReposFocus::Owners);

    let footer = area.height >= 6;
    let list_bottom = if footer { area.bottom() - 2 } else { area.bottom() };
    if footer {
        hrule(buf, area, area.x, area.right(), list_bottom);
        let x = put_in(buf, area, area.x + 2, list_bottom + 1, "a", st(TEXT, BG_PANE));
        let x = put_in(buf, area, x, list_bottom + 1, " add account · ", st(MUTED, BG_PANE));
        let x = put_in(buf, area, x, list_bottom + 1, "r", st(TEXT, BG_PANE));
        put_in(buf, area, x, list_bottom + 1, " refresh", st(MUTED, BG_PANE));
    }

    let top = area.y + 1;
    if v.owners.is_empty() {
        put_in(buf, area, area.x + 2, top + 1, "No accounts connected.", st(MUTED, BG_PANE));
        return;
    }
    let cap = list_bottom.saturating_sub(top).max(1) as usize;
    let sel = v.owners.iter().position(|o| o.2).unwrap_or(0);
    let first = if sel >= cap { sel + 1 - cap } else { 0 };
    let end = area.right() - 2;
    for (n, (name, count, selected)) in v.owners.iter().skip(first).take(cap).enumerate() {
        let y = top + n as u16;
        if y >= list_bottom {
            break;
        }
        let bg = if *selected { LINE } else { BG_PANE };
        if *selected {
            fill(buf, Rect { y, height: 1, ..area }, LINE);
            put_in(buf, area, area.x, y, g(Glyph::BarLeft), st(ACCENT, LINE));
        }
        let count = count.to_string();
        let (name_fg, count_fg) = if *selected { (TEXT, TEXT_2) } else { (TEXT_2, MUTED) };
        let name = truncate(name, end.saturating_sub(area.x + 2 + width(&count) + 1));
        put_to(buf, area, area.x + 2, y, &name, st(name_fg, bg), end);
        put_right(buf, area, end, y, &count, st(count_fg, bg));
    }
}
