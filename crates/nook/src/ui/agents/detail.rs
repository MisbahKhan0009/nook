//! Right-hand panel: selected agent facts, task, live log and the message box.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::{DetailView, LogView, SegKind};
use crate::glyphs::{Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{boxed, put_in, put_right, put_to, wrap};
use crate::ui::draw::{fill, st, truncate, width};
use crate::ui::fmt;
use crate::ui::glyph_ext::{Ext, x as gx};
use crate::ui::headers::{pane_header, section_header};

const KEY_W: u16 = 13;
const TASK_MAX_LINES: usize = 6;

pub(super) fn draw_detail(buf: &mut Buffer, area: Rect, d: Option<&DetailView>) {
    if area.width < 12 || area.height < 2 {
        return;
    }
    fill(buf, area, BG_PANE);
    let Some(d) = d else {
        pane_header(buf, Rect { height: 1, ..area }, "Selected", "", false);
        put_in(buf, area, area.x + 2, area.y + 2, "No agent selected.", st(MUTED, BG_PANE));
        return;
    };

    // Header: `SELECTED · NAME` and the status on the right.
    let status = d.status.label();
    let room = area.width.saturating_sub(width(&status) + 8 + 11);
    let title = format!("Selected · {}", truncate(&d.name, room));
    pane_header(buf, Rect { height: 1, ..area }, &title, "", false);
    put_right(buf, area, area.right() - 2, area.y, &status, st(d.status.color(), BG_PANE));

    let mut y = area.y + 2;
    let dash = || "–".to_string();
    let rows = [
        ("model", if d.model.is_empty() { dash() } else { d.model.clone() }),
        ("time", if d.time.is_empty() { dash() } else { d.time.clone() }),
        ("tokens", d.tokens.map_or_else(dash, fmt::tokens)),
        ("tool calls", d.tool_calls.map_or_else(dash, |n| n.to_string())),
    ];
    for (k, val) in rows {
        put_in(buf, area, area.x + 2, y, k, st(MUTED, BG_PANE));
        put_to(buf, area, area.x + 2 + KEY_W, y, &val, st(TEXT, BG_PANE), area.right() - 1);
        y += 1;
    }
    y += 1;

    // Bottom stack: message box (3 rows) and one row of margin.
    let msg_h = 3;
    let msg_y = area.bottom().saturating_sub(msg_h + 1).max(y);
    let have_msg = msg_y + msg_h <= area.bottom();

    // Task.
    if y + 1 < area.bottom() {
        section_header(buf, Rect { y, height: 1, ..area }, "Task from main", None);
        y += 1;
    }
    let tw = area.width.saturating_sub(4);
    let mut lines = wrap(&d.task, tw);
    if lines.len() > TASK_MAX_LINES {
        lines.truncate(TASK_MAX_LINES);
        let last = lines.len() - 1;
        lines[last] = truncate(&format!("{} …", lines[last]), tw);
    }
    if d.task.trim().is_empty() {
        lines = vec!["–".to_string()];
    }
    for l in &lines {
        if y >= area.bottom() || (have_msg && y >= msg_y) {
            break;
        }
        put_to(buf, area, area.x + 2, y, l, st(TEXT_2, BG_PANE), area.right() - 1);
        y += 1;
    }
    y += 1;

    // Live log.
    let log_end = if have_msg { msg_y } else { area.bottom() };
    if y + 1 < log_end {
        let right = if d.following { Some(("following", MUTED)) } else { None };
        section_header(buf, Rect { y, height: 1, ..area }, "Live log", right);
        y += 2;
        draw_log(buf, area, y, log_end, d);
    }
    if have_msg {
        draw_input(buf, area, Rect { x: area.x + 2, y: msg_y, width: area.width - 3, height: msg_h }, d);
    }
}

fn tool_color(cat: SegKind) -> ratatui::style::Color {
    match cat {
        SegKind::Read => TEXT_2,
        SegKind::Edit => ACCENT,
        SegKind::Shell => WARN,
        SegKind::Thinking => ACCENT_DIM,
    }
}

/// One log entry as display lines (a call line and an optional result line).
fn log_rows(e: &LogView) -> usize {
    1 + e.result.is_some() as usize
}

fn draw_log(buf: &mut Buffer, area: Rect, y0: u16, y1: u16, d: &DetailView) {
    if y0 >= y1 {
        return;
    }
    let cap = (y1 - y0) as usize;
    // Show the newest entries that fit.
    let mut first = d.log.len();
    let mut used = 0;
    while first > 0 && used + log_rows(&d.log[first - 1]) <= cap {
        first -= 1;
        used += log_rows(&d.log[first]);
    }
    let end = area.right() - 1;
    let mut y = y0;
    let mut last_x = area.x + 2;
    let mut last_y = y0;
    for e in &d.log[first..] {
        let mut x = put_to(buf, area, area.x + 2, y, &format!("{} ", e.time), st(MUTED, BG_PANE), end);
        x = put_to(buf, area, x, y, &format!("{:<5}", e.tool), st(tool_color(e.cat), BG_PANE), end);
        let arg_color = if e.cat == SegKind::Thinking { MUTED } else { TEXT };
        x = put_to(buf, area, x + 1, y, &truncate(&e.arg, end.saturating_sub(x + 1)), st(arg_color, BG_PANE), end);
        (last_x, last_y) = (x, y);
        y += 1;
        if let Some((text, failed)) = &e.result {
            let c = if *failed { DANGER } else { ACCENT };
            let rx = area.x + 2 + 6;
            let s = format!("  {} {}", g(Glyph::Result), text);
            x = put_to(buf, area, rx, y, &truncate(&s, end.saturating_sub(rx)), st(c, BG_PANE), end);
            (last_x, last_y) = (x, y);
            y += 1;
        }
    }
    if d.following && !d.log.is_empty() {
        put_to(buf, area, last_x + 1, last_y, g(Glyph::BarLeft), st(ACCENT, BG_PANE), end);
    }
}

fn draw_input(buf: &mut Buffer, clip: Rect, r: Rect, d: &DetailView) {
    let border = if d.input_focused { ACCENT } else { SELECT };
    if !boxed(buf, clip, r, border, BG_PANE, false) {
        return;
    }
    let y = r.y + 1;
    let end = r.right() - 2;
    let x = put_to(buf, clip, r.x + 2, y, gx(Ext::Chevron), st(ACCENT, BG_PANE), end);
    if d.input.is_empty() {
        if d.input_focused {
            put_to(buf, clip, x + 1, y, g(Glyph::BarLeft), st(ACCENT, BG_PANE), end);
        } else {
            put_to(buf, clip, x + 1, y, "message this agent", st(MUTED, BG_PANE), end);
        }
        return;
    }
    // Typed text: keep the tail visible.
    let avail = end.saturating_sub(x + 1).saturating_sub(d.input_focused as u16);
    let tail: String = {
        let chars: Vec<char> = d.input.chars().collect();
        let mut out = Vec::new();
        let mut w = 0;
        for &c in chars.iter().rev() {
            let cw = unicode_width::UnicodeWidthChar::width(c).unwrap_or(0) as u16;
            if w + cw > avail {
                break;
            }
            w += cw;
            out.push(c);
        }
        out.iter().rev().collect()
    };
    let nx = put_to(buf, clip, x + 1, y, &tail, st(TEXT, BG_PANE), end);
    if d.input_focused {
        put_to(buf, clip, nx, y, g(Glyph::BarLeft), st(ACCENT, BG_PANE), end);
    }
}
