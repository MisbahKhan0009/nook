//! Left column: changed files, notes to Claude and the send button.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::{FileView, ReviewView};
use crate::glyphs::{Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{boxed, hrule, muted_on, put_in, put_to, wrap};
use crate::ui::draw::{fill, st, truncate, width};
use crate::ui::headers::pane_header;

/// Rows needed for the notes block: rule, header, then each note's rows.
fn notes_rows(v: &ReviewView, text_w: u16) -> u16 {
    2 + v.notes.iter().map(|n| 1 + wrap(&n.text, text_w).len() as u16).sum::<u16>()
}

fn base_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

pub(super) fn draw_left(buf: &mut Buffer, area: Rect, v: &ReviewView) {
    // The last column is the border and stays untouched.
    let area = Rect { width: area.width.saturating_sub(1), ..area };
    if area.width < 10 || area.height < 3 {
        return;
    }
    let right = format!("{} / {} reviewed", v.reviewed_count, v.files.len());
    pane_header(buf, Rect { height: 1, ..area }, "Changed files", &right, false);

    // Send button pinned to the bottom: boxed when there is room, one line otherwise.
    let boxed_btn = area.height >= 16;
    let btn_h: u16 = if v.queued_notes == 0 {
        0
    } else if boxed_btn {
        4
    } else {
        1
    };
    let rest = area.height - 1 - btn_h.min(area.height - 1);
    let text_w = area.width.saturating_sub(4);
    let show_notes = rest >= 9;
    let notes_alloc = if show_notes { notes_rows(v, text_w).min(rest / 2).max(3) } else { 0 };
    let files_h = rest - notes_alloc;

    let step: u16 = if files_h as usize >= v.files.len() * 2 { 2 } else { 1 };
    let mut cap = (files_h / step).max(1) as usize;
    if v.files.len() > cap && cap > 1 {
        // Keep the last row for the "+n more" line.
        cap -= 1;
    }
    let sel = v.files.iter().position(|f| f.selected).unwrap_or(0);
    let first = if sel >= cap { sel + 1 - cap } else { 0 };
    let top = area.y + 1;
    let mut y = top;
    let mut shown = 0;
    for f in v.files.iter().skip(first).take(cap) {
        draw_file(buf, area, y, f);
        y += step;
        shown += 1;
    }
    y = y.saturating_sub(step - 1);
    if first + shown < v.files.len() && y < top + files_h.max(1) {
        // Rows hidden below: say so instead of cutting silently.
        let more = format!("+{} more", v.files.len() - first - shown);
        put_in(buf, area, area.x + 2, y, &more, st(MUTED, BG_PANE));
    }

    if show_notes {
        // Right under the files (one blank row when they are not spaced), as in the design.
        let used = shown as u16 * step + u16::from(step == 1);
        let ny = top + used.min(files_h);
        let h = notes_rows(v, text_w).min(area.bottom().saturating_sub(btn_h + ny));
        draw_notes(buf, area, ny, h, v, text_w);
    }
    if v.queued_notes > 0 {
        draw_button(buf, area, boxed_btn, v.queued_notes);
    }
}

fn draw_file(buf: &mut Buffer, area: Rect, y: u16, f: &FileView) {
    let bg = if f.selected { LINE } else { BG_PANE };
    if f.selected {
        fill(buf, Rect { y, height: 1, ..area }, LINE);
        put_in(buf, area, area.x, y, g(Glyph::BarLeft), st(ACCENT, LINE));
    }
    let end = area.right().saturating_sub(2);
    // Right side: `+a -b`, zero counts left out.
    let mut parts: Vec<(String, Color)> = Vec::new();
    if f.added > 0 {
        parts.push((format!("+{}", f.added), ACCENT));
    }
    if f.removed > 0 {
        parts.push((format!("-{}", f.removed), DANGER));
    }
    let sw: u16 = parts.iter().map(|(t, _)| width(t)).sum::<u16>() + parts.len().saturating_sub(1) as u16;
    let mut sx = end.saturating_sub(sw);
    for (i, (t, c)) in parts.iter().enumerate() {
        if i > 0 {
            sx += 1;
        }
        sx = put_to(buf, area, sx, y, t, st(*c, bg), end);
    }
    let (icon, icon_fg) = if f.reviewed { (g(Glyph::Check), ACCENT) } else { (g(Glyph::Circle), TEXT) };
    let x = put_in(buf, area, area.x + 2, y, icon, st(icon_fg, bg));
    let name_fg = if f.reviewed { muted_on(bg) } else { TEXT };
    let name = truncate(base_name(&f.path), end.saturating_sub(x + 1 + sw + 1));
    put_to(buf, area, x + 1, y, &name, st(name_fg, bg), end);
}

fn draw_notes(buf: &mut Buffer, area: Rect, y: u16, h: u16, v: &ReviewView, text_w: u16) {
    if h < 2 || y + 1 >= area.bottom() {
        return;
    }
    hrule(buf, area, area.x, area.right(), y);
    pane_header(buf, Rect { y: y + 1, height: 1, ..area }, "Notes to Claude", "", false);
    let limit = (y + h).min(area.bottom());
    let mut row = y + 2;
    for n in &v.notes {
        let (loc_fg, fg) = if n.sent { (MUTED, MUTED) } else { (WARN, TEXT_2) };
        if row < limit {
            put_in(buf, area, area.x + 2, row, &truncate(&n.loc, text_w), st(loc_fg, BG_PANE));
        }
        row += 1;
        for line in wrap(&n.text, text_w) {
            if row < limit {
                put_in(buf, area, area.x + 2, row, &line, st(fg, BG_PANE));
            }
            row += 1;
        }
    }
}

fn draw_button(buf: &mut Buffer, area: Rect, boxed_btn: bool, n: usize) {
    let label = format!("  send {n} note{} to Claude", if n == 1 { "" } else { "s" });
    if boxed_btn {
        let r = Rect { x: area.x + 2, y: area.bottom() - 4, width: area.width.saturating_sub(4), height: 3 };
        if boxed(buf, area, r, ACCENT, BG_PANE, false) {
            let x = put_in(buf, area, r.x + 2, r.y + 1, "S", st(ACCENT, BG_PANE));
            put_to(buf, area, x, r.y + 1, &label, st(TEXT, BG_PANE), r.right() - 1);
            return;
        }
    }
    let y = area.bottom() - 1;
    let x = put_in(buf, area, area.x + 2, y, "S", st(ACCENT, BG_PANE));
    put_to(buf, area, x, y, &label, st(TEXT, BG_PANE), area.right());
}
