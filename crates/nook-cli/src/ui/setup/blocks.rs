//! The blocks a setup card is made of (`Block`), drawn top to bottom into one column.
#![allow(dead_code)]

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use super::{AccountRow, Block, CheckRow, CheckState, spinner};
use crate::glyphs::{self, Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{boxed, put_in, put_right, put_to, wrap};
use crate::ui::draw::{bold, fill, st, truncate, width};
use crate::ui::glyph_ext::{Ext, x as gx};
use crate::ui::repos::Tone;

/// Background of the card (`BG_BAR`: an inset box in the palette).
const BG: Color = BG_BAR;
/// Width of the key column of a `Table` (the design's 110 px).
const KEY_COL: u16 = 12;

/// Where to draw: the buffer, the clip rectangle and the spinner frame.
pub struct Cx<'a> {
    pub buf: &'a mut Buffer,
    pub clip: Rect,
    pub spin: usize,
}

impl Cx<'_> {
    pub fn put(&mut self, x: u16, y: u16, w: u16, s: &str, style: Style) -> u16 {
        put_to(self.buf, self.clip, x, y, s, style, x.saturating_add(w))
    }

    /// Wrapped paragraph; returns the next free row.
    pub fn para(&mut self, x: u16, y: u16, w: u16, s: &str, style: Style) -> u16 {
        let mut y = y;
        for line in wrap(s, w) {
            self.put(x, y, w, &line, style);
            y += 1;
        }
        y
    }

    /// Small uppercase section label.
    fn label(&mut self, x: u16, y: u16, w: u16, s: &str) -> u16 {
        self.put(x, y, w, &s.to_uppercase(), st(MUTED, BG));
        y + 1
    }
}

fn is_side(b: &Block) -> bool {
    matches!(b, Block::Waiting { .. } | Block::KeyRow { .. })
}

/// Draw `blocks` in a column at (`x`, `y`) `w` cells wide; returns the next free row.
pub fn flow(cx: &mut Cx, x: u16, y: u16, w: u16, blocks: &[&Block]) -> u16 {
    let mut y = y;
    let mut prev_num = false;
    let mut i = 0;
    while i < blocks.len() {
        let b = blocks[i];
        let is_num = matches!(b, Block::Numbered { .. });
        if i > 0 {
            y += u16::from(!(is_num && prev_num));
        }
        prev_num = is_num;
        i += 1;
        y = match b {
            Block::Numbered { n, text, value, emphasis } => {
                if let (true, Some(code)) = (*emphasis, value) {
                    let top = numbered(cx, x, y, w, *n, text, None);
                    let side: Vec<&Block> = blocks[i..].iter().copied().take_while(|b| is_side(b)).collect();
                    let (end, used) = code_box(cx, x, top + 1, w, code, &side);
                    i += used;
                    end
                } else {
                    numbered(cx, x, y, w, *n, text, value.as_deref())
                }
            }
            Block::Waiting { text } => waiting(cx, x, y, w, text),
            Block::KeyRow { keys } => key_row(cx, x, y, w, keys),
            Block::Table { title, rows } => table(cx, x, y, w, title, rows),
            Block::Accounts { rows } => accounts(cx, x, y, w, rows),
            Block::Checks { rows, cursor } => checks(cx, x, y, w, rows, *cursor),
            Block::Plan { lines } => plan(cx, x, y, w, lines),
            Block::Input { label, value, cursor } => input(cx, x, y, w, label, value, *cursor),
            Block::Note { text } => cx.para(x, y, w, text, st(MUTED, BG)),
        };
    }
    y
}

fn numbered(cx: &mut Cx, x: u16, y: u16, w: u16, n: usize, text: &str, inline: Option<&str>) -> u16 {
    cx.put(x, y, w, &n.to_string(), st(MUTED, BG));
    let (tx, tw) = (x + 3, w.saturating_sub(3));
    let lines = wrap(text, tw);
    let mut yy = y;
    let mut last_end = tx;
    for line in &lines {
        last_end = cx.put(tx, yy, tw, line, st(TEXT, BG));
        yy += 1;
    }
    if lines.is_empty() {
        yy += 1;
    }
    if let Some(v) = inline {
        let row = yy - 1;
        if last_end + 1 + width(v) <= tx + tw {
            cx.put(last_end + 1, row, tw, v, st(ACCENT, BG));
        } else {
            cx.put(tx, yy, tw, v, st(ACCENT, BG));
            yy += 1;
        }
    }
    yy
}

