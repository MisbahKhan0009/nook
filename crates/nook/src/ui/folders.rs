//! Folder browser overlay (`Ctrl+O`): the current path, a filter line and a folder list.
#![allow(dead_code)]

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::boxes::{boxed, put_in, put_to};
use super::draw::{bold, fill, st, truncate, width};
use super::glyph_ext::{Ext, x as gx};
use crate::glyphs::{self, Glyph, g};
use crate::theme::*;

#[derive(Clone, Debug, Default)]
pub struct FolderView {
    /// The directory being listed (`D:\projects`), or `drives` at the top.
    pub label: String,
    /// (name, selected).
    pub entries: Vec<(String, bool)>,
    pub filter: String,
    /// Index of the first visible entry (kept so the selection stays in view).
    pub scroll: usize,
}

/// Overlay hints; keys in TEXT, labels in MUTED.
pub fn folder_hints() -> Vec<(&'static str, &'static str)> {
    let a = glyphs::is_ascii();
    vec![
        (if a { "up/dn" } else { "↑↓" }, "move"),
        (if a { "right" } else { "→" }, "open folder"),
        (if a { "left" } else { "←" }, "up"),
        ("enter", "open here"),
        ("esc", "cancel"),
    ]
}

pub fn folder_browser(buf: &mut Buffer, area: Rect, v: &FolderView) {
    let area = area.intersection(buf.area);
    let w = (area.width * 6 / 10).max(60).min(area.width);
    let h = (area.height * 7 / 10).max(14).min(area.height);
    if w < 24 || h < 8 {
        return;
    }
    let r = Rect { x: area.x + (area.width - w) / 2, y: area.y + (area.height - h) / 2, width: w, height: h };
    if !boxed(buf, area, r, ACCENT, BG_BAR, false) {
        return;
    }
    put_to(buf, area, r.x + 2, r.y, " OPEN FOLDER ", bold(st(ACCENT, BG_BAR)), r.right() - 1);
    let (ix, end) = (r.x + 2, r.right() - 2);

    // Path, filter line, rule.
    let label = truncate_left(&v.label, end - ix);
    put_to(buf, area, ix, r.y + 1, &label, st(TEXT, BG_BAR), end);
    let fy = r.y + 2;
    let x = put_in(buf, area, ix, fy, gx(Ext::Chevron), st(ACCENT, BG_BAR));
    if v.filter.is_empty() {
        put_to(buf, area, x + 1, fy, "type to filter", st(MUTED, BG_BAR), end);
    } else {
        let after = put_to(buf, area, x + 1, fy, &v.filter, st(TEXT, BG_BAR), end);
        put_to(buf, area, after, fy, g(Glyph::BarLeft), st(ACCENT, BG_BAR), end);
    }
    for x in r.x + 1..r.right() - 1 {
        put_in(buf, area, x, r.y + 3, gx(Ext::H), st(LINE, BG_BAR));
        put_in(buf, area, x, r.bottom() - 3, gx(Ext::H), st(LINE, BG_BAR));
    }

    // Hints on the last inner row.
    let mut hx = ix;
    for (key, label) in folder_hints() {
        hx = put_to(buf, area, hx, r.bottom() - 2, key, st(TEXT, BG_BAR), end);
        hx = put_to(buf, area, hx, r.bottom() - 2, &format!(" {label}  "), st(MUTED, BG_BAR), end);
    }

    // List between the rules.
    let top = r.y + 4;
    let cap = (r.bottom() - 3).saturating_sub(top) as usize;
    if cap == 0 {
        return;
    }
    if v.entries.is_empty() {
        put_in(buf, area, ix, top, "No folders here.", st(MUTED, BG_BAR));
        return;
    }
    let sel = v.entries.iter().position(|e| e.1).unwrap_or(0);
    let mut first = v.scroll.min(v.entries.len().saturating_sub(1));
    if sel < first {
        first = sel;
    } else if sel >= first + cap {
        first = sel + 1 - cap;
    }
    for (n, (name, selected)) in v.entries.iter().skip(first).take(cap).enumerate() {
        let y = top + n as u16;
        let bg = if *selected { LINE } else { BG_BAR };
        if *selected {
            fill(buf, Rect { x: r.x + 1, y, width: r.width - 2, height: 1 }, LINE);
            put_in(buf, area, r.x + 1, y, g(Glyph::BarLeft), st(ACCENT, LINE));
        }
        let icon_fg = if *selected { TEXT_2 } else { MUTED };
        let x = put_in(buf, area, ix, y, g(Glyph::TriRight), st(icon_fg, bg));
        put_to(buf, area, x + 1, y, &truncate(name, end.saturating_sub(x + 1)), st(TEXT, bg), end);
    }
    if first + cap < v.entries.len() {
        let more = format!("+{} more", v.entries.len() - first - cap);
        let mx = end.saturating_sub(width(&more));
        put_in(buf, area, mx, r.bottom() - 3, &more, st(MUTED, BG_BAR));
    }
}

/// Keep the end of a path when it does not fit (`…ects\nook`).
fn truncate_left(s: &str, max: u16) -> String {
    if width(s) <= max {
        return s.to_string();
    }
    let keep = max.saturating_sub(1) as usize;
    let tail: String = s.chars().rev().take(keep).collect::<Vec<_>>().into_iter().rev().collect();
    format!("…{tail}")
}

#[cfg(test)]
#[path = "folders_tests.rs"]
mod tests;
