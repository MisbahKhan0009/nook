//! Drawing the checkers board, move list and status line.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use super::Checkers;
use super::rules::{BOT, YOU, idx, is_dark, xy};
use crate::draw;
use crate::game::Outcome;
use crate::pal;

/// Cell sizes from large to small; the smallest one draws letters instead of glyphs.
const SIZES: [(u16, u16); 4] = [(6, 3), (4, 2), (3, 1), (2, 1)];
const PANEL_W: u16 = 20;

fn dims(cw: u16, ch: u16) -> (u16, u16) {
    (8 * cw + 2, 8 * ch + 1)
}

fn put_w(buf: &mut Buffer, area: Rect, x: u16, y: u16, s: &str, st: Style, w: u16) {
    let t: String = s.chars().take(w as usize).collect();
    draw::put(buf, area, x, y, &t, st);
}

fn piece_text(piece: i8, glyphs: bool) -> &'static str {
    match (piece.signum(), piece.abs(), glyphs) {
        (_, 1, true) => "●",
        (_, 2, true) => "◉",
        (1, 1, false) => "o",
        (1, _, false) => "O",
        (_, 1, false) => "x",
        _ => "X",
    }
}

fn status_line(g: &Checkers) -> (String, Style) {
    if let Some((o, why)) = g.over {
        let res = match o {
            Outcome::Won => "you win",
            Outcome::Lost => "bot wins",
            _ => "draw",
        };
        return (format!("{why} · {res} · enter: new game"), Style::new().fg(pal::WARN));
    }
    if g.turn == BOT {
        return ("bot is thinking…".to_string(), Style::new().fg(pal::ACCENT_DIM));
    }
    let text = match (g.partial.len(), g.must_capture()) {
        (n, _) if n >= 2 => "keep jumping",
        (_, true) => "your move · capture is forced",
        _ => "your move",
    };
    (text.to_string(), Style::new().fg(pal::TEXT_2))
}

pub fn draw(g: &Checkers, buf: &mut Buffer, area: Rect) {
    let fits = |(cw, ch): (u16, u16), extra: u16| {
        let (w, h) = dims(cw, ch);
        w + extra <= area.width && h <= area.height
    };
    let (cell, panel) = match SIZES.iter().copied().find(|s| fits(*s, 1 + PANEL_W)) {
        Some(s) => (s, true),
        None => match SIZES.iter().copied().find(|s| fits(*s, 0)) {
            Some(s) => (s, false),
            None => {
                let (w, h) = dims(2, 1);
                draw::too_small(buf, area, w, h);
                return;
            }
        },
    };
    let (cw, ch) = cell;
    let (bw, bh) = dims(cw, ch);
    let status_row = area.height > bh;
    let total_w = bw + if panel { 1 + PANEL_W } else { 0 };
    let r = draw::centered(area, total_w, bh + u16::from(status_row));
    draw_board(g, buf, area, r.x, r.y, cw, ch);
    let (text, st) = status_line(g);
    if status_row {
        put_w(buf, area, r.x, r.y + bh, &text, st, total_w);
    }
    if panel {
        draw_panel(g, buf, area, r.x + bw + 1, r.y, bh, (!status_row).then_some((text, st)));
    }
}

fn draw_board(g: &Checkers, buf: &mut Buffer, area: Rect, ox: u16, oy: u16, cw: u16, ch: u16) {
    // While a multi-jump is being entered the piece is shown at its latest hop.
    let mut shown = g.pos.b;
    let mut jumped: Vec<usize> = Vec::new();
    if let [first, .., last] = g.partial[..] {
        shown[last as usize] = shown[first as usize];
        shown[first as usize] = 0;
        for w in g.partial.windows(2) {
            let ((ax, ay), (bx, by)) = (xy(w[0]), xy(w[1]));
            jumped.push(idx((ax + bx) / 2, (ay + by) / 2));
        }
    }
    let nexts = g.next_squares();
    let cursor = g.cursor_sq();
    let muted = Style::new().fg(pal::MUTED);
    for row in 0..8u16 {
        let y = oy + row * ch;
        draw::put(buf, area, ox, y + ch / 2, &(8 - row).to_string(), muted);
        for col in 0..8u16 {
            let i = idx(col as i32, row as i32);
            let x = ox + 2 + col * cw;
            let piece = shown[i];
            let mut bg = if is_dark(i) { pal::LINE } else { pal::BG_BAR };
            let mut fg = if piece.signum() == YOU { pal::TEXT } else { pal::MUTED };
            if g.last.is_some_and(|(a, b)| i == a as usize || i == b as usize) {
                bg = pal::ACCENT_DIM;
                fg = pal::TEXT;
            }
            if g.partial.contains(&(i as u8)) {
                bg = pal::WARN;
                fg = pal::BG_BAR;
            }
            if jumped.contains(&i) {
                fg = pal::DANGER;
            }
            if i as u8 == cursor {
                bg = pal::ACCENT;
                fg = pal::BG_BAR;
            }
            draw::fill(buf, Rect::new(x, y, cw, ch), ' ', Style::new().bg(bg));
            let (gx, gy) = (x + (cw - 1) / 2, y + ch / 2);
            if piece != 0 {
                let st = Style::new().fg(fg).bg(bg).add_modifier(Modifier::BOLD);
                draw::put(buf, area, gx, gy, piece_text(piece, cw >= 3), st);
            } else if nexts.contains(&(i as u8)) {
                let dot = Style::new().fg(if i as u8 == cursor { pal::BG_BAR } else { pal::ACCENT }).bg(bg);
                draw::put(buf, area, gx, gy, "•", dot);
            }
        }
    }
    for col in 0..8u16 {
        let c = ((b'a' + col as u8) as char).to_string();
        draw::put(buf, area, ox + 2 + col * cw + (cw - 1) / 2, oy + 8 * ch, &c, muted);
    }
}

fn draw_panel(
    g: &Checkers,
    buf: &mut Buffer,
    area: Rect,
    x: u16,
    y: u16,
    h: u16,
    status: Option<(String, Style)>,
) {
    draw::put(buf, area, x, y, "MOVES", Style::new().fg(pal::MUTED));
    let rows = h.saturating_sub(if status.is_some() { 4 } else { 3 }) as usize;
    let n = g.hist.len();
    let skip = n.saturating_sub(rows);
    for (k, text) in g.hist.iter().enumerate().skip(skip) {
        let who = if k % 2 == 0 { "you" } else { "bot" };
        let line = format!("{:>3}. {who} {text}", k / 2 + 1);
        let st = Style::new().fg(if k + 1 == n { pal::TEXT } else { pal::TEXT_2 });
        put_w(buf, area, x, y + 1 + (k - skip) as u16, &line, st, PANEL_W);
    }
    let tight = u16::from(status.is_some());
    let base = y + h - 1;
    let calm = Style::new().fg(pal::TEXT_2);
    let you = format!("you ● {} ◉ {}", g.pos.count(YOU) - g.pos.kings(YOU), g.pos.kings(YOU));
    let bot = format!("bot ● {} ◉ {}", g.pos.count(BOT) - g.pos.kings(BOT), g.pos.kings(BOT));
    put_w(buf, area, x, base - 1 - tight, &you, calm, PANEL_W);
    put_w(buf, area, x, base - tight, &bot, calm, PANEL_W);
    if let Some((t, st)) = status {
        put_w(buf, area, x, base, &t, st, PANEL_W);
    }
}
