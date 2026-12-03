//! Drawing the reversi board, move list and status line.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use super::Reversi;
use super::rules::{BOT, PASS, YOU, count, name};
use crate::draw;
use crate::game::Outcome;
use crate::pal;

/// Cell sizes from large to small; the smallest one draws letters instead of glyphs.
const SIZES: [(u16, u16); 4] = [(6, 3), (4, 2), (3, 1), (2, 1)];
const PANEL_W: u16 = 18;

fn dims(cw: u16, ch: u16) -> (u16, u16) {
    (8 * cw + 2, 8 * ch + 1)
}

fn put_w(buf: &mut Buffer, area: Rect, x: u16, y: u16, s: &str, st: Style, w: u16) {
    let t: String = s.chars().take(w as usize).collect();
    draw::put(buf, area, x, y, &t, st);
}

fn status_line(g: &Reversi) -> (String, Style) {
    if let Some((o, score)) = &g.over {
        let res = match o {
            Outcome::Won => "you win",
            Outcome::Lost => "bot wins",
            _ => "draw",
        };
        return (format!("{score} · {res} · enter: new game"), Style::new().fg(pal::WARN));
    }
    let passed = match g.hist.last() {
        Some((side, sq)) if *sq == PASS && *side == YOU => " · you passed",
        Some((side, sq)) if *sq == PASS && *side == BOT => " · bot passed",
        _ => "",
    };
    if g.turn == BOT {
        (format!("bot is thinking…{passed}"), Style::new().fg(pal::ACCENT_DIM))
    } else {
        (format!("your move{passed}"), Style::new().fg(pal::TEXT_2))
    }
}

pub fn draw(g: &Reversi, buf: &mut Buffer, area: Rect) {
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

fn draw_board(g: &Reversi, buf: &mut Buffer, area: Rect, ox: u16, oy: u16, cw: u16, ch: u16) {
    let moves = g.your_moves();
    let last = g.hist.iter().rev().find(|(_, s)| *s != PASS).map(|(_, s)| *s);
    let muted = Style::new().fg(pal::MUTED);
    for row in 0..8u16 {
        let y = oy + row * ch;
        draw::put(buf, area, ox, y + ch / 2, &(row + 1).to_string(), muted);
        for col in 0..8u16 {
            let sq = (row * 8 + col) as u8;
            let bit = 1u64 << sq;
            let x = ox + 2 + col * cw;
            let mut bg = if (row + col) % 2 == 0 { pal::LINE } else { pal::BG_BAR };
            let mut fg = if g.you & bit != 0 { pal::TEXT } else { pal::MUTED };
            if last == Some(sq) {
                bg = pal::ACCENT_DIM;
                fg = pal::TEXT;
            }
            if sq == g.cursor_sq() {
                bg = pal::ACCENT;
                fg = pal::BG_BAR;
            }
            draw::fill(buf, Rect::new(x, y, cw, ch), ' ', Style::new().bg(bg));
            let (gx, gy) = (x + (cw - 1) / 2, y + ch / 2);
            let disc = if g.you & bit != 0 {
                Some(if cw >= 3 { "●" } else { "#" })
            } else if g.bot & bit != 0 {
                Some(if cw >= 3 { "○" } else { "o" })
            } else {
                None
            };
            if let Some(d) = disc {
                let st = Style::new().fg(fg).bg(bg).add_modifier(Modifier::BOLD);
                draw::put(buf, area, gx, gy, d, st);
            } else if moves & bit != 0 {
                let c = if sq == g.cursor_sq() { pal::BG_BAR } else { pal::ACCENT };
                draw::put(buf, area, gx, gy, "·", Style::new().fg(c).bg(bg));
            }
        }
    }
    for col in 0..8u16 {
        let c = ((b'a' + col as u8) as char).to_string();
        draw::put(buf, area, ox + 2 + col * cw + (cw - 1) / 2, oy + 8 * ch, &c, muted);
    }
}

fn draw_panel(
    g: &Reversi,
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
    for (k, (side, sq)) in g.hist.iter().enumerate().skip(skip) {
        let who = if *side == YOU { "you" } else { "bot" };
        let line = format!("{:>3}. {who} {}", k + 1, name(*sq));
        let st = Style::new().fg(if k + 1 == n { pal::TEXT } else { pal::TEXT_2 });
        put_w(buf, area, x, y + 1 + (k - skip) as u16, &line, st, PANEL_W);
    }
    let tight = u16::from(status.is_some());
    let base = y + h - 1;
    let calm = Style::new().fg(pal::TEXT_2);
    put_w(buf, area, x, base - 1 - tight, &format!("you ● {}", count(g.you)), calm, PANEL_W);
    put_w(buf, area, x, base - tight, &format!("bot ○ {}", count(g.bot)), calm, PANEL_W);
    if let Some((t, st)) = status {
        put_w(buf, area, x, base, &t, st, PANEL_W);
    }
}