/// The big one-time code in an accent box with the `Waiting`/`KeyRow` blocks beside it.
/// Returns (next free row, side blocks consumed).
fn code_box(cx: &mut Cx, x: u16, y: u16, w: u16, code: &str, side: &[&Block]) -> (u16, usize) {
    let spaced: Vec<String> = code.chars().map(String::from).collect();
    let spaced = spaced.join(" ");
    let bw = (width(&spaced) + 8).min(w);
    let r = Rect { x, y, width: bw, height: 3 };
    if boxed(cx.buf, cx.clip, r, ACCENT, BG, false) {
        cx.put(x + 4, y + 1, bw.saturating_sub(5), &spaced, bold(st(TEXT, BG)));
    }
    let sx = x + bw + 3;
    if side.is_empty() || sx + 18 > x + w {
        return (y + 3, 0);
    }
    let sw = x + w - sx;
    let rows = side.len() as u16;
    let mut yy = y + 3u16.saturating_sub(rows) / 2;
    for b in side {
        yy = match b {
            Block::Waiting { text } => waiting(cx, sx, yy, sw, text),
            Block::KeyRow { keys } => key_row(cx, sx, yy, sw, keys),
            _ => yy,
        };
    }
    (y + 3.max(rows), side.len())
}

fn waiting(cx: &mut Cx, x: u16, y: u16, w: u16, text: &str) -> u16 {
    let e = cx.put(x, y, w, spinner(cx.spin), st(ACCENT, BG));
    cx.put(e + 1, y, (x + w).saturating_sub(e + 1), text, st(MUTED, BG));
    y + 1
}

fn key_row(cx: &mut Cx, x: u16, y: u16, w: u16, keys: &[(String, String)]) -> u16 {
    let mut px = x;
    let end = x + w;
    for (i, (k, label)) in keys.iter().enumerate() {
        if i > 0 {
            px += 3;
        }
        px = put_to(cx.buf, cx.clip, px, y, k, st(TEXT, BG), end);
        px = put_to(cx.buf, cx.clip, px + 1, y, label, st(MUTED, BG), end);
    }
    y + 1
}

fn rule(cx: &mut Cx, x: u16, y: u16, w: u16) {
    for dx in 0..w {
        put_in(cx.buf, cx.clip, x + dx, y, gx(Ext::H), st(LINE, BG));
    }
}

fn table(cx: &mut Cx, x: u16, y: u16, w: u16, title: &str, rows: &[(String, String, Tone)]) -> u16 {
    rule(cx, x, y, w);
    let mut y = cx.label(x, y + 1, w, title);
    let kc = KEY_COL.min(w / 3);
    for (key, val, tone) in rows {
        cx.put(x, y, kc, &truncate(key, kc.saturating_sub(1)), st(tone.color(), BG));
        let vc = if *tone == Tone::Muted { MUTED } else { TEXT_2 };
        y = cx.para(x + kc, y, w.saturating_sub(kc), val, st(vc, BG)).max(y + 1);
    }
    y
}

fn accounts(cx: &mut Cx, x: u16, y: u16, w: u16, rows: &[AccountRow]) -> u16 {
    let mut y = cx.label(x, y, w, "Connected");
    for a in rows {
        let extra = u16::from(!a.line1.is_empty()) + u16::from(!a.line2.is_empty());
        let r = Rect { x, y, width: w, height: 3 + extra };
        let pending = a.pending.is_some();
        let (border, bg) = if pending { (SELECT, BG) } else { (LINE, BG_PANE) };
        if boxed(cx.buf, cx.clip, r, border, bg, pending) {
            let (ix, iw) = (x + 2, w.saturating_sub(4));
            let name = if pending { st(TEXT_2, bg) } else { bold(st(TEXT, bg)) };
            cx.put(ix, y + 1, iw, &truncate(&a.login, iw), name);
            let tag = match (&a.pending, a.active) {
                (Some(s), _) => Some(format!("{} {s}", spinner(cx.spin))),
                (None, true) => Some(format!("{} active", g(Glyph::Check))),
                _ => None,
            };
            if let Some(t) = tag {
                put_right(cx.buf, cx.clip, x + w - 2, y + 1, &t, st(ACCENT, bg));
            }
            let mut ry = y + 2;
            for (s, c) in [(&a.line1, MUTED), (&a.line2, TEXT_2)] {
                if !s.is_empty() {
                    cx.put(ix, ry, iw, &truncate(s, iw), st(c, bg));
                    ry += 1;
                }
            }
        }
        y += r.height + 1;
    }
    let r = Rect { x, y, width: w, height: 3 };
    if boxed(cx.buf, cx.clip, r, SELECT, BG, false) {
        let e = cx.put(x + 2, y + 1, w.saturating_sub(4), "a", st(ACCENT, BG));
        cx.put(e + 2, y + 1, (x + w).saturating_sub(e + 4), "add another account", st(TEXT, BG));
    }
    y + 3
}

