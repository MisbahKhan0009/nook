//! Setup wizard (design/Setup.dc.html): wordmark, step rail, one card for the current step
//! and the footer with the key hints. The card body is generic (`StepCard` of `Block`s) so
//! the app fills every step without new drawing code.
#![allow(dead_code)]

mod blocks;
mod card;
#[cfg(test)]
mod tests;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::glyphs::{self, Glyph, g};
use crate::theme::*;
use crate::ui::boxes::put_to;
use crate::ui::draw::{bold, fill, put, st, truncate, width};
use crate::ui::glyph_ext::{Ext, x as gx};
use crate::ui::repos::Tone;
use crate::ui::screen_bar::{ScreenTopBar, screen_top_bar};

pub const TAGLINE: &str = "a quiet place for Claude Code · setup";
const WORDMARK: [&str; 2] = ["█▄ █ █▀█ █▀█ █▄▀", "█ ▀█ █▄█ █▄█ █ █"];
/// Rail shows from this screen width; below it the header says `step N of 6`.
const RAIL_MIN_W: u16 = 100;
/// The design's card is 1040 px wide.
const CARD_W: u16 = 130;
const SPIN: [&str; 8] = ["⣾", "⣽", "⣻", "⢿", "⡿", "⣟", "⣯", "⣷"];
const SPIN_ASCII: [&str; 4] = ["|", "/", "-", "\\"];

/// Spinner frame `i` (frame 0 is the design's `⣾`).
pub fn spinner(i: usize) -> &'static str {
    if glyphs::is_ascii() { SPIN_ASCII[i % SPIN_ASCII.len()] } else { SPIN[i % SPIN.len()] }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StepState {
    Done,
    Current,
    #[default]
    Todo,
    Failed,
    Skipped,
}

