//! Agent graph: the main box, connectors and the agent cards.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::{AgentsView, CardStatus, CardView, Progress};
use crate::glyphs::{Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{boxed, muted_on, put_in, put_right, put_to};
use crate::ui::draw::{bold, st, truncate, width};
use crate::ui::fmt;
use crate::ui::glyph_ext::{Ext, x as gx};

pub(super) const CARD_H: u16 = 7;
const MIN_CARD_W: u16 = 22;
const PAD: u16 = 3;
const GAP: u16 = 2;
const BAR_CELLS: usize = 12;
/// Padding row, main box, three connector rows and one card row.
pub(super) const MIN_GRAPH_H: u16 = 1 + 3 + 3 + CARD_H;

/// (columns, card width) for a graph `w` cells wide.
fn grid(w: u16) -> (usize, u16) {
    let inner = w.saturating_sub(2 * PAD);
    if inner < MIN_CARD_W {
        return (1, inner);
    }
    let cols = (((inner + GAP) / (MIN_CARD_W + GAP)) as usize).clamp(1, 4);
    let cw = (inner - GAP * (cols as u16 - 1)) / cols as u16;
    (cols, cw)
}

/// Rows the graph wants for `n` cards at width `w`.
pub(super) fn needed_height(n: usize, w: u16) -> u16 {
    if n == 0 {
        return 1 + 3 + 1 + 1;
    }
    let (cols, _) = grid(w);
    let rows = n.div_ceil(cols) as u16;
    1 + 3 + 3 + rows * CARD_H + (rows - 1)
}

pub(super) fn draw_graph(buf: &mut Buffer, area: Rect, v: &AgentsView) {
    if area.is_empty() {
        return;
    }
    let (cols, cw) = grid(area.width);
    let inner = area.width.saturating_sub(2 * PAD);
    let grid_w = cols as u16 * cw + GAP * (cols as u16 - 1);
    let start = area.x + PAD + inner.saturating_sub(grid_w) / 2;
    let cx = start + grid_w / 2;
    let bottom = area.bottom();

    let mut y = area.y + 1;
    if y + 3 > bottom {
        return;
    }
    draw_main(buf, area, cx, y, v);
    y += 3;
    if v.cards.is_empty() {
        let msg = "No agents yet. They appear here when Claude starts one.";
        let mx = area.x + area.width.saturating_sub(width(msg)) / 2;
        put_in(buf, area, mx.max(area.x + 1), y + 1, msg, st(MUTED, BG_PANE));
        return;
    }
    if y + 3 + CARD_H > bottom || cw < 12 {
        return;
    }

    // Connectors: stem from main, a rule with a tee above each card of the first row.
    let dim = st(ACCENT_DIM, BG_PANE);
    let first_row = cols.min(v.cards.len());
    let centers: Vec<u16> = (0..first_row).map(|c| start + c as u16 * (cw + GAP) + cw / 2).collect();
    put_in(buf, area, cx, y, gx(Ext::V), dim);
    if first_row == 1 {
        put_in(buf, area, centers[0], y + 1, gx(Ext::V), dim);
    } else {
        for x in centers[0]..=centers[first_row - 1] {
            put_in(buf, area, x, y + 1, gx(Ext::H), dim);
        }
        for &c in &centers {
            put_in(buf, area, c, y + 1, gx(Ext::TeeDown), dim);
        }
        let junction = if centers.contains(&cx) { Ext::Cross } else { Ext::TeeUp };
        put_in(buf, area, cx, y + 1, gx(junction), dim);
    }
    for &c in &centers {
        put_in(buf, area, c, y + 2, gx(Ext::V), dim);
    }
    y += 3;

    let mut shown_rows = 0u16;
    let mut hidden = 0usize;
    for (i, card) in v.cards.iter().enumerate() {
        let (r, c) = ((i / cols) as u16, (i % cols) as u16);
        let cy = y + r * (CARD_H + 1);
        if cy + CARD_H > bottom {
            hidden += 1;
            continue;
        }
        shown_rows = shown_rows.max(r + 1);
        let indent = (card.depth as u16 * 2).min(cw / 3);
        let x0 = start + c * (cw + GAP) + indent;
        draw_card(buf, area, Rect { x: x0, y: cy, width: cw - indent, height: CARD_H }, card);
    }
    let note_y = y + shown_rows * (CARD_H + 1) - 1;
    if hidden > 0 && note_y < bottom {
        put_in(buf, area, start, note_y, &format!("+{hidden} more · v for the list"), st(MUTED, BG_PANE));
    }
}

fn draw_main(buf: &mut Buffer, clip: Rect, cx: u16, y: u16, v: &AgentsView) {
    let m = &v.main;
    let model_time = [m.model.as_str(), m.elapsed.as_str()]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" · ");
    let title = format!("{} main", g(Glyph::Diamond));
    let max_w = clip.width.saturating_sub(2 * PAD).max(8);
    let fixed = width(&title) + width(&model_time) + 4 + 6;
    let status = truncate(&m.status_text, max_w.saturating_sub(fixed));
    let mut parts = vec![title.clone()];
    if !status.is_empty() {
        parts.push(status.clone());
    }
    if !model_time.is_empty() {
        parts.push(model_time.clone());
    }
    let content: u16 = parts.iter().map(|p| width(p)).sum::<u16>() + 2 * (parts.len() as u16 - 1);
    let bw = (content + 6).min(max_w);
    let bx = cx.saturating_sub(bw / 2).max(clip.x);
    let r = Rect { x: bx, y, width: bw, height: 3 };
    if !boxed(buf, clip, r, ACCENT, BG_BAR, false) {
        return;
    }
    let lim = r.right() - 1;
    let mut x = put_to(buf, clip, r.x + 3, y + 1, &title, bold(st(ACCENT, BG_BAR)), lim);
    if !status.is_empty() {
        x = put_to(buf, clip, x + 2, y + 1, &status, st(TEXT_2, BG_BAR), lim);
    }
    if !model_time.is_empty() {
        put_to(buf, clip, x + 2, y + 1, &model_time, st(MUTED, BG_BAR), lim);
    }
}

