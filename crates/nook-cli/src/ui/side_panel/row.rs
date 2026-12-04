//! Row model for the side panel: colored left / middle / right segments and their drawers.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::theme::*;
use crate::ui::draw::{fill, put, st, width};

pub type Seg = (String, Color);

pub fn seg(text: impl Into<String>, color: Color) -> Seg {
    (text.into(), color)
}

/// The `–` placeholder for unknown values.
pub fn dash() -> Seg {
    seg("–", MUTED)
}

pub fn segs_width(s: &[Seg]) -> u16 {
    s.iter().map(|(t, _)| width(t)).sum()
}

/// Longest candidate that fits in `avail` cells (the last one when none does).
pub fn fit<'a>(cands: &[&'a str], avail: u16) -> &'a str {
    cands.iter().find(|c| width(c) <= avail).or(cands.last()).copied().unwrap_or("")
}

/// Merge runs of cells with the same color into segments.
pub fn cells_to_segs(cells: Vec<(&str, Color)>) -> Vec<Seg> {
    let mut out: Vec<Seg> = Vec::new();
    for (glyph, color) in cells {
        match out.last_mut() {
            Some((t, c)) if *c == color => t.push_str(glyph),
            _ => out.push((glyph.to_string(), color)),
        }
    }
    out
}

#[derive(Clone, Debug, Default)]
pub struct Row {
    pub left: Vec<Seg>,
    pub mid: Vec<Seg>,
    pub right: Vec<Seg>,
}

impl Row {
    pub fn blank() -> Self {
        Self::default()
    }
    pub fn lr(left: Vec<Seg>, right: Vec<Seg>) -> Self {
        Self { left, mid: vec![], right }
    }
    pub fn left(left: Vec<Seg>) -> Self {
        Self::lr(left, vec![])
    }
    pub fn is_blank(&self) -> bool {
        self.left.is_empty() && self.mid.is_empty() && self.right.is_empty()
    }
}

/// One titled block: a header row and its body rows (without padding rows).
#[derive(Clone, Debug)]
pub struct Section {
    pub title: &'static str,
    pub right: Vec<Seg>,
    pub body: Vec<Row>,
}

fn draw_segs(buf: &mut Buffer, mut x: u16, y: u16, segs: &[Seg], bg: Color, limit: u16) -> u16 {
    for (text, color) in segs {
        x = put(buf, x, y, text, st(*color, bg), limit);
    }
    x
}

/// Draw `row` in columns `x0..x1` of row `y`. Left is clipped before it can touch the right
/// part; the middle part is skipped when it does not fit between them.
pub fn draw_row(buf: &mut Buffer, y: u16, x0: u16, x1: u16, row: &Row) {
    if x1 <= x0 {
        return;
    }
    let iw = x1 - x0;
    let (lw, mw, rw) = (segs_width(&row.left), segs_width(&row.mid), segs_width(&row.right));
    let rx = if rw >= iw { x0 } else { x1 - rw };
    if rw < iw {
        let limit = if rw > 0 { rx.saturating_sub(1).max(x0) } else { x1 };
        draw_segs(buf, x0, y, &row.left, BG_PANE, limit);
    }
    if mw > 0 && mw < iw {
        let mx = x0 + (iw - mw) / 2;
        let left_ok = lw == 0 || mx > x0 + lw;
        let right_ok = rw == 0 || mx + mw < rx;
        if left_ok && right_ok {
            draw_segs(buf, mx, y, &row.mid, BG_PANE, x1);
        }
    }
    draw_segs(buf, rx, y, &row.right, BG_PANE, x1);
}

/// `LINE` section header across `area`'s width. MUTED is not allowed on `LINE`: it becomes `TEXT_2`.
pub fn draw_header(buf: &mut Buffer, area: Rect, y: u16, title: &str, right: &[Seg]) {
    let band = Rect { y, height: 1, ..area };
    fill(buf, band, LINE);
    let end = band.right();
    let after = put(buf, band.x + 2, y, &title.to_uppercase(), st(TEXT_2, LINE), end);
    let rw = segs_width(right);
    if rw > 0 && end >= rw + 2 {
        let rx = end - rw - 2;
        if rx > after {
            let mapped: Vec<Seg> =
                right.iter().map(|(t, c)| (t.clone(), if *c == MUTED { TEXT_2 } else { *c })).collect();
            draw_segs(buf, rx, y, &mapped, LINE, end);
        }
    }
}
