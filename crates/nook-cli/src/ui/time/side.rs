//! Right column: today's timeline, the 4-week heatmap and the month summary.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::{TimeView, chart, heat_color};
use crate::glyphs::{self, Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{hrule, put_in, put_to};
use crate::ui::draw::{fill, st, truncate, width};
use crate::ui::screen_bar::rule_header;

pub const FOOTER_KEY: &str = "e";
pub const FOOTER_TEXT: &str = " export csv · stored in ~/.nook/time.jsonl";
const DAYS: [&str; 7] = ["M", "T", "W", "T", "F", "S", "S"];

/// Draw into `area`; its first column is the border and stays untouched.
pub(super) fn draw_side(buf: &mut Buffer, area: Rect, v: &TimeView) {
    if area.width < 20 || area.height < 4 {
        return;
    }
    let (x0, x1) = (area.x + 1, area.right());
    let (ix, end) = (area.x + 3, area.right() - 2);
    let iw = end - ix;

    // Footer pinned to the bottom when there is room.
    let mut limit = area.bottom();
    if area.height >= 16 {
        limit -= 2;
        hrule(buf, area, x0, x1, limit);
        let x = put_in(buf, area, ix, limit + 1, FOOTER_KEY, st(TEXT, BG_PANE));
        let rest = truncate(FOOTER_TEXT, end.saturating_sub(x));
        put_in(buf, area, x, limit + 1, &rest, st(MUTED, BG_PANE));
    }
    let clip = Rect { height: limit - area.y, ..area };
    let roomy = area.height >= 40;
    let mut y = area.y;

    // TODAY: total, hour axis, track.
    let total = v.today.as_ref().map(|t| t.total.as_str()).filter(|t| !t.is_empty()).unwrap_or("–");
    rule_header(buf, clip, (x0, x1), y, "Today", MUTED, Some((total, TEXT)));
    y += 2 + u16::from(roomy);
    if y + 3 > limit {
        return;
    }
    y += chart::timeline(buf, clip, ix, y, iw, 1, v.today.as_ref());
    y += 1 + u16::from(roomy);

    // LAST 4 WEEKS: weekday letters, 4 rows of cells, legend.
    let cell_h: u16 = if y + 2 + 1 + 8 + 1 + 6 <= limit { 2 } else { 1 };
    let heat_h = 2 + 1 + 4 * cell_h + 1;
    if y + heat_h > limit {
        return;
    }
    rule_header(buf, clip, (x0, x1), y, "Last 4 weeks", MUTED, None);
    y += 2;
    draw_heat(buf, clip, (ix, iw), y, cell_h, &v.heat);
    y += 1 + 4 * cell_h + 1 + 1;

    // THIS MONTH: key / value rows.
    if y + 2 + 4 > limit {
        return;
    }
    rule_header(buf, clip, (x0, x1), y, "This month", MUTED, None);
    y += 3;
    let m = v.month.as_ref();
    let rows = [
        ("total", m.map(|m| m.total.as_str()), TEXT),
        ("daily average", m.map(|m| m.daily_avg.as_str()), TEXT),
        ("longest day", m.map(|m| m.longest.as_str()), TEXT),
        ("top project", m.map(|m| m.top_project.as_str()), ACCENT),
    ];
    let vx = ix + iw / 2;
    for (key, val, fg) in rows {
        put_in(buf, clip, ix, y, key, st(MUTED, BG_PANE));
        let val = val.filter(|s| !s.is_empty());
        let fg = if val.is_some() { fg } else { MUTED };
        put_to(buf, clip, vx, y, &truncate(val.unwrap_or("–"), end.saturating_sub(vx)), st(fg, BG_PANE), end);
        y += 1;
    }
}

/// Weekday letters, 4 weeks of cells (Monday first) and the `less ■■■■ more` legend.
fn draw_heat(buf: &mut Buffer, clip: Rect, (ix, iw): (u16, u16), y: u16, cell_h: u16, heat: &[u8]) {
    let cw = (iw.saturating_sub(6) / 7).max(1);
    let pitch = cw + 1;
    for (c, d) in DAYS.iter().enumerate() {
        put_in(buf, clip, ix + c as u16 * pitch + cw / 2, y, d, st(MUTED, BG_PANE));
    }
    for week in 0..4u16 {
        for c in 0..7u16 {
            let level = heat.get((week * 7 + c) as usize).copied().unwrap_or(0);
            let color = heat_color(level);
            let r = Rect { x: ix + c * pitch, y: y + 1 + week * cell_h, width: cw, height: cell_h };
            if r.intersection(clip) != r {
                continue;
            }
            if cell_h == 2 {
                // Half a row of gap above each cell, like the design's 4 px gutter.
                for dx in 0..cw {
                    put_in(buf, clip, r.x + dx, r.y, glyphs::spark(3), st(color, BG_PANE));
                }
                fill(buf, Rect { y: r.y + 1, height: 1, ..r }, color);
            } else {
                fill(buf, r, color);
            }
        }
    }
    let ly = y + 1 + 4 * cell_h;
    let legend_w = width("less ") + 4 * 2 - 1 + width(" more");
    let mut x = (ix + iw).saturating_sub(legend_w);
    x = put_in(buf, clip, x, ly, "less ", st(MUTED, BG_PANE));
    for level in 0..4u8 {
        x = put_in(buf, clip, x, ly, g(Glyph::Square), st(heat_color(level), BG_PANE));
        if level < 3 {
            x += 1;
        }
    }
    put_in(buf, clip, x, ly, " more", st(MUTED, BG_PANE));
}
