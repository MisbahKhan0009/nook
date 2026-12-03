//! Gomoku drawing: framed 15x15 grid, 2 columns per intersection.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use super::Gomoku;
use super::rules::{N, idx};
use crate::draw;
use crate::pal;

const BW: u16 = N as u16 * 2 + 2;
const BH: u16 = N as u16 + 3;
/// Wide enough for the longest status line.
const AW: u16 = 32;
/// Star points (hoshi) of a 15x15 board.
const STARS: [(usize, usize); 5] = [(3, 3), (11, 3), (7, 7), (3, 11), (11, 11)];

pub fn draw(g: &Gomoku, buf: &mut Buffer, area: Rect) {
    if draw::too_small(buf, area, AW, BH) {
        return;
    }
    let outer = draw::centered(area, AW, BH);
    let frame = Rect::new(outer.x + (outer.width - BW) / 2, outer.y, BW, N as u16 + 2);
    draw::frame(buf, frame, Some("gomoku"));
    draw::fill(
        buf,
        Rect::new(frame.x + 1, frame.y + 1, BW - 2, N as u16),
        ' ',
        Style::new().bg(pal::BG_BAR),
    );
    let playing = g.result.is_none() && g.turn == 1;
    for y in 0..N {
        for x in 0..N {
            let i = idx(x, y);
            let (sym, fg) = match g.cells[i] {
                1 => ("●", pal::ACCENT),
                2 => ("○", pal::WARN),
                _ if STARS.contains(&(x, y)) => ("+", pal::MUTED),
                _ => ("·", pal::LINE),
            };
            let mut st = Style::new().fg(fg).bg(pal::BG_BAR);
            if g.line.contains(&i) {
                st = st.bg(pal::SELECT).add_modifier(Modifier::BOLD);
            } else if g.last == Some(i) {
                st = st.bg(pal::ACCENT_DIM).add_modifier(Modifier::BOLD);
            }
            if playing && (x, y) == (g.cx, g.cy) {
                st = st
                    .bg(pal::SELECT)
                    .fg(if g.cells[i] == 0 { pal::TEXT } else { fg });
            }
            let (px, py) = (frame.x + 1 + x as u16 * 2, frame.y + 1 + y as u16);
            draw::put(buf, frame, px, py, sym, st);
            draw::put(buf, frame, px + 1, py, " ", st);
        }
    }
    let (msg, color) = match g.result {
        Some(1) => ("you win · enter for a new game", pal::ACCENT),
        Some(2) => ("bot wins · enter for a new game", pal::DANGER),
        Some(_) => ("draw · enter for a new game", pal::INFO),
        None if g.turn == 1 => ("your move  ● you  ○ bot", pal::TEXT_2),
        None => ("bot is thinking…", pal::MUTED),
    };
    draw::put_centered(buf, outer, outer.y + BH - 1, msg, Style::new().fg(color));
}
