//! Limits section: 5-hour and weekly bars with the pace mark, pace text and the burn graph.

use super::model::{BurnView, LimitView, SidePanelModel};
use super::row::{Row, Section, Seg, cells_to_segs, dash, seg};
use crate::glyphs::{self, Glyph, g};
use crate::theme::*;
use crate::ui::draw::truncate;

pub fn section(m: &SidePanelModel, iw: u16) -> Section {
    let mut body = limit_rows("5-hour", m.five_hour.as_ref(), iw);
    if let Some(b) = m.burn.as_ref().filter(|b| !b.buckets.is_empty() && iw > 0) {
        body.extend(burn_rows(b, iw));
    }
    body.push(Row::blank());
    body.extend(limit_rows("weekly", m.weekly.as_ref(), iw));
    Section { title: "Limits", right: vec![seg(format!("{} = pace", g(Glyph::PaceMark)), MUTED)], body }
}

fn limit_rows(fallback: &str, l: Option<&LimitView>, iw: u16) -> Vec<Row> {
    let Some(l) = l else {
        return vec![Row::lr(vec![seg(fallback, MUTED)], vec![dash()])];
    };
    let label = if l.label.is_empty() { fallback } else { l.label.as_str() };
    let fill = if l.used_pct > 95.0 {
        DANGER
    } else if l.over {
        WARN
    } else {
        ACCENT
    };
    let pct_color = if l.used_pct > 95.0 || l.over { fill } else { TEXT };
    let mut right = vec![seg(format!("{:.0}%", l.used_pct), pct_color)];
    if l.est {
        right.push(seg(" est", MUTED));
    }
    if !l.reset_label.is_empty() {
        right.push(seg(format!(" · {}", l.reset_label), MUTED));
    }
    let mut rows = vec![Row::lr(vec![seg(label, MUTED)], right), Row::left(limit_bar(l, fill, iw))];
    if let Some(text) = l.pace_text.as_deref().filter(|t| !t.is_empty()) {
        let (arrow, color) = match (l.over, glyphs::is_ascii()) {
            (true, false) => ("▲", WARN),
            (true, true) => ("^", WARN),
            (false, false) => ("▼", ACCENT),
            (false, true) => ("v", ACCENT),
        };
        let text = text.trim_start_matches(['▲', '▼']).trim_start();
        rows.push(Row::left(vec![seg(format!("{arrow} {}", truncate(text, iw.saturating_sub(2))), color)]));
    }
    rows
}

/// Used part in `fill`, empty in `SELECT`, a TEXT `┃` at the pace point.
fn limit_bar(l: &LimitView, fill: ratatui::style::Color, iw: u16) -> Vec<Seg> {
    let n = iw as usize;
    if n == 0 {
        return vec![];
    }
    let used = ((l.used_pct / 100.0).clamp(0.0, 1.0) * n as f64).round() as usize;
    let mut cells: Vec<(&str, _)> =
        (0..n).map(|i| (g(Glyph::Block), if i < used { fill } else { SELECT })).collect();
    if let Some(p) = l.pace_pct {
        let i = ((p / 100.0).clamp(0.0, 1.0) * n as f64).round() as usize;
        cells[i.min(n - 1)] = (g(Glyph::PaceMark), TEXT);
    }
    cells_to_segs(cells)
}

/// Braille graph (one char per bucket, repeated to fill the width and centred) and its labels.
fn burn_rows(b: &BurnView, iw: u16) -> Vec<Row> {
    let n = b.buckets.len();
    let max = b.buckets.iter().copied().max().unwrap_or(0).max(1);
    let level = |v: u64| -> u8 {
        if v == 0 { 0 } else { (((v as f64 / max as f64) * 6.0).round() as u8).max(1) }
    };
    let w = iw as usize;
    let levels: Vec<u8> = if w >= n {
        let r = w / n;
        b.buckets.iter().flat_map(|&v| std::iter::repeat_n(level(v), r)).collect()
    } else {
        (0..w)
            .map(|i| {
                let lo = i * n / w;
                let hi = ((i + 1) * n / w).max(lo + 1).min(n);
                level(b.buckets[lo..hi].iter().copied().max().unwrap_or(0))
            })
            .collect()
    };
    let pad = (w - levels.len()) / 2;
    let graph: String = levels.iter().map(|&l| glyphs::braille(l)).collect();
    let labels = Row {
        left: vec![seg(b.start_label.clone(), MUTED)],
        mid: vec![seg("burn / 15 min", MUTED)],
        right: vec![seg("now", MUTED)],
    };
    vec![Row::left(vec![seg(" ".repeat(pad), ACCENT), seg(graph, ACCENT)]), labels]
}
