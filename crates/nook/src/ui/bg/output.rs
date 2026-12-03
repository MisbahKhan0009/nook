//! Right column: output of the selected process and its action row.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::{BgView, OutputView};
use crate::glyphs::{Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{boxed, put_in, put_to};
use crate::ui::draw::{bold, fill, st, truncate, width};
use crate::ui::glyph_ext::{Ext, x as gx};
use crate::ui::headers::pane_header;

pub(super) fn draw_output(buf: &mut Buffer, area: Rect, v: &BgView) {
    if area.width < 10 || area.height < 2 {
        return;
    }
    let Some(o) = v.output.as_ref().filter(|_| !v.procs.is_empty()) else {
        pane_header(buf, Rect { height: 1, ..area }, "Output", "", true);
        put_in(buf, area, area.x + 2, area.y + 2, "Output appears here once Claude starts a process.", st(MUTED, BG_PANE));
        return;
    };
    let title = format!("{} · output", o.title);
    pane_header(buf, Rect { height: 1, ..area }, &title, &o.info, true);

    // Rows from the bottom: margin, action row, then optional search / attach lines.
    let boxed_btns = area.height >= 14 && area.width >= 90;
    let btn_h: u16 = if boxed_btns { 3 } else { 1 };
    let mut bottom = area.bottom();
    if area.height >= 12 {
        bottom -= 1;
    }
    let btn_y = bottom.saturating_sub(btn_h).max(area.y + 1);
    draw_actions(buf, area, btn_y, boxed_btns, v, o);

    let mut box_bottom = btn_y.saturating_sub(1);
    let inner_x = area.x + 2;
    let line_w = area.width.saturating_sub(4);
    if let Some(a) = &o.attach {
        box_bottom = box_bottom.saturating_sub(1);
        draw_input(buf, area, inner_x, box_bottom, line_w, gx(Ext::Chevron), a, None);
    }
    if let Some(s) = &o.search {
        box_bottom = box_bottom.saturating_sub(1);
        draw_input(buf, area, inner_x, box_bottom, line_w, "/", s, Some("search output"));
    }
    let box_top = area.y + if area.height >= 20 { 2 } else { 1 };
    if box_bottom >= box_top + 3 {
        let r = Rect { x: inner_x, y: box_top, width: line_w, height: box_bottom - box_top };
        draw_box(buf, area, r, o);
    }
}

fn draw_input(buf: &mut Buffer, clip: Rect, x: u16, y: u16, w: u16, mark: &str, text: &str, hint: Option<&str>) {
    if y <= clip.y + 1 {
        return;
    }
    fill(buf, Rect { x, y, width: w, height: 1 }, BG_BAR);
    let end = x + w;
    let nx = put_to(buf, clip, x + 1, y, mark, st(ACCENT, BG_BAR), end);
    if text.is_empty() {
        let nx = put_to(buf, clip, nx + 1, y, g(Glyph::BarLeft), st(ACCENT, BG_BAR), end);
        if let Some(h) = hint {
            put_to(buf, clip, nx + 1, y, h, st(MUTED, BG_BAR), end);
        }
        return;
    }
    let shown = tail(text, end.saturating_sub(nx + 3));
    let nx = put_to(buf, clip, nx + 1, y, &shown, st(TEXT, BG_BAR), end);
    put_to(buf, clip, nx, y, g(Glyph::BarLeft), st(ACCENT, BG_BAR), end);
}

/// The last `max` cells of `s`.
fn tail(s: &str, max: u16) -> String {
    let mut out: Vec<char> = Vec::new();
    let mut w = 0;
    for c in s.chars().rev() {
        let cw = unicode_width::UnicodeWidthChar::width(c).unwrap_or(0) as u16;
        if w + cw > max {
            break;
        }
        w += cw;
        out.push(c);
    }
    out.iter().rev().collect()
}

fn draw_box(buf: &mut Buffer, clip: Rect, r: Rect, o: &OutputView) {
    if !boxed(buf, clip, r, LINE, BG_BAR, false) {
        return;
    }
    let x0 = r.x + 2;
    let end = r.right() - 1;
    let rows = (r.height - 2) as usize;
    let cursor = o.following && o.running;
    let text_rows = rows.saturating_sub(cursor as usize);
    let start = if o.following {
        o.lines.len().saturating_sub(text_rows)
    } else {
        o.scroll.min(o.lines.len().saturating_sub(1))
    };
    let mut y = r.y + 1;
    let text_x = x0 + 10;
    let term = o.search.as_deref().filter(|s| !s.is_empty());
    for (time, text, err) in o.lines.iter().skip(start).take(text_rows) {
        put_to(buf, clip, x0, y, time, st(MUTED, BG_BAR), end);
        let shown = truncate(text, end.saturating_sub(text_x));
        let fg = if *err { WARN } else { TEXT };
        draw_text(buf, clip, text_x, y, &shown, fg, term, end);
        y += 1;
    }
    if cursor && y < r.bottom() - 1 {
        put_to(buf, clip, text_x, y, g(Glyph::BarLeft), st(ACCENT, BG_BAR), end);
    }
}

/// Text with every case-insensitive match of `term` on a `SELECT` background.
fn draw_text(buf: &mut Buffer, clip: Rect, x: u16, y: u16, text: &str, fg: Color, term: Option<&str>, end: u16) {
    let Some(term) = term else {
        put_to(buf, clip, x, y, text, st(fg, BG_BAR), end);
        return;
    };
    // ASCII lowercasing keeps byte offsets identical to the original.
    let hay = text.to_ascii_lowercase();
    let needle = term.to_ascii_lowercase();
    let mut cx = x;
    let mut at = 0;
    while let Some(i) = hay[at..].find(&needle) {
        let (a, b) = (at + i, at + i + needle.len());
        if !text.is_char_boundary(a) || !text.is_char_boundary(b) {
            break;
        }
        cx = put_to(buf, clip, cx, y, &text[at..a], st(fg, BG_BAR), end);
        cx = put_to(buf, clip, cx, y, &text[a..b], st(TEXT, SELECT), end);
        at = b;
    }
    put_to(buf, clip, cx, y, &text[at..], st(fg, BG_BAR), end);
}

/// (key, label, danger) for the buttons that apply to this process.
fn actions(o: &OutputView) -> Vec<(&'static str, String, bool)> {
    let mut v = vec![("f", format!("follow {}", if o.following { "on" } else { "off" }), false)];
    if o.running {
        v.push(("a", "attach & type".to_string(), false));
    }
    v.push(("s", "send output to Claude".to_string(), false));
    v.push(("c", "copy".to_string(), false));
    if o.running {
        v.push(("k", " kill".to_string(), true));
    }
    v
}

fn draw_actions(buf: &mut Buffer, area: Rect, y: u16, boxed_btns: bool, v: &BgView, o: &OutputView) {
    let x0 = area.x + 2;
    if v.confirm_kill {
        let text = format!("kill {}? y yes · n no", o.title);
        let shown = truncate(&text, area.width.saturating_sub(4));
        put_in(buf, area, x0, y + boxed_btns as u16, &shown, bold(st(DANGER, BG_PANE)));
        return;
    }
    let mut x = x0;
    for (key, label, danger) in actions(o) {
        let (kc, lc, border) = if danger { (DANGER, DANGER, DANGER) } else { (ACCENT, TEXT, SELECT) };
        let tw = width(key) + 1 + width(&label);
        if boxed_btns {
            let r = Rect { x, y, width: tw + 4, height: 3 };
            if x + r.width > area.right() - 1 || !boxed(buf, area, r, border, BG_PANE, false) {
                break;
            }
            let lx = put_in(buf, area, x + 2, y + 1, key, st(kc, BG_PANE));
            put_in(buf, area, lx, y + 1, &format!(" {label}"), st(lc, BG_PANE));
            x += r.width + 1;
        } else {
            if x + tw > area.right() - 1 {
                break;
            }
            let lx = put_in(buf, area, x, y, key, st(kc, BG_PANE));
            put_in(buf, area, lx, y, &format!(" {label}"), st(lc, BG_PANE));
            x += tw + 2;
        }
    }
}