/// Which of the 12 bar cells are lit.
fn bar_cells(p: Progress) -> Vec<bool> {
    match p {
        Progress::Ratio(r) => {
            let lit = (r.clamp(0.0, 1.0) * BAR_CELLS as f32).round() as usize;
            (0..BAR_CELLS).map(|i| i < lit).collect()
        }
        Progress::Sweep(f) => {
            let pos = f as usize % (BAR_CELLS + 3);
            (0..BAR_CELLS).map(|i| i < pos && i + 3 >= pos).collect()
        }
    }
}

fn draw_card(buf: &mut Buffer, clip: Rect, r: Rect, c: &CardView) {
    let (border, mut bg, name_color) = match c.status {
        CardStatus::Running => (ACCENT, BG_BAR, TEXT),
        CardStatus::Done | CardStatus::Queued => (SELECT, BG_PANE, TEXT_2),
        CardStatus::Failed => (DANGER, BG_BAR, TEXT),
    };
    if c.selected {
        bg = LINE;
    }
    if !boxed(buf, clip, r, border, bg, c.status == CardStatus::Queued) {
        return;
    }
    let ix = r.x + 2;
    let end = r.right() - 2;
    let iw = end.saturating_sub(ix);
    let muted = muted_on(bg);
    let dot = if c.selected && c.status.color() == MUTED { TEXT_2 } else { c.status.color() };
    let label = c.status.label();

    let name = truncate(&c.name, iw.saturating_sub(width(&label) + 1));
    put_in(buf, clip, ix, r.y + 1, &name, st(name_color, bg));
    put_right(buf, clip, end, r.y + 1, &label, st(dot, bg));
    put_to(buf, clip, ix, r.y + 2, &truncate(&c.model_line, iw), st(muted, bg), end);
    put_to(buf, clip, ix, r.y + 3, &truncate(&c.now, iw), st(TEXT_2, bg), end);

    let mut x = ix;
    for lit in bar_cells(c.progress) {
        let glyph = if lit { g(Glyph::BarFull) } else { g(Glyph::BarEmpty) };
        x = put_to(buf, clip, x, r.y + 4, glyph, st(dot, bg), end);
    }
    let tok = c.tokens.map_or_else(|| "–".to_string(), |n| format!("{} tok", fmt::tokens(n)));
    put_in(buf, clip, ix, r.y + 5, &truncate(&tok, iw), st(muted, bg));
    let time = c.elapsed.clone().unwrap_or_else(|| "–".to_string());
    if iw > width(&tok) + width(&time) + 1 {
        put_right(buf, clip, end, r.y + 5, &time, st(muted, bg));
    }
}
