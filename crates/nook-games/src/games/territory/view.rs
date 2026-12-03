//! Drawing for Territory: 2-character cells. Land is light shade, trails medium, heads solid.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use super::Territory;
use crate::draw;
use crate::game::Outcome;
use crate::pal;

const COLORS: [Color; 4] = [pal::ACCENT, pal::INFO, pal::WARN, pal::DANGER];

pub(super) fn draw(g: &Territory, buf: &mut Buffer, area: Rect) {
    let (bw, bh) = (g.w as u16 * 2 + 2, g.h as u16 + 2);
    if draw::too_small(buf, area, bw, bh) {
        return;
    }
    let outer = draw::centered(area, bw, bh);
    let title = format!("you {}% · target {}%", g.share(0), g.target());
    draw::frame(buf, outer, Some(&title));
    let inner = Rect::new(outer.x + 1, outer.y + 1, outer.width - 2, outer.height - 2);
    draw::fill(buf, inner, ' ', Style::new().bg(pal::BG_BAR));
    let at = |x: i32, y: i32| (inner.x + x as u16 * 2, inner.y + y as u16);
    for y in 0..g.h {
        for x in 0..g.w {
            let k = g.idx(x, y);
            let (cx, cy) = at(x, y);
            let (s, st) = if g.trail[k] != 0 {
                ("▒▒", Style::new().fg(COLORS[(g.trail[k] as usize - 1) % 4]))
            } else if g.owner[k] != 0 {
                ("░░", Style::new().fg(COLORS[(g.owner[k] as usize - 1) % 4]))
            } else {
                ("· ", Style::new().fg(pal::LINE))
            };
            draw::put(buf, inner, cx, cy, s, st.bg(pal::BG_BAR));
        }
    }
    for (i, p) in g.pl.iter().enumerate().filter(|(_, p)| p.alive) {
        let (cx, cy) = at(p.x, p.y);
        draw::put(buf, inner, cx, cy, "██", Style::new().fg(COLORS[i % 4]).bg(pal::BG_BAR));
    }
    if let Some(r) = g.result {
        let msg = match r {
            Outcome::Won => format!(" you win · {}% of the map · enter to restart ", g.share(0)),
            _ => format!(" you are out · best {}% · enter to restart ", g.best),
        };
        let y = inner.y + inner.height / 2;
        draw::put_centered(buf, inner, y, &msg, Style::new().fg(pal::TEXT).bg(pal::LINE));
    }
}
