//! Left column: headline, the mode's main chart, and the share by project.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::{TimeMode, TimeView, calendar, chart};
use crate::theme::*;
use crate::ui::boxes::put_in;
use crate::ui::draw::{bold, st, width};
use crate::ui::screen_bar::rule_header;

/// Rows of the largest chart: the design's 220 px bar area and its header.
const CHART_MAX: u16 = 14;

pub(super) fn draw_main(buf: &mut Buffer, area: Rect, v: &TimeView) {
    let pad = if area.width >= 60 { 4 } else { 2 };
    if area.width < 2 * pad + 8 || area.height < 3 {
        return;
    }
    let (x0, x1) = (area.x + pad, area.right() - pad);
    let bounds = (x0, x1);
    let mut y = area.y + 1;
    draw_headline(buf, area, (x0, x1), y, v);
    y += 3;
    let bottom = area.bottom();

    let n = v.projects.len().max(1) as u16;
    let proj_h = 2 + n;
    let rest = bottom.saturating_sub(y);
    // Main chart gets what is left after the project list, if that is enough to be useful.
    let (min_h, max_h, title, right) = match v.mode {
        TimeMode::Week => (7, 2 + CHART_MAX, "By day", Some("hours")),
        TimeMode::Day => (5, 7, "Today", None),
        TimeMode::Month => (calendar::rows_needed(v.cal.as_ref(), 1) + 2, 2 + 13, "Calendar", None),
    };
    let sec_h = max_h.min(rest.saturating_sub(proj_h + 1));
    if sec_h >= min_h {
        rule_header(buf, area, bounds, y, title, MUTED, right.map(|r| (r, MUTED)));
        let (cy, ch) = (y + 2, sec_h - 2);
        match v.mode {
            TimeMode::Week => chart::draw_bars(buf, area, bounds, cy, ch, &v.bars),
            TimeMode::Day => {
                let bar_h = ch.saturating_sub(2).clamp(1, 3);
                chart::timeline(buf, area, x0, cy, x1 - x0, bar_h, v.today.as_ref());
            }
            TimeMode::Month => {
                calendar::draw_calendar(buf, area, x0, cy, x1 - x0, ch, v.cal.as_ref());
            }
        }
        y += sec_h + 1;
    }

    let note = match v.mode {
        TimeMode::Day => "share of day",
        TimeMode::Week => "share of week",
        TimeMode::Month => "share of month",
    };
    rule_header(buf, area, bounds, y, "By project", MUTED, Some((note, MUTED)));
    let cap = bottom.saturating_sub(y + 2);
    chart::draw_projects(buf, area, bounds, y + 2, cap, &v.projects);
}

/// Big number, note, change vs the last range, and the Claude / you split on the right.
fn draw_headline(buf: &mut Buffer, clip: Rect, (x0, x1): (u16, u16), y: u16, v: &TimeView) {
    let head = v.headline.as_deref().unwrap_or("–");
    let mut x = put_in(buf, clip, x0, y, head, bold(st(TEXT, BG_PANE)));
    let split_w = v.split.as_ref().map_or(0, |(a, b)| {
        width("Claude active ") + width(a) + width(" · you only ") + width(b)
    });
    let room = x1.saturating_sub(split_w + 2);
    if !v.headline_note.is_empty() && x + 2 + width(&v.headline_note) <= room {
        x = put_in(buf, clip, x + 2, y, &v.headline_note, st(MUTED, BG_PANE));
    }
    if let Some((text, up)) = &v.delta
        && x + 2 + width(text) <= room
    {
        put_in(buf, clip, x + 2, y, text, st(if *up { ACCENT } else { WARN }, BG_PANE));
    }
    if let Some((claude, you)) = &v.split
        && x1 >= x0 + split_w + width(head) + 2
    {
        let sx = x1 - split_w;
        let sx = put_in(buf, clip, sx, y, "Claude active ", st(MUTED, BG_PANE));
        let sx = put_in(buf, clip, sx, y, claude, st(TEXT, BG_PANE));
        let sx = put_in(buf, clip, sx, y, " · you only ", st(MUTED, BG_PANE));
        put_in(buf, clip, sx, y, you, st(TEXT, BG_PANE));
    }
}
