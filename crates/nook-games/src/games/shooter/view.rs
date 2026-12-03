//! Drawing for the space shooter: one character per column, one row per line.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use super::{H, Shooter, W};
use crate::draw;
use crate::pal;

const FIELD_W: u16 = W as u16;
const FIELD_H: u16 = H as u16;

pub fn draw(g: &Shooter, buf: &mut Buffer, area: Rect) {
    let (bw, bh) = (FIELD_W + 2, FIELD_H + 2);
    if draw::too_small(buf, area, bw, bh) {
        return;
    }
    let outer = draw::centered(area, bw, bh);
    let hearts = "♥".repeat(g.lives.min(9) as usize);
    draw::frame(buf, outer, Some(&format!("score {} · wave {} · {}", g.score, g.wave, hearts)));
    let inner = Rect::new(outer.x + 1, outer.y + 1, FIELD_W, FIELD_H);
    draw::fill(buf, inner, ' ', Style::new().bg(pal::BG_BAR));
    let put = |buf: &mut Buffer, x: f64, y: f64, s: &str, st: Style| {
        // sprites are centred on (x, y); skip anything outside the field
        let w = s.chars().count() as i32;
        let cx = x.round() as i32 - w / 2;
        let cy = y.round() as i32;
        if cy < 0 || cy >= FIELD_H as i32 || cx < 0 || cx + w > FIELD_W as i32 {
            return;
        }
        draw::put(buf, inner, inner.x + cx as u16, inner.y + cy as u16, s, st);
    };
    let bg = |c| Style::new().fg(c).bg(pal::BG_BAR);
    for e in &g.enemies {
        let (x, y) = g.pos(e);
        let (glyph, color) = match e.kind {
            0 => ("▟█▙", pal::DANGER),
            1 => ("◢█◣", pal::WARN),
            _ => ("▐◉▌", pal::INFO),
        };
        // damaged tough enemies dim
        let color = if e.hp < super::patterns::hp(e.kind) { pal::MUTED } else { color };
        put(buf, x, y, glyph, bg(color));
    }
    for &(x, y) in &g.bullets {
        put(buf, x, y, "│", bg(pal::ACCENT));
    }
    for &(x, y) in &g.shots {
        put(buf, x, y, "•", bg(pal::WARN));
    }
    let blink = g.invuln > 0.0 && (g.invuln * 8.0) as u32 % 2 == 0;
    if !g.over && !blink {
        put(buf, g.ship_x, H - 1.0, "◢▲◣", bg(pal::ACCENT));
    }
    if g.inter > 0.0 {
        let msg = format!(" wave {} ", g.wave);
        draw::put_centered(buf, inner, inner.y + inner.height / 2, &msg, Style::new().fg(pal::TEXT).bg(pal::LINE));
    }
    if g.over {
        let msg = format!(" game over · score {} · enter to restart ", g.score);
        draw::put_centered(buf, inner, inner.y + inner.height / 2, &msg, Style::new().fg(pal::TEXT).bg(pal::LINE));
    }
}