#[derive(Clone, Debug, Default)]
pub struct StepRow {
    /// `welcome`, `claude code`, `github accounts`, `shell and prompt`, `explorer menu`, `done`.
    pub name: String,
    /// One line under the name: `claude 2.1 found`, `2 accounts`, `skipped`.
    pub status: String,
    pub state: StepState,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum CheckState {
    Done,
    #[default]
    Todo,
    Failed(String),
}

#[derive(Clone, Debug, Default)]
pub struct CheckRow {
    pub checked: bool,
    pub label: String,
    pub detail: String,
    pub state: CheckState,
}

#[derive(Clone, Debug, Default)]
pub struct AccountRow {
    pub login: String,
    pub active: bool,
    /// `personal · 64 repos`.
    pub line1: String,
    /// `orgs: BigMatrixLab (18 repos)`.
    pub line2: String,
    /// Sign-in in progress: the status (`signing in`); the row is drawn dashed.
    pub pending: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Block {
    /// `1  Your browser opened ...`. `value` is inline (a URL) or, with `emphasis`, the big
    /// one-time code box; `Waiting` and `KeyRow` blocks right after it sit beside the box.
    Numbered { n: usize, text: String, value: Option<String>, emphasis: bool },
    Waiting { text: String },
    /// `(key, label)` pairs: `c copy code   o reopen browser`.
    KeyRow { keys: Vec<(String, String)> },
    /// Titled list: (name, text, tone of the name).
    Table { title: String, rows: Vec<(String, String, Tone)> },
    /// Side panel of accounts with the `a add another account` button.
    Accounts { rows: Vec<AccountRow> },
    /// Checkbox rows with a cursor row.
    Checks { rows: Vec<CheckRow>, cursor: usize },
    /// The exact changes, listed before applying.
    Plan { lines: Vec<String> },
    /// Text field; `cursor` is a char index into `value`.
    Input { label: String, value: String, cursor: usize },
    /// Muted small print.
    Note { text: String },
}

#[derive(Clone, Debug, Default)]
pub struct StepCard {
    pub title: String,
    pub lead: String,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, Default)]
pub struct SetupView {
    pub steps: Vec<StepRow>,
    /// Index into `steps`.
    pub current: usize,
    pub card: StepCard,
    /// Spinner frame counter.
    pub spin: usize,
    pub can_skip: bool,
    /// Label of the enter button (`continue`, `install`, `open nook`).
    pub primary: String,
}

/// Footer buttons: `esc back` (not on the first step), `s skip for now`, `enter continue`.
pub fn setup_hints(v: &SetupView) -> Vec<(&'static str, String)> {
    let mut h = Vec::new();
    if v.current > 0 {
        h.push(("esc", "back".to_string()));
    }
    if v.can_skip {
        h.push(("s", "skip for now".to_string()));
    }
    let main = if v.primary.is_empty() { "continue" } else { &v.primary };
    h.push(("enter", main.to_string()));
    h
}

fn step_text(v: &SetupView) -> String {
    format!("step {} of {}", v.current + 1, v.steps.len().max(1))
}

pub fn setup_screen(buf: &mut Buffer, area: Rect, v: &SetupView) {
    let area = area.intersection(buf.area);
    if area.is_empty() {
        return;
    }
    fill(buf, area, BG_PANE);
    let wide = area.width >= RAIL_MIN_W;
    let bar = ScreenTopBar {
        title: "setup".into(),
        right: if wide { String::new() } else { step_text(v) },
        ..Default::default()
    };
    screen_top_bar(buf, Rect { height: 1, ..area }, &bar);
    if area.width < 24 || area.height < 4 {
        return;
    }

    let footer_y = area.bottom() - 1;
    let body_end = footer_y.saturating_sub(1);
    let mut y = area.y + 1;
    let avail = body_end.saturating_sub(y);
    let rail_h: u16 = if wide { 3 } else { 0 };
    let word_h: u16 = 5;
    let card_min: u16 = 9;
    let show_word = avail >= word_h + rail_h + card_min;
    let show_rail = wide && avail >= rail_h + card_min + if show_word { word_h } else { 0 };
    if show_word {
        y += 1;
        wordmark(buf, area, y);
        y += word_h - 1;
    }
    if show_rail {
        rail(buf, area, y, v);
        y += rail_h;
    }

    let cw = area.width.saturating_sub(4).min(CARD_W);
    let cx = area.x + (area.width - cw) / 2;
    let room = body_end.saturating_sub(y);
    let used = card::draw_card(buf, area, Rect { x: cx, y, width: cw, height: room }, &v.card, v.spin);
    let _ = used;
    footer(buf, area, footer_y, cx, cw, v);
}

fn wordmark(buf: &mut Buffer, area: Rect, y: u16) {
    for (i, line) in WORDMARK.iter().enumerate() {
        let text: String = if glyphs::is_ascii() { line.replace(['█', '▀', '▄'], "#") } else { (*line).to_string() };
        let x = area.x + area.width.saturating_sub(width(&text)) / 2;
        put(buf, x, y + i as u16, &text, bold(st(ACCENT, BG_PANE)), area.right());
    }
    let tx = area.x + area.width.saturating_sub(width(TAGLINE)) / 2;
    put(buf, tx, y + 3, TAGLINE, st(MUTED, BG_PANE), area.right());
}

fn rail(buf: &mut Buffer, area: Rect, y: u16, v: &SetupView) {
    let n = v.steps.len() as u16;
    if n == 0 {
        return;
    }
    let iw = ((area.width.saturating_sub(4)) / n).clamp(8, 26);
    let x0 = area.x + area.width.saturating_sub(iw * n) / 2;
    for (i, s) in v.steps.iter().enumerate() {
        let x = x0 + iw * i as u16;
        let (icon, color) = match s.state {
            StepState::Done => (g(Glyph::Check), TEXT_2),
            StepState::Current => (g(Glyph::Dot), ACCENT),
            StepState::Todo => (g(Glyph::Circle), MUTED),
            StepState::Failed => (g(Glyph::Cross), DANGER),
            StepState::Skipped => ("-", MUTED),
        };
        let nw = iw.saturating_sub(3);
        let label = truncate(&s.name, nw);
        let e = put(buf, x, y, &format!("{icon} {label}"), st(color, BG_PANE), area.right());
        if i + 1 < v.steps.len() {
            for cx in e + 1..x + iw - 1 {
                put(buf, cx, y, gx(Ext::H), st(SELECT, BG_PANE), area.right());
            }
        }
        let sc = if s.state == StepState::Failed { DANGER } else { MUTED };
        put(buf, x + 2, y + 1, &truncate(&s.status, iw.saturating_sub(3)), st(sc, BG_PANE), area.right());
    }
}

fn footer(buf: &mut Buffer, area: Rect, y: u16, x: u16, w: u16, v: &SetupView) {
    let end = x + w;
    // Buttons from the right; drop the leftmost ones when they do not fit.
    let mut hints = setup_hints(v);
    let btn = |(k, l): &(&str, String)| width(k) + width(l) + if *k == "enter" { 4 } else { 3 };
    while hints.len() > 1 && hints.iter().map(btn).sum::<u16>() + 2 * (hints.len() as u16 - 1) > w {
        hints.remove(0);
    }
    let total: u16 = hints.iter().map(btn).sum::<u16>() + 2 * (hints.len() as u16 - 1);
    let mut bx = end.saturating_sub(total).max(x);
    let left_end = bx.saturating_sub(2);
    for (k, l) in &hints {
        let main = *k == "enter";
        let (ks, ls) = if main {
            (bold(st(BG_BAR, ACCENT)), bold(st(BG_BAR, ACCENT)))
        } else {
            (st(TEXT, LINE), st(TEXT_2, LINE))
        };
        let gap = if main { "  " } else { " " };
        bx = put_to(buf, area, bx, y, " ", ls, end);
        bx = put_to(buf, area, bx, y, k, ks, end);
        bx = put_to(buf, area, bx, y, gap, ls, end);
        bx = put_to(buf, area, bx, y, l, ls, end);
        bx = put_to(buf, area, bx, y, " ", ls, end);
        bx += 2;
    }
    let step = step_text(v);
    let full = format!("{step} · everything can be changed later with nook setup");
    let room = left_end.saturating_sub(x);
    let (text, split) = if width(&full) <= room {
        (full.clone(), Some(step.len() + " · everything can be changed later with ".len()))
    } else {
        (step, None)
    };
    if width(&text) > room {
        return;
    }
    match split {
        Some(at) => {
            let e = put(buf, x, y, &text[..at], st(MUTED, BG_PANE), left_end);
            put(buf, e, y, &text[at..], st(TEXT, BG_PANE), left_end);
        }
        None => {
            put(buf, x, y, &text, st(MUTED, BG_PANE), left_end);
        }
    }
}
