//! Connect Four drawing: a framed 7x6 grid, 3 columns per cell, cursor arrow above.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use super::Connect4;
use super::rules::{H, W, idx};
use crate::draw;
use crate::pal;

const BW: u16 = W as u16 * 3 + 2;
const BH: u16 = H as u16 + 4;
/// Wide enough for the longest status line.
const AW: u16 = 32;

pub fn draw(g: &Connect4, buf: &mut Buffer, area: Rect) {
    if draw::too_small(buf, area, AW, BH) {
        return;
    }
    let outer = draw::centered(area, AW, BH);
    let x0 = outer.x + (outer.width - BW) / 2;
    let frame = Rect::new(x0, outer.y + 1, BW, H as u16 + 2);
    if g.result.is_none() && g.turn == 1 {
        let ax = x0 + 2 + g.cursor as u16 * 3;
        draw::put(buf, outer, ax, outer.y, "▼", Style::new().fg(pal::ACCENT));
    }
    draw::frame(buf, frame, Some("connect four"));
    let bg = Style::new().bg(pal::BG_BAR);
    draw::fill(
        buf,
        Rect::new(frame.x + 1, frame.y + 1, BW - 2, H as u16),
        ' ',
        bg,
    );
    for r in 0..H {
        for c in 0..W {
            let i = idx(r, c);
            let (sym, fg) = match g.cells[i] {
                1 => ("●", pal::ACCENT),
                2 => ("●", pal::WARN),
                _ => ("·", pal::LINE),
            };
            let mut st = Style::new().fg(fg).bg(pal::BG_BAR);
            if g.line.contains(&i) {
                st = st.bg(pal::SELECT).add_modifier(Modifier::BOLD);
            } else if g.last == Some(i) {
                st = st.add_modifier(Modifier::BOLD);
            }
            let x = frame.x + 1 + c as u16 * 3;
            let y = frame.y + 1 + r as u16;
            draw::put(buf, frame, x, y, " ", st);
            draw::put(buf, frame, x + 1, y, sym, st);
            draw::put(buf, frame, x + 2, y, " ", st);
        }
    }
    let (msg, color) = match g.result {
        Some(1) => ("you win · enter for a new game", pal::ACCENT),
        Some(2) => ("bot wins · enter for a new game", pal::DANGER),
        Some(_) => ("draw · enter for a new game", pal::INFO),
        None if g.turn == 1 => ("your move", pal::TEXT_2),
        None => ("bot is thinking…", pal::MUTED),
    };
    draw::put_centered(buf, outer, outer.y + BH - 1, msg, Style::new().fg(color));
}
