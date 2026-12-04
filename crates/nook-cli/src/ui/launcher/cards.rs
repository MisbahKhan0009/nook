//! The two cards under the recent list: open a folder, your GitHub repos.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::LauncherView;
use crate::glyphs::{Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{boxed, put_in, put_right, put_to, wrap};
use crate::ui::draw::{fill, st, truncate};

const OPEN_DESC: &str = "Browse with arrow keys, enter to open. Starts Claude Code in that folder.";
const REPOS_DESC: &str = "Pick from your connected accounts to clone and open, or create a new repo.";
const NO_GITHUB: &str = "connect GitHub in setup";
/// ` ^N new ` with one cell of padding either side.
const NEW_BTN_W: u16 = 8;

/// Narrow columns stack the cards instead of putting them side by side.
fn stacked(cw: u16) -> bool {
    cw < 64
}

fn card_widths(cw: u16) -> (u16, u16) {
    if stacked(cw) {
        (cw, cw)
    } else {
        let a = (cw - 2) / 2;
        (a, cw - 2 - a)
    }
}

fn card_height(cw: u16) -> u16 {
    let (a, b) = card_widths(cw);
    let lines = wrap(OPEN_DESC, a.saturating_sub(4)).len().max(wrap(REPOS_DESC, b.saturating_sub(4)).len());
    // Border, title, description lines, field, border.
    (lines as u16).max(1) + 4
}

pub(super) fn cards_height(cw: u16) -> u16 {
    let h = card_height(cw);
    if stacked(cw) { 2 * h + 1 } else { h }
}

pub(super) fn draw_cards(buf: &mut Buffer, clip: Rect, x0: u16, cw: u16, y: u16, v: &LauncherView) {
    let (wa, wb) = card_widths(cw);
    let h = card_height(cw);
    let ra = Rect { x: x0, y, width: wa, height: h };
    let rb = if stacked(cw) {
        Rect { x: x0, y: y + h + 1, width: wb, height: h }
    } else {
        Rect { x: x0 + wa + 2, y, width: wb, height: h }
    };
    if let Some(fr) = frame(buf, clip, ra, "Open folder", "^O", OPEN_DESC) {
        let text = truncate(&v.folder_input, fr.width.saturating_sub(3));
        fill(buf, fr, BG_BAR);
        let x = put_to(buf, clip, fr.x + 1, fr.y, &text, st(TEXT_2, BG_BAR), fr.right());
        put_to(buf, clip, x, fr.y, g(Glyph::BarLeft), st(ACCENT, BG_BAR), fr.right());
    }
    if let Some(fr) = frame(buf, clip, rb, "Your GitHub repos", "^G", REPOS_DESC) {
        let btn = if fr.width > NEW_BTN_W + 12 { NEW_BTN_W } else { 0 };
        let field = Rect { width: fr.width - btn - u16::from(btn > 0), ..fr };
        fill(buf, field, BG_BAR);
        let (text, fg) = match &v.repos_line {
            Some(t) => (t.as_str(), TEXT_2),
            None => (NO_GITHUB, MUTED),
        };
        let shown = truncate(text, field.width.saturating_sub(2));
        put_to(buf, clip, field.x + 1, field.y, &shown, st(fg, BG_BAR), field.right());
        if btn > 0 {
            let b = Rect { x: fr.right() - btn, width: btn, ..fr };
            fill(buf, b, BG_BAR);
            let x = put_to(buf, clip, b.x + 1, b.y, "^N", st(ACCENT, BG_BAR), b.right());
            put_to(buf, clip, x, b.y, " new", st(TEXT, BG_BAR), b.right());
        }
    }
}

/// Border, title row, description. Returns the one-row field rect inside, if it all fits.
fn frame(buf: &mut Buffer, clip: Rect, r: Rect, title: &str, key: &str, desc: &str) -> Option<Rect> {
    if !boxed(buf, clip, r, LINE, BG_PANE, false) {
        return None;
    }
    let (ix, end) = (r.x + 2, r.right() - 2);
    put_to(buf, clip, ix, r.y + 1, &title.to_uppercase(), st(TEXT, BG_PANE), end);
    put_right(buf, clip, end, r.y + 1, key, st(MUTED, BG_PANE));
    let lines = wrap(desc, r.width.saturating_sub(4));
    for (i, l) in lines.iter().enumerate().take(r.height.saturating_sub(4) as usize) {
        put_in(buf, clip, ix, r.y + 2 + i as u16, l, st(MUTED, BG_PANE));
    }
    Some(Rect { x: ix, y: r.bottom() - 2, width: end.saturating_sub(ix), height: 1 })
}
