//! Charts: stacked day bars, project share bars and the hour timeline.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::{DayBar, ProjectRow, TodayView, project_color};
use crate::glyphs::{self, Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{put_in, put_right, put_to};
use crate::ui::draw::{fill, st, truncate, width};

/// Widest day bar: the design's 56 px.
const BAR_W: u16 = 7;
const NO_DATA: &str = "No tracked time in this range.";
pub const IDLE_NOTE: &str = "idle after 5 min doesn't count";

/// Symbol, foreground and background for one bar cell holding `n` filled eighths (1..=8).
fn cell_look(n: u32, bottom: Color, top: Option<Color>, k: u32) -> Option<(&'static str, Color, Color)> {
    let bg = top.unwrap_or(BG_PANE);
    if glyphs::is_ascii() {
        // No partial blocks in ASCII: round to a whole cell, keeping the larger colour.
        if n < 4 {
            return None;
        }
        let fg = match top {
            Some(t) if k < 4 => t,
            _ => bottom,
        };
        return Some((g(Glyph::Block), fg, BG_PANE));
    }
    if n >= 8 && top.is_none() {
        return Some((g(Glyph::Block), bottom, BG_PANE));
    }
    let level = if n >= 8 { k } else { n };
    Some((glyphs::spark(level.saturating_sub(1) as u8), bottom, bg))
}

/// The cell at the given row (0 = bottom) of a stack whose segment ends are `bounds` (eighths).
fn stack_cell(bounds: &[u32], colors: &[Color], row: u32) -> Option<(&'static str, Color, Color)> {
    let total = *bounds.last()?;
    let lo = row * 8;
    if total <= lo {
        return None;
    }
    let hi = (lo + 8).min(total);
    let n = hi - lo;
    let seg_at = |e: u32| bounds.iter().position(|&b| e < b).unwrap_or(bounds.len() - 1);
    let (bottom, top) = (seg_at(lo), seg_at(hi - 1));
    if bottom == top {
        return cell_look(n, colors[bottom], None, n);
    }
    let k = bounds[bottom] - lo;
    if n == 8 {
        cell_look(8, colors[bottom], Some(colors[top]), k)
    } else if k * 2 >= n {
        cell_look(n, colors[bottom], None, n)
    } else {
        cell_look(n, colors[top], None, n)
    }
}

/// Stacked vertical bars in `(x0..x1, y..y+h)`: a total above each bar, a label below.
pub(super) fn draw_bars(buf: &mut Buffer, clip: Rect, (x0, x1): (u16, u16), y: u16, h: u16, bars: &[DayBar]) {
    if bars.is_empty() || x1 <= x0 || h < 4 {
        let s = truncate(NO_DATA, x1.saturating_sub(x0));
        put_in(buf, clip, x0, y + h / 2, &s, st(MUTED, BG_PANE));
        return;
    }
    let col_w = (x1 - x0) / bars.len() as u16;
    if col_w == 0 {
        return;
    }
    let bar_w = col_w.saturating_sub(3).clamp(1, BAR_W);
    let (baseline, name_y) = (y + h - 2, y + h - 1);
    let bar_rows = (h - 2) as u32;
    let max: f32 = bars.iter().map(|b| b.segs.iter().map(|s| s.0.max(0.0)).sum::<f32>()).fold(0.0, f32::max);

    for (i, b) in bars.iter().enumerate() {
        let cx = x0 + i as u16 * col_w;
        let bx = cx + (col_w - bar_w) / 2;
        let (mut cum, mut bounds, mut colors) = (0.0f32, Vec::new(), Vec::new());
        for (hours, color) in &b.segs {
            cum += hours.max(0.0);
            let e = if max > 0.0 { (cum / max * (bar_rows * 8) as f32).round() as u32 } else { 0 };
            if bounds.last().is_none_or(|&l| e > l) {
                bounds.push(e);
                colors.push(project_color(*color));
            }
        }
        let total_e = bounds.last().copied().unwrap_or(0);
        for r in 0..bar_rows {
            let Some((sym, fg, bg)) = stack_cell(&bounds, &colors, r) else { break };
            for c in 0..bar_w {
                put_in(buf, clip, bx + c, baseline - r as u16, sym, st(fg, bg));
            }
        }
        let tone = if b.today { ACCENT } else { MUTED };
        let rows_used = total_e.div_ceil(8) as u16;
        let centre = |s: &str| cx + col_w.saturating_sub(width(s)) / 2;
        let total = truncate(&b.total_text, col_w);
        put_to(buf, clip, centre(&total), baseline - rows_used, &total, st(tone, BG_PANE), cx + col_w);
        let label = truncate(&b.label, col_w);
        put_to(buf, clip, centre(&label), name_y, &label, st(tone, BG_PANE), cx + col_w);
    }
}

/// One row per project: color square, name, share bar, hours, percent.
pub(super) fn draw_projects(buf: &mut Buffer, clip: Rect, (x0, x1): (u16, u16), y: u16, cap: u16, rows: &[ProjectRow]) {
    if rows.is_empty() {
        put_in(buf, clip, x0, y, "–", st(MUTED, BG_PANE));
        return;
    }
    let w = x1.saturating_sub(x0);
    let name_w = (w / 4).clamp(8, 26);
    let bar_x = x0 + 3 + name_w + 1;
    let bar_end = x1.saturating_sub(18);
    let hours_end = x1.saturating_sub(7);
    for (i, p) in rows.iter().take(cap as usize).enumerate() {
        let y = y + i as u16;
        let color = project_color(p.color);
        put_in(buf, clip, x0, y, g(Glyph::Square), st(color, BG_PANE));
        put_to(buf, clip, x0 + 3, y, &truncate(&p.name, name_w), st(TEXT, BG_PANE), x0 + 3 + name_w);
        if bar_end > bar_x + 5 {
            let bw = bar_end - bar_x;
            let mut filled = (p.share.clamp(0.0, 1.0) * bw as f32).round() as u16;
            if p.share > 0.0 {
                filled = filled.max(1);
            }
            let low = if glyphs::is_ascii() { "-" } else { "▄" };
            for c in 0..bw {
                let (sym, fg) = if c < filled { (glyphs::spark(3), color) } else { (low, BG_BAR) };
                put_in(buf, clip, bar_x + c, y, sym, st(fg, BG_PANE));
            }
        }
        put_right(buf, clip, hours_end, y, &p.hours_text, st(TEXT, BG_PANE));
        put_right(buf, clip, x1, y, &p.pct_text, st(MUTED, BG_PANE));
    }
}

/// Hour axis, a `bar_h`-row track with colored blocks, and the idle note. Returns rows used.
pub(super) fn timeline(buf: &mut Buffer, clip: Rect, x: u16, y: u16, w: u16, bar_h: u16, t: Option<&TodayView>) -> u16 {
    if w < 10 {
        return 0;
    }
    let (a, b) = match t.map(|t| t.axis) {
        Some((a, b)) if b > a => (a as f32, b as f32),
        _ => (9.0, 21.0),
    };
    let span = b - a;
    let mut hour = a as u16;
    while hour as f32 <= b {
        let col = ((hour as f32 - a) / span * (w - 2) as f32).round() as u16;
        put_in(buf, clip, x + col, y, &format!("{hour:02}"), st(MUTED, BG_PANE));
        hour += 3;
    }
    let track = Rect { x, y: y + 1, width: w, height: bar_h };
    if track.intersection(clip) == track {
        fill(buf, track, BG_BAR);
        for (s, e, c) in t.map(|t| t.blocks.as_slice()).unwrap_or_default() {
            let to_col = |h: f32| (((h - a) / span).clamp(0.0, 1.0) * w as f32).round() as u16;
            let (cs, mut ce) = (to_col(*s), to_col(*e));
            if ce <= cs && e > s && cs < w {
                ce = cs + 1;
            }
            if ce > cs {
                fill(buf, Rect { x: x + cs, width: ce - cs, ..track }, project_color(*c));
            }
        }
    }
    put_in(buf, clip, x, y + 1 + bar_h, IDLE_NOTE, st(MUTED, BG_PANE));
    bar_h + 2
}
