//! Right column: header, diff box and the commit box.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::commit::{self, tail};
use super::{DiffKind, DiffRow, ReviewView, review_header_hints};
use crate::glyphs::{Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{boxed, put_in, put_right, put_to};
use crate::ui::draw::{fill, put, st, truncate, width};
use crate::ui::glyph_ext::{Ext, x as gx};

pub(super) fn draw_right(buf: &mut Buffer, area: Rect, v: &ReviewView) {
    if area.width < 12 || area.height < 3 {
        return;
    }
    draw_header(buf, area, v);
    let avail = area.height - 1;
    let (mode, ch) = commit::plan(v, area.width, avail);
    let gap = u16::from(avail >= ch + 8 && ch > 0);
    let box_h = avail - ch - gap;
    let ml = 2u16.min(area.width / 6);
    let r = Rect { x: area.x + ml, y: area.y + 1, width: area.width - 2 * ml, height: box_h };
    draw_box(buf, area, r, v);
    if ch > 0 {
        let cr = Rect { y: area.bottom() - ch, height: ch, ..r };
        commit::draw(buf, area, cr, mode, v);
    }
}

/// Muted text color that stays readable on `bg` (MUTED is not allowed on LINE / SELECT).
fn soft(bg: Color) -> Color {
    if bg == LINE || bg == SELECT { TEXT_2 } else { MUTED }
}

fn draw_header(buf: &mut Buffer, area: Rect, v: &ReviewView) {
    let y = area.y;
    let (x, end) = (area.x + 2, area.right().saturating_sub(2));
    // Right side: the confirm question, or as many key hints as fit.
    let hunk = v.hunk_pos.map(|(i, n)| format!("hunk {i} of {n}")).unwrap_or_default();
    let ws = if v.ignore_ws { "whitespace hidden" } else { "" };
    let extra: u16 = [&hunk, &String::from(ws)].iter().map(|s| if s.is_empty() { 0 } else { 2 + width(s) }).sum();
    let title_full = v.path_title.to_uppercase();
    let hints = review_header_hints();
    let hint_w = |n: usize| -> u16 {
        hints.iter().take(n).map(|(k, l)| width(k) + 1 + width(l)).sum::<u16>() + 2 * n.saturating_sub(1) as u16
    };
    let (right_w, n_hints) = if let Some(q) = &v.confirm {
        (width(q).min(end.saturating_sub(x)), 0)
    } else {
        let mut n = hints.len();
        // Keep at least 12 cells for the title.
        while n > 0 && x + 12.min(width(&title_full)) + extra + 2 + hint_w(n) > end {
            n -= 1;
        }
        (hint_w(n), n)
    };
    let rx = end.saturating_sub(right_w);
    let left_limit = if right_w > 0 { rx.saturating_sub(2) } else { end };
    let title = truncate(&title_full, left_limit.saturating_sub(x + extra));
    let mut cx = put(buf, x, y, &title, st(ACCENT, BG_PANE), left_limit);
    for (s, c) in [(&hunk, MUTED), (&String::from(ws), WARN)] {
        if !s.is_empty() {
            cx = put(buf, cx + 2, y, s, st(c, BG_PANE), left_limit);
        }
    }
    if let Some(q) = &v.confirm {
        put(buf, rx, y, &truncate(q, right_w), st(DANGER, BG_PANE), end);
        return;
    }
    let mut hx = rx;
    for (i, (k, l)) in hints.iter().take(n_hints).enumerate() {
        if i > 0 {
            hx += 2;
        }
        hx = put(buf, hx, y, k, st(TEXT, BG_PANE), end);
        hx = put(buf, hx, y, &format!(" {l}"), st(MUTED, BG_PANE), end);
    }
}

/// Tabs become spaces and other control characters go, so the terminal never moves.
fn clean(s: &str) -> String {
    s.chars().filter_map(|c| if c == '\t' { Some(' ') } else if c.is_control() { None } else { Some(c) }).collect()
}

fn digits(n: u32) -> u16 {
    n.max(1).ilog10() as u16 + 1
}

/// Digit width for the line-number columns across all rows (at least 3).
fn num_width(rows: &[DiffRow]) -> u16 {
    let mut m = 0;
    for r in rows {
        match r {
            DiffRow::Line { old_no, new_no, .. } => m = m.max(old_no.unwrap_or(0)).max(new_no.unwrap_or(0)),
            DiffRow::Split { left, right } => {
                m = m.max(left.as_ref().map_or(0, |l| l.0)).max(right.as_ref().map_or(0, |r| r.0));
            }
            _ => {}
        }
    }
    digits(m).max(3)
}

fn draw_box(buf: &mut Buffer, clip: Rect, r: Rect, v: &ReviewView) {
    if !boxed(buf, clip, r, LINE, BG_BAR, false) {
        return;
    }
    let inner = Rect { x: r.x + 1, y: r.y + 1, width: r.width - 2, height: r.height - 2 };
    if v.rows.is_empty() {
        put_in(buf, inner, inner.x + 1, inner.y, "No diff to show for this file.", st(MUTED, BG_BAR));
        return;
    }
    let nw = num_width(&v.rows);
    let mut y = inner.y;
    for (i, row) in v.rows.iter().enumerate().skip(v.scroll) {
        if y >= inner.bottom() {
            break;
        }
        let cur = v.cursor == Some(i);
        draw_row(buf, inner, y, row, cur, nw, v.split);
        y += 1;
        if cur && let Some(text) = &v.note_input {
            if y < inner.bottom() {
                draw_input(buf, inner, y, text);
            }
            y += 1;
        }
    }
}

fn marker(kind: DiffKind) -> (&'static str, Color) {
    match kind {
        DiffKind::Context => ("  ", TEXT),
        DiffKind::Add => ("+ ", ACCENT),
        DiffKind::Del => ("- ", DANGER),
    }
}

fn num(n: Option<u32>, w: u16) -> String {
    match n {
        Some(n) => format!("{n:>w$} ", w = w as usize),
        None => " ".repeat(w as usize + 1),
    }
}

fn draw_row(buf: &mut Buffer, inner: Rect, y: u16, row: &DiffRow, cur: bool, nw: u16, split: bool) {
    let row_bg = |add: bool| {
        if cur {
            SELECT
        } else if add {
            DIFF_ADD_BG
        } else {
            BG_BAR
        }
    };
    let (x0, x1) = (inner.x + 1, inner.right().saturating_sub(1));
    match row {
        DiffRow::HunkHeader(t) => {
            let bg = row_bg(false);
            fill(buf, Rect { y, height: 1, ..inner }, bg);
            put_to(buf, inner, x0, y, &truncate(&clean(t), x1.saturating_sub(x0)), st(soft(bg), bg), x1);
        }
        DiffRow::Line { kind, old_no, new_no, text } if !split => {
            let bg = row_bg(*kind == DiffKind::Add);
            fill(buf, Rect { y, height: 1, ..inner }, bg);
            let nfg = if *kind == DiffKind::Context { soft(bg) } else { LINE_NO };
            let mut x = put_to(buf, inner, x0, y, &num(*old_no, nw), st(nfg, bg), x1);
            x = put_to(buf, inner, x, y, &num(*new_no, nw), st(nfg, bg), x1);
            let (m, fg) = marker(*kind);
            x = put_to(buf, inner, x, y, m, st(fg, bg), x1);
            put_to(buf, inner, x, y, &truncate(&clean(text), x1.saturating_sub(x)), st(if *kind == DiffKind::Context { TEXT } else { fg }, bg), x1);
        }
        DiffRow::Line { kind, old_no, new_no, text } => {
            // Unified row in split mode: context on both sides, `+` right, `-` left.
            let side = |no: Option<u32>| no.map(|n| (n, *kind, text.clone()));
            let (l, r) = match kind {
                DiffKind::Context => (side(*old_no), side(*new_no)),
                DiffKind::Add => (None, side(*new_no)),
                DiffKind::Del => (side(*old_no), None),
            };
            draw_split(buf, inner, y, l.as_ref(), r.as_ref(), cur, nw);
        }
        DiffRow::Split { left, right } => draw_split(buf, inner, y, left.as_ref(), right.as_ref(), cur, nw),
        DiffRow::Note { text, who } => {
            let bg = if cur { SELECT } else { LINE };
            fill(buf, Rect { y, height: 1, ..inner }, bg);
            put_in(buf, inner, inner.x, y, g(Glyph::BarLeft), st(WARN, bg));
            let x = put_to(buf, inner, x0 + 1, y, "note", st(WARN, bg), x1);
            let ww = width(who);
            let keep_who = x1.saturating_sub(x) > ww + 12;
            let limit = if keep_who { x1 - ww - 2 } else { x1 };
            put_to(buf, inner, x + 2, y, &truncate(&clean(text), limit.saturating_sub(x + 2)), st(TEXT, bg), limit);
            if keep_who {
                put_right(buf, inner, x1, y, who, st(TEXT_2, bg));
            }
        }
    }
    if cur && !matches!(row, DiffRow::Note { .. }) {
        put_in(buf, inner, inner.x, y, g(Glyph::TriRight), st(ACCENT, SELECT));
    }
}

type Side = (u32, DiffKind, String);

fn draw_split(buf: &mut Buffer, inner: Rect, y: u16, left: Option<&Side>, right: Option<&Side>, cur: bool, nw: u16) {
    let (x0, x1) = (inner.x + 1, inner.right().saturating_sub(1));
    let content = x1.saturating_sub(x0);
    let half = content.saturating_sub(1) / 2;
    let mid = x0 + half;
    let rx = mid + 1;
    let base = if cur { SELECT } else { BG_BAR };
    fill(buf, Rect { y, height: 1, ..inner }, base);
    let one = |buf: &mut Buffer, s: Option<&Side>, x: u16, end: u16| {
        let Some((n, kind, text)) = s else { return };
        let bg = if cur {
            SELECT
        } else if *kind == DiffKind::Add {
            fill(buf, Rect { x, y, width: end.saturating_sub(x), height: 1 }, DIFF_ADD_BG);
            DIFF_ADD_BG
        } else {
            BG_BAR
        };
        let nfg = if *kind == DiffKind::Context { soft(bg) } else { LINE_NO };
        let mut cx = put_to(buf, inner, x, y, &num(Some(*n), nw), st(nfg, bg), end);
        let (m, fg) = marker(*kind);
        cx = put_to(buf, inner, cx, y, m, st(fg, bg), end);
        let text_fg = if *kind == DiffKind::Context { TEXT } else { fg };
        put_to(buf, inner, cx, y, &truncate(&clean(text), end.saturating_sub(cx)), st(text_fg, bg), end);
    };
    one(buf, left, x0, mid);
    put_in(buf, inner, mid, y, g(Glyph::VLine), st(if cur { TEXT_2 } else { LINE }, base));
    one(buf, right, rx, x1);
}

fn draw_input(buf: &mut Buffer, inner: Rect, y: u16, text: &str) {
    let (x0, x1) = (inner.x + 1, inner.right().saturating_sub(1));
    fill(buf, Rect { y, height: 1, ..inner }, LINE);
    put_in(buf, inner, inner.x, y, g(Glyph::BarLeft), st(WARN, LINE));
    let mut x = put_to(buf, inner, x0 + 1, y, "note ", st(WARN, LINE), x1);
    x = put_to(buf, inner, x, y, gx(Ext::Chevron), st(WARN, LINE), x1);
    let shown = tail(&clean(text), x1.saturating_sub(x + 3));
    x = put_to(buf, inner, x + 1, y, &shown, st(TEXT, LINE), x1);
    put_to(buf, inner, x, y, g(Glyph::BarLeft), st(WARN, LINE), x1);
}
