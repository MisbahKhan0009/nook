//! The recent workspaces list.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::RecentRow;
use crate::glyphs::{Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{put_in, put_right, put_to};
use crate::ui::draw::{bold, fill, st, truncate, width};

/// Draw up to `cap` rows starting at `y`, in the 105-column block at `x0`.
pub(super) fn draw_recent(buf: &mut Buffer, clip: Rect, x0: u16, cw: u16, y: u16, cap: u16, rows: &[RecentRow]) {
    if rows.is_empty() {
        let s = truncate("No workspaces yet. Open a folder or a repo below.", cw.saturating_sub(3));
        put_in(buf, clip, x0 + 3, y, &s, st(MUTED, BG_PANE));
        return;
    }
    let cap = cap.max(1) as usize;
    let sel = rows.iter().position(|r| r.selected).unwrap_or(0);
    let first = if sel >= cap { sel + 1 - cap } else { 0 };

    // Columns: n, name, path (flexible), branch, when (right-aligned).
    let right = x0 + cw - 2;
    let when_w: u16 = if cw >= 40 { 10 } else { 0 };
    let branch_w: u16 = if cw >= 56 { 14 } else { 0 };
    let name_x = x0 + 6;
    let name_w = (cw * 27 / 100).clamp(10, 28).min(cw.saturating_sub(10));
    let path_x = name_x + name_w + 2;
    let branch_x = right.saturating_sub(when_w + branch_w + u16::from(branch_w > 0));
    let path_end = branch_x.saturating_sub(2);
    let show_path = path_end >= path_x + 8;

    for (i, r) in rows.iter().skip(first).take(cap).enumerate() {
        let y = y + i as u16;
        let bg = if r.selected { LINE } else { BG_PANE };
        if r.selected {
            fill(buf, Rect { x: x0, y, width: cw, height: 1 }, LINE);
            put_in(buf, clip, x0, y, g(Glyph::BarLeft), st(ACCENT, LINE));
        }
        // MUTED is not allowed on LINE: the selected row uses TEXT_2 instead.
        let (n_fg, path_fg, when_fg) = if r.selected { (ACCENT, TEXT_2, TEXT_2) } else { (MUTED, MUTED, MUTED) };
        put_in(buf, clip, x0 + 2, y, &r.n.to_string(), st(n_fg, bg));
        let name_style = if r.selected { bold(st(TEXT, bg)) } else { st(TEXT, bg) };
        let name_lim = if show_path { name_x + name_w } else { right.saturating_sub(when_w + branch_w) };
        let name = truncate(&r.name, name_lim.saturating_sub(name_x));
        put_to(buf, clip, name_x, y, &name, name_style, name_lim);
        if show_path {
            let p = truncate(&r.path, path_end - path_x);
            put_to(buf, clip, path_x, y, &p, st(path_fg, bg), path_end);
        }
        if branch_w > 0 {
            draw_branch(buf, clip, branch_x, branch_w, y, r, bg);
        }
        if when_w > 0 {
            put_right(buf, clip, right, y, &truncate(&r.when, when_w), st(when_fg, bg));
        }
    }
}

/// `main ↑2 ●`: the branch (accent when ahead of its remote), ahead count, dirty marker.
fn draw_branch(buf: &mut Buffer, clip: Rect, x: u16, w: u16, y: u16, r: &RecentRow, bg: Color) {
    let Some(branch) = &r.branch else { return };
    let ahead = if r.ahead > 0 { format!(" {}{}", g(Glyph::Up), r.ahead) } else { String::new() };
    let dirty = if r.dirty { format!(" {}", g(Glyph::Dot)) } else { String::new() };
    let room = w.saturating_sub(width(&ahead) + width(&dirty));
    let fg = if r.ahead > 0 { ACCENT } else { TEXT_2 };
    let mut cx = put_to(buf, clip, x, y, &truncate(branch, room.max(4)), st(fg, bg), x + w);
    cx = put_to(buf, clip, cx, y, &ahead, st(ACCENT, bg), x + w);
    put_to(buf, clip, cx, y, &dirty, st(WARN, bg), x + w);
}
