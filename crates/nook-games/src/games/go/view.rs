//! Go drawing: framed 9x9 grid (2 columns per point), captures, komi and the last move.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use super::Go;
use super::rules::N;
use crate::draw;
use crate::pal;

const BW: u16 = N as u16 * 2 + 2;
const BH: u16 = N as u16 + 4;
const AW: u16 = 48;
/// Star points of a 9x9 board.
const STARS: [(usize, usize); 5] = [(2, 2), (6, 2), (4, 4), (2, 6), (6, 6)];

pub fn draw(g: &Go, buf: &mut Buffer, area: Rect) {
    if draw::too_small(buf, area, AW, BH) {
        return;
    }
    let outer = draw::centered(area, AW, BH);
    let frame = Rect::new(outer.x + (outer.width - BW) / 2, outer.y, BW, N as u16 + 2);
    draw::frame(buf, frame, Some("go 9×9"));
    let inner = Rect::new(frame.x + 1, frame.y + 1, BW - 2, N as u16);
    draw::fill(buf, inner, ' ', Style::new().bg(pal::BG_BAR));
    let playing = !g.over() && g.turn == 1;
    for y in 0..N {
        for x in 0..N {
            let i = y * N + x;
            let (sym, fg) = match g.cells[i] {
                1 => ("●", pal::ACCENT),
                2 => ("○", pal::WARN),
                _ if g.ko == Some(i) => ("×", pal::DANGER),
                _ if STARS.contains(&(x, y)) => ("+", pal::MUTED),
                _ => ("·", pal::LINE),
            };
            let mut st = Style::new().fg(fg).bg(pal::BG_BAR);
            if g.last == Some(i) {
                st = st.bg(pal::ACCENT_DIM).add_modifier(Modifier::BOLD);
            }
            if playing && (x, y) == (g.cx, g.cy) {
                st = st
                    .bg(pal::SELECT)
                    .fg(if g.cells[i] == 0 { pal::TEXT } else { fg });
            }
            let (px, py) = (inner.x + x as u16 * 2, inner.y + y as u16);
            draw::put(buf, inner, px, py, sym, st);
            draw::put(buf, inner, px + 1, py, " ", st);
        }
    }
    let line = format!(
        "● you took {} · ○ bot took {} · komi 6.5",
        g.caps[0], g.caps[1]
    );
    draw::put_centered(
        buf,
        outer,
        frame.bottom(),
        &line,
        Style::new().fg(pal::MUTED),
    );
    let (msg, color) = match g.final2 {
        Some(m) => {
            let (b, w) = g.position().area();
            let who = if m > 0 { "you win" } else { "bot wins" };
            let c = if m > 0 { pal::ACCENT } else { pal::DANGER };
            (format!("{who} · {b} vs {w}+6.5 · enter for a new game"), c)
        }
        None if !g.note.is_empty() => (g.note.clone(), pal::INFO),
        None if g.turn == 1 => ("your move · x passes".to_string(), pal::TEXT_2),
        None => ("bot is thinking…".to_string(), pal::MUTED),
    };
    draw::put_centered(buf, outer, frame.bottom() + 1, &msg, Style::new().fg(color));
}
