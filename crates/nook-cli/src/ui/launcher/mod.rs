//! Launcher (design/Launcher.dc.html): filter input, recent workspaces, open-folder and
//! GitHub cards, drawn from a view model into the body between the bars.
#![allow(dead_code)]

mod cards;
mod recent;

#[cfg(test)]
mod tests;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::glyphs::{self, Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{boxed, hrule, put_in, put_right, put_to};
use crate::ui::draw::{bold, fill, st, truncate, width};
use crate::ui::glyph_ext::{Ext, x as gx};

pub const PLACEHOLDER: &str = "type to filter projects, or paste a path or git URL";
const TAGLINE: &str = "a workspace for Claude Code";
/// The design's column is 820 px wide.
const COLUMN_W: u16 = 105;

#[derive(Clone, Debug, Default)]
pub struct RecentRow {
    /// Quick-open number (1-9).
    pub n: usize,
    pub name: String,
    /// `~/dev/fund-hub`.
    pub path: String,
    /// Read in the background; `None` until known (nothing is drawn then).
    pub branch: Option<String>,
    pub ahead: u32,
    pub dirty: bool,
    /// `now`, `2h ago`, `Mon`.
    pub when: String,
    pub selected: bool,
}

#[derive(Clone, Debug, Default)]
pub struct LauncherView {
    pub input: String,
    pub recent: Vec<RecentRow>,
    /// Text of the open-folder field (`D:\projects\`).
    pub folder_input: String,
    /// `91 repos · 2 accounts`; `None` means GitHub is not connected.
    pub repos_line: Option<String>,
    /// A line under the input: (text, is_error).
    pub message: Option<(String, bool)>,
}

/// Bottom-bar hints for the launcher.
pub fn launcher_hints() -> Vec<(&'static str, &'static str)> {
    let ud = if glyphs::is_ascii() { "up/dn" } else { "↑↓" };
    vec![(ud, "move"), ("enter", "open"), ("1-9", "quick open"), ("del", "forget"), ("esc", "back")]
}

pub fn launcher_screen(buf: &mut Buffer, area: Rect, v: &LauncherView) {
    let area = area.intersection(buf.area);
    if area.width < 6 || area.height < 3 {
        return;
    }
    fill(buf, area, BG_PANE);
    let cw = area.width.saturating_sub(4).min(COLUMN_W);
    let x0 = area.x + (area.width - cw) / 2;
    let h = area.height;

    // Vertical budget: title + gap, input (+ message), gap, header + rule, rows, cards.
    let msg_h = u16::from(v.message.is_some());
    let head_fixed = 3 + msg_h + 1 + 2;
    let title_h = if h >= head_fixed + 2 + 1 { 2 } else { 0 };
    let fixed = title_h + head_fixed;
    let rows_min = (v.recent.len() as u16).clamp(1, 3);
    let cards_h = cards::cards_height(cw);
    let show_cards = h >= fixed + rows_min + 1 + cards_h;
    let cards_part = if show_cards { 1 + cards_h } else { 0 };
    let rows_cap = h.saturating_sub(fixed + cards_part).max(1);
    let rows = (v.recent.len() as u16).clamp(1, rows_cap);
    let content = (fixed + rows + cards_part).min(h);
    let mut y = area.y + (h - content) / 2;

    if title_h > 0 {
        let after = put_in(buf, area, x0, y, g(Glyph::Diamond), bold(st(ACCENT, BG_PANE)));
        put_in(buf, area, after, y, " nook", bold(st(TEXT, BG_PANE)));
        if cw > 6 + 2 + width(TAGLINE) {
            put_right(buf, area, x0 + cw, y, TAGLINE, st(MUTED, BG_PANE));
        }
        y += title_h;
    }

    draw_input(buf, area, Rect { x: x0, y, width: cw, height: 3 }, &v.input);
    y += 3;
    if let Some((text, error)) = &v.message {
        let color = if *error { DANGER } else { TEXT_2 };
        put_to(buf, area, x0 + 2, y, &truncate(text, cw.saturating_sub(4)), st(color, BG_PANE), x0 + cw);
        y += 1;
    }
    y += 1;

    put_in(buf, area, x0, y, "RECENT WORKSPACES", st(MUTED, BG_PANE));
    put_right(buf, area, x0 + cw, y, "^R", st(MUTED, BG_PANE));
    hrule(buf, area, x0, x0 + cw, y + 1);
    y += 2;
    recent::draw_recent(buf, area, x0, cw, y, rows, &v.recent);
    y += rows;

    if show_cards {
        cards::draw_cards(buf, area, x0, cw, y + 1, v);
    }
}

fn draw_input(buf: &mut Buffer, clip: Rect, r: Rect, input: &str) {
    if !boxed(buf, clip, r, SELECT, BG_BAR, false) {
        return;
    }
    let y = r.y + 1;
    let limit = r.right() - 2;
    put_in(buf, clip, r.x + 2, y, gx(Ext::Chevron), st(ACCENT, BG_BAR));
    let mut x = r.x + 4;
    if !input.is_empty() {
        x = put_to(buf, clip, x, y, input, st(TEXT, BG_BAR), limit) + 1;
    }
    put_to(buf, clip, x, y, PLACEHOLDER, st(MUTED, BG_BAR), limit);
}
