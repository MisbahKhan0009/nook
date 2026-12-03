//! Drawing for light cycles: 2-character cells, the player in green, bots in the other colours.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use super::Cycles;
use crate::draw;
use crate::game::Outcome;
use crate::pal;

const COLORS: [Color; 4] = [pal::ACCENT, pal::INFO, pal::WARN, pal::DANGER];

pub(super) fn draw(g: &Cycles, buf: &mut Buffer, area: Rect) {
    let (bw, bh) = (g.w as u16 * 2 + 2, g.h as u16 + 2);
    if draw::too_small(buf, area, bw, bh) {
        return;
    }
    let outer = draw::centered(area, bw, bh);
    draw::frame(buf, outer, Some(&format!("round {} · {} won", g.round, g.wins)));
    let inner = Rect::new(outer.x + 1, outer.y + 1, outer.width - 2, outer.height - 2);
    draw::fill(buf, inner, ' ', Style::new().bg(pal::BG_BAR));
    let at = |x: i32, y: i32| (inner.x + x as u16 * 2, inner.y + y as u16);
    for y in 0..g.h {
        for x in 0..g.w {
            let (cx, cy) = at(x, y);
            let v = g.grid[g.idx(x, y)];
            if v == 0 {
                draw::put(buf, inner, cx, cy, "· ", Style::new().fg(pal::LINE).bg(pal::BG_BAR));
            } else {
                let st = Style::new().fg(COLORS[(v as usize - 1) % 4]).bg(pal::BG_BAR);
                draw::put(buf, inner, cx, cy, "▒▒", st);
            }
        }
    }
    for (i, c) in g.cyc.iter().enumerate() {
        let (cx, cy) = at(c.x, c.y);
        let st = Style::new().fg(COLORS[i % 4]).bg(pal::BG_BAR);
        draw::put(buf, inner, cx, cy, if c.alive { "██" } else { "✕ " }, st);
    }
    if let Some(r) = g.result {
        let msg = match r {
            Outcome::Won => " you win the round · enter for the next ",
            Outcome::Draw => " everyone crashed · enter for the next ",
            _ => " you crashed · enter for the next round ",
        };
        let y = inner.y + inner.height / 2;
        draw::put_centered(buf, inner, y, msg, Style::new().fg(pal::TEXT).bg(pal::LINE));
    }
}
