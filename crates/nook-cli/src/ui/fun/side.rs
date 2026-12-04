//! Right column: "this game" (facts, record, buttons) and the music box pinned to the bottom.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::{FunView, MusicBoxView};
use crate::glyphs::{self, Glyph, g};
use crate::theme::*;
use crate::ui::boxes::{boxed, hrule, put_in, put_to};
use crate::ui::draw::{st, truncate, width};
use crate::ui::screen_bar::rule_header;

/// Top rule, header (2 rows), 6 content rows and a spare row.
const MUSIC_H: u16 = 10;

/// Draw into `area`; its first column is the border and stays untouched.
pub(super) fn draw_side(buf: &mut Buffer, area: Rect, v: &FunView) {
    if area.width < 20 || area.height < 4 {
        return;
    }
    let (x0, x1) = (area.x + 1, area.right());
    let (ix, end) = (area.x + 3, area.right() - 2);
    let iw = end - ix;
    let bottom = area.bottom();

    rule_header(buf, area, (x0, x1), area.y, "This game", MUTED, None);
    let mut y = area.y + 3;
    let vx = ix + iw / 2;
    let line = |buf: &mut Buffer, y: u16, key: &str, val: &[(String, Color)]| {
        put_in(buf, area, ix, y, key, st(MUTED, BG_PANE));
        let mut x = vx;
        for (text, color) in val {
            x = put_to(buf, area, x, y, text, st(*color, BG_PANE), end);
        }
    };
    let dash = |s: &str| vec![(if s.is_empty() { "–".to_string() } else { s.to_string() }, TEXT)];
    line(buf, y, "started", &dash(&v.started));
    line(buf, y + 1, "played", &dash(&v.played));
    y += 2;
    for f in &v.facts {
        line(buf, y, &f.key, &f.value);
        y += 1;
    }
    line(buf, y, "record", &dash(&v.record));
    y += 2;

    let rem = bottom.saturating_sub(y);
    let music_on = rem >= 2 + MUSIC_H;
    let avail = rem - if music_on { MUSIC_H } else { 0 };
    let mut buttons = vec![("n", "new game (replaces save)".to_string())];
    if !v.level.is_empty() {
        buttons.push(("d", format!("bot level: {}", v.level)));
    }
    if avail > 3 * buttons.len() as u16 {
        for (key, text) in &buttons {
            let r = Rect { x: area.x + 2, y, width: area.width - 4, height: 3 };
            if boxed(buf, area, r, SELECT, BG_PANE, false) {
                let x = put_in(buf, area, r.x + 2, y + 1, key, st(ACCENT, BG_PANE));
                let room = r.right().saturating_sub(x + 4);
                put_to(buf, area, x + 2, y + 1, &truncate(text, room), st(TEXT, BG_PANE), r.right() - 1);
            }
            y += 3;
        }
    } else if avail >= buttons.len() as u16 {
        for (key, text) in &buttons {
            let x = put_in(buf, area, ix, y, key, st(ACCENT, BG_PANE));
            put_to(buf, area, x + 2, y, &truncate(text, end.saturating_sub(x + 2)), st(TEXT, BG_PANE), end);
            y += 1;
        }
    }
    if music_on {
        draw_music(buf, area, bottom - MUSIC_H, &v.music);
    }
}

fn draw_music(buf: &mut Buffer, area: Rect, y: u16, m: &MusicBoxView) {
    let (x0, x1) = (area.x + 1, area.right());
    let (ix, end) = (area.x + 3, area.right() - 2);
    let iw = end - ix;
    hrule(buf, area, x0, x1, y);
    rule_header(buf, area, (x0, x1), y + 1, "Music", MUTED, Some((&m.app_label, MUTED)));
    let y = y + 3;

    if m.empty_text.is_none() {
        let spark: String = m.levels.iter().take(iw as usize).map(|l| glyphs::spark(*l)).collect();
        put_in(buf, area, ix, y, &spark, st(ACCENT, BG_PANE));
    }
    let (title, fg) = match &m.empty_text {
        Some(t) => (t.as_str(), MUTED),
        None => (m.title.as_str(), TEXT),
    };
    put_to(buf, area, ix, y + 1, &truncate(title, iw), st(fg, BG_PANE), end);
    put_to(buf, area, ix, y + 2, &truncate(&m.subtitle, iw), st(MUTED, BG_PANE), end);
    if m.empty_text.is_none() {
        draw_progress(buf, area, (ix, iw), y + 3, m);
    }
    if !m.switch_hint.is_empty() {
        let x = put_in(buf, area, ix, y + 5, "m", st(TEXT, BG_PANE));
        let rest = truncate(&format!(" {}", m.switch_hint), end.saturating_sub(x));
        put_to(buf, area, x, y + 5, &rest, st(MUTED, BG_PANE), end);
    }
}

/// `1:24`, or `1:02:03` from an hour up.
pub fn clock(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// The two-colour bar, then times with the controls between them.
fn draw_progress(buf: &mut Buffer, area: Rect, (ix, iw): (u16, u16), y: u16, m: &MusicBoxView) {
    let (pos, len) = m.position.unwrap_or((0, 0));
    let filled = if len == 0 { 0 } else { (pos.min(len) as u128 * iw as u128 / len as u128) as u16 };
    let bar = g(Glyph::HLine);
    for dx in 0..iw {
        let fg = if dx < filled { ACCENT } else { SELECT };
        put_in(buf, area, ix + dx, y, bar, st(fg, BG_PANE));
    }
    let (left, right) = match m.position {
        Some(_) => (clock(pos), clock(len)),
        None => (String::new(), String::new()),
    };
    let rw = width(&right).min(iw);
    put_in(buf, area, ix, y + 1, &left, st(MUTED, BG_PANE));
    put_in(buf, area, ix + iw - rw, y + 1, &right, st(MUTED, BG_PANE));
    let play = match (glyphs::is_ascii(), m.playing) {
        (false, true) => "⏮  ⏸  ⏭",
        (false, false) => "⏮  ▶  ⏭",
        (true, true) => "|<  ||  >|",
        (true, false) => "|<  >  >|",
    };
    let cw = width(play);
    let cx = ix + iw.saturating_sub(cw) / 2;
    if cx > ix + width(&left) && cx + cw < ix + iw - rw {
        put_in(buf, area, cx, y + 1, play, st(TEXT, BG_PANE));
    }
}