fn checks(cx: &mut Cx, x: u16, y: u16, w: u16, rows: &[CheckRow], cursor: usize) -> u16 {
    let mut y = y;
    let mark = |on: bool| match (on, glyphs::is_ascii()) {
        (true, true) => "[x]",
        (true, false) => "[✓]",
        (false, _) => "[ ]",
    };
    for (i, r) in rows.iter().enumerate() {
        let on = i == cursor;
        let bg = if on { LINE } else { BG };
        let row = Rect { x, y, width: w, height: 1 };
        if row.intersection(cx.clip) == row {
            fill(cx.buf, row, bg);
        }
        let dim = if on { TEXT_2 } else { MUTED };
        let ptr = if on { g(Glyph::TriRight) } else { " " };
        let mut e = cx.put(x, y, w, ptr, st(ACCENT, bg));
        let box_c = if r.checked { ACCENT } else { dim };
        e = cx.put(e + 1, y, (x + w).saturating_sub(e + 1), mark(r.checked), st(box_c, bg));
        e = cx.put(e + 1, y, (x + w).saturating_sub(e + 1), &r.label, st(TEXT, bg));
        let (tag, tc) = match &r.state {
            CheckState::Done => (format!("{} done", g(Glyph::Check)), ACCENT),
            CheckState::Todo => (String::new(), dim),
            CheckState::Failed(m) => (format!("{} {m}", g(Glyph::Cross)), DANGER),
        };
        let tw = width(&tag).min(w / 2);
        let tag = truncate(&tag, tw);
        let right = x + w;
        if !tag.is_empty() {
            put_right(cx.buf, cx.clip, right, y, &tag, st(tc, bg));
        }
        let room = right.saturating_sub(e + 2 + if tag.is_empty() { 0 } else { tw + 2 });
        if !r.detail.is_empty() && room > 3 {
            cx.put(e + 2, y, room, &truncate(&r.detail, room), st(dim, bg));
        }
        y += 1;
    }
    y
}

fn plan(cx: &mut Cx, x: u16, y: u16, w: u16, lines: &[String]) -> u16 {
    let y = cx.label(x, y, w, "Exact changes");
    let iw = w.saturating_sub(6);
    let wrapped: Vec<Vec<String>> = lines.iter().map(|l| wrap(l, iw)).collect();
    let h: usize = wrapped.iter().map(|l| l.len().max(1)).sum();
    let r = Rect { x, y, width: w, height: h as u16 + 2 };
    if boxed(cx.buf, cx.clip, r, LINE, BG_PANE, false) {
        let mut yy = y + 1;
        for l in &wrapped {
            cx.put(x + 2, yy, 2, g(Glyph::TriRight), st(ACCENT, BG_PANE));
            for (k, s) in l.iter().enumerate() {
                cx.put(x + 4, yy + k as u16, iw, s, st(TEXT_2, BG_PANE));
            }
            yy += l.len().max(1) as u16;
        }
    }
    y + r.height
}

fn input(cx: &mut Cx, x: u16, y: u16, w: u16, label: &str, value: &str, cursor: usize) -> u16 {
    let y = cx.label(x, y, w, label);
    let r = Rect { x, y, width: w, height: 3 };
    if boxed(cx.buf, cx.clip, r, LINE, BG_PANE, false) {
        let chars: Vec<char> = value.chars().collect();
        let at = cursor.min(chars.len());
        let head: String = chars[..at].iter().collect();
        let tail: String = chars[at..].iter().collect();
        let end = x + 2 + w.saturating_sub(4);
        let mut e = cx.put(x + 2, y + 1, end.saturating_sub(x + 2), &head, st(TEXT, BG_PANE));
        e = cx.put(e, y + 1, end.saturating_sub(e), g(Glyph::BarLeft), st(ACCENT, BG_PANE));
        cx.put(e, y + 1, end.saturating_sub(e), &tail, st(TEXT, BG_PANE));
    }
    y + 3
}
