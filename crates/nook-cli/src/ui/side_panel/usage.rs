//! Usage section: context bar with its split, legend, and `in / out · cost`.

use super::model::{ContextView, SidePanelModel};
use super::row::{Row, Section, Seg, cells_to_segs, dash, fit, seg, segs_width};
use crate::glyphs::{Glyph, g};
use crate::theme::*;
use crate::ui::draw::width;
use crate::ui::fmt::{tokens, usd};

pub fn section(m: &SidePanelModel, iw: u16) -> Section {
    let mut body = Vec::new();
    let label = vec![seg("context", MUTED)];
    match &m.context {
        Some(c) => {
            let color = if c.pct >= 95.0 {
                DANGER
            } else if c.compact_pct > 0 && c.pct >= f64::from(c.compact_pct) {
                WARN
            } else {
                ACCENT
            };
            let right = vec![
                seg(format!("{} / {} ", tokens(c.used), tokens(c.size)), TEXT),
                seg(format!("{:.0}%", c.pct), color),
            ];
            body.push(Row::lr(label, right));
            body.push(Row::left(context_bar(c, iw)));
            let legend = legend(c, iw);
            if !legend.is_empty() {
                body.push(Row::left(legend));
            }
        }
        None => body.push(Row::lr(label, vec![dash()])),
    }
    body.push(io_row(m, iw));
    Section { title: "Usage", right: vec![], body }
}

/// `█` cells: sys, files, chat, empty; a WARN `▕` at the compact threshold.
fn context_bar(c: &ContextView, iw: u16) -> Vec<Seg> {
    let n = iw as usize;
    if n == 0 {
        return vec![];
    }
    let filled = (c.pct / 100.0).clamp(0.0, 1.0) * n as f64;
    let bounds = match c.split {
        Some((a, b, d)) if a + b + d > 0 => {
            let sum = (a + b + d) as f64;
            [a as f64, (a + b) as f64, (a + b + d) as f64].map(|v| (filled * v / sum).round() as usize)
        }
        _ => {
            let f = filled.round() as usize;
            [0, f, f] // no split: the used part is all ACCENT
        }
    };
    let mut cells: Vec<(&str, _)> = (0..n)
        .map(|i| {
            let color = if i < bounds[0] {
                ACCENT_DIM
            } else if i < bounds[1] {
                ACCENT
            } else if i < bounds[2] {
                TEXT_2
            } else {
                SELECT
            };
            (g(Glyph::Block), color)
        })
        .collect();
    if c.compact_pct > 0 {
        let i = ((f64::from(c.compact_pct) / 100.0 * n as f64).round() as usize).min(n - 1);
        cells[i] = (g(Glyph::TickRight), WARN);
    }
    cells_to_segs(cells)
}

/// `■ sys 26k ■ files 58k ■ chat 40k est`, plus ` ▕ compact` when it fits.
fn legend(c: &ContextView, iw: u16) -> Vec<Seg> {
    let compact = || vec![seg(" ", MUTED), seg(g(Glyph::TickRight), WARN), seg(" compact", MUTED)];
    let Some((sys, files, chat)) = c.split else {
        return if c.compact_pct > 0 && segs_width(&compact()) <= iw { compact()[1..].to_vec() } else { vec![] };
    };
    // `~` marks each number as an estimate when the full `est` label does not fit.
    let build = |tilde: &str, est: &str| -> Vec<Seg> {
        vec![
            seg(g(Glyph::Square), ACCENT_DIM),
            seg(format!(" sys {tilde}{} ", tokens(sys)), MUTED),
            seg(g(Glyph::Square), ACCENT),
            seg(format!(" files {tilde}{} ", tokens(files)), MUTED),
            seg(g(Glyph::Square), TEXT_2),
            seg(format!(" chat {tilde}{}{est}", tokens(chat)), MUTED),
        ]
    };
    let mut full = build("", " est");
    if segs_width(&full) > iw {
        let tilde = build("~", "");
        full = if segs_width(&tilde) <= iw { tilde } else { build("", "") };
    }
    if c.compact_pct > 0 {
        let mut with = full.clone();
        with.extend(compact());
        if segs_width(&with) <= iw {
            return with;
        }
    }
    full
}

fn io_row(m: &SidePanelModel, iw: u16) -> Row {
    let t = |v: Option<u64>| v.map_or("–".to_string(), tokens);
    let counts = format!("{} / {}", t(m.tokens_in), t(m.tokens_out));
    let right: Vec<Seg> = if m.tokens_in.is_none() && m.tokens_out.is_none() && m.cost_usd.is_none() {
        vec![dash()]
    } else {
        let full = format!("{counts} · {}", m.cost_usd.map_or("–".to_string(), usd));
        // Keep room for the shortest label; drop the cost when the full text is too wide.
        let text = if width(&full) + 3 <= iw { full } else { counts };
        vec![seg(text, TEXT)]
    };
    let avail = iw.saturating_sub(segs_width(&right) + 1);
    let label = fit(&["in / out · cost", "in / out", "io"], avail);
    Row::lr(vec![seg(label, MUTED)], right)
}
