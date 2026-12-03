//! Timeline: legend, time axis and one lane per agent.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::{AgentsView, LaneRole, SegKind};
use crate::glyphs::{Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{put_in, put_to};
use crate::ui::draw::{st, truncate, width};
use crate::ui::headers::pane_header;

const LABEL_W: u16 = 15;

fn role_color(r: LaneRole) -> Color {
    match r {
        LaneRole::Main => ACCENT,
        LaneRole::Running => TEXT,
        LaneRole::Done => TEXT_2,
        LaneRole::Queued => MUTED,
    }
}

/// `spaced`: a blank row between lanes (the design's gap); otherwise lanes are adjacent.
pub(super) fn draw_timeline(buf: &mut Buffer, area: Rect, v: &AgentsView, spaced: bool) {
    if area.height < 3 || area.width < 24 {
        return;
    }
    pane_header(buf, Rect { height: 1, ..area }, "Timeline", "", false);
    draw_legend(buf, area);

    let bx = area.x + 2 + LABEL_W;
    let right = area.right().saturating_sub(2);
    let bw = right.saturating_sub(bx);
    draw_axis(buf, area, bx, bw, &v.axis);

    let step = if spaced { 2 } else { 1 };
    for (i, lane) in v.lanes.iter().enumerate() {
        let y = area.y + 2 + i as u16 * step;
        if y >= area.bottom() {
            break;
        }
        let label = if lane.color_role == LaneRole::Main { format!("{} {}", g(Glyph::Diamond), lane.name) } else { lane.name.clone() };
        let name = truncate(&label, LABEL_W - 1);
        put_in(buf, area, area.x + 2, y, &name, st(role_color(lane.color_role), BG_PANE));
        if bw < 4 {
            continue;
        }
        for x in bx..bx + bw {
            put_in(buf, area, x, y, " ", st(TEXT, BG_BAR));
        }
        for &(s, e, kind) in &lane.segs {
            let (s, e) = (s.clamp(0.0, 1.0), e.clamp(0.0, 1.0));
            if e <= s {
                continue;
            }
            let c0 = (s * bw as f32).round() as u16;
            let c1 = ((e * bw as f32).round() as u16).max(c0 + 1).min(bw);
            for x in c0..c1 {
                put_in(buf, area, bx + x, y, " ", st(TEXT, kind.color()));
            }
        }
    }
}

/// `■ read  ■ edit  ■ shell  ■ thinking`, right-aligned on the header row.
fn draw_legend(buf: &mut Buffer, area: Rect) {
    let items = [
        (SegKind::Read, "read"),
        (SegKind::Edit, "edit"),
        (SegKind::Shell, "shell"),
        (SegKind::Thinking, "thinking"),
    ];
    let sq = g(Glyph::Square);
    let total: u16 = items.iter().map(|(_, l)| 2 + width(l)).sum::<u16>() + 2 * (items.len() as u16 - 1);
    let mut x = area.right().saturating_sub(total + 2);
    if x < area.x + 14 {
        return;
    }
    for (i, (kind, label)) in items.iter().enumerate() {
        if i > 0 {
            x += 2;
        }
        x = put_in(buf, area, x, area.y, sq, st(kind.color(), BG_PANE));
        x = put_in(buf, area, x, area.y, &format!(" {label}"), st(MUTED, BG_PANE));
    }
}

/// Labels spread edge to edge (CSS `space-between`); the last one ends at the bar's right edge.
fn draw_axis(buf: &mut Buffer, area: Rect, bx: u16, bw: u16, axis: &[String]) {
    let y = area.y + 1;
    let k = axis.len() as u16;
    if k == 0 || bw == 0 {
        return;
    }
    let used: u16 = axis.iter().map(|a| width(a)).sum();
    if used + (k - 1) > bw {
        // Too tight: first and last only.
        put_to(buf, area, bx, y, &axis[0], st(MUTED, BG_PANE), bx + bw);
        if k > 1 {
            let last = &axis[axis.len() - 1];
            let lx = (bx + bw).saturating_sub(width(last));
            if lx > bx + width(&axis[0]) {
                put_in(buf, area, lx, y, last, st(MUTED, BG_PANE));
            }
        }
        return;
    }
    let free = bw - used;
    let gaps = (k - 1).max(1);
    let mut x = bx;
    for (i, label) in axis.iter().enumerate() {
        put_in(buf, area, x, y, label, st(MUTED, BG_PANE));
        let gap = free * (i as u16 + 1) / gaps - free * i as u16 / gaps;
        x += width(label) + gap;
    }
}
