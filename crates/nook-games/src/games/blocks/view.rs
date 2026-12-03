//! Drawing for Blocks: hold and stats on the left, the well in the middle, next queue on the
//! right. Every cell is 2 characters wide.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use super::{Blocks, H, NEXT_SHOWN, W, pieces};
use crate::draw;
use crate::pal;

const PANEL_W: u16 = 12;
const WELL_W: u16 = W as u16 * 2 + 2;
const TOTAL_W: u16 = PANEL_W * 2 + WELL_W;
/// 20 rows plus the floor.
const TOTAL_H: u16 = H as u16 + 1;

pub fn draw(g: &Blocks, buf: &mut Buffer, area: Rect) {
    if draw::too_small(buf, area, TOTAL_W, TOTAL_H) {
        return;
    }
    let r = draw::centered(area, TOTAL_W, TOTAL_H);
    let well = Rect::new(r.x + PANEL_W, r.y, WELL_W, TOTAL_H);
    draw_well(g, buf, well);
    draw_left(g, buf, Rect::new(r.x, r.y, PANEL_W, TOTAL_H));
    draw_right(g, buf, Rect::new(well.right(), r.y, PANEL_W, TOTAL_H));
    if g.over {
        let msg = format!(" game over · score {} ", g.score);
        let y = well.y + 9;
        draw::put_centered(buf, well, y, &msg, Style::new().fg(pal::TEXT).bg(pal::LINE));
        draw::put_centered(buf, well, y + 1, " enter to restart ", Style::new().fg(pal::TEXT).bg(pal::LINE));
    }
}

fn draw_well(g: &Blocks, buf: &mut Buffer, well: Rect) {
    let wall = Style::new().fg(pal::SELECT);
    let bg = Style::new().bg(pal::BG_BAR);
    let dot = Style::new().fg(pal::LINE).bg(pal::BG_BAR);
    let inner = Rect::new(well.x + 1, well.y, WELL_W - 2, H as u16);
    draw::fill(buf, inner, ' ', bg);
    for y in 0..H as u16 {
        draw::put(buf, well, well.x, well.y + y, "│", wall);
        draw::put(buf, well, well.right() - 1, well.y + y, "│", wall);
    }
    let floor = format!("└{}┘", "─".repeat(WELL_W as usize - 2));
    draw::put(buf, well, well.x, well.y + H as u16, &floor, wall);
    let at = |x: i32, y: i32| (inner.x + x as u16 * 2, inner.y + y as u16);
    for y in 0..H {
        for x in 0..W {
            let (cx, cy) = at(x, y);
            match g.board[(y * W + x) as usize] {
                0 => draw::put(buf, inner, cx, cy, "· ", dot),
                k => {
                    let st = Style::new().fg(pieces::color(k - 1)).bg(pal::BG_BAR);
                    draw::put(buf, inner, cx, cy, "██", st);
                }
            }
        }
    }
    if g.over {
        return;
    }
    let ghost = Style::new().fg(pal::SELECT).bg(pal::BG_BAR);
    for (x, y) in g.ghost().cells() {
        if y >= 0 && y < H {
            let (cx, cy) = at(x, y);
            draw::put(buf, inner, cx, cy, "░░", ghost);
        }
    }
    let st = Style::new().fg(pieces::color(g.cur.kind)).bg(pal::BG_BAR);
    for (x, y) in g.cur.cells() {
        if y >= 0 && y < H {
            let (cx, cy) = at(x, y);
            draw::put(buf, inner, cx, cy, "██", st);
        }
    }
}

/// A small preview of a piece with its top-left at (x, y).
fn preview(buf: &mut Buffer, area: Rect, x: u16, y: u16, kind: u8, dim: bool) {
    let cells = pieces::cells(kind, 0);
    let top = cells.iter().map(|c| c.1).min().unwrap_or(0);
    let color = if dim { pal::MUTED } else { pieces::color(kind) };
    for (cx, cy) in cells {
        let px = x + cx as u16 * 2;
        draw::put(buf, area, px, y + (cy - top) as u16, "██", Style::new().fg(color));
    }
}

fn label(buf: &mut Buffer, area: Rect, y: u16, s: &str) {
    draw::put(buf, area, area.x + 1, area.y + y, s, Style::new().fg(pal::MUTED));
}

fn draw_left(g: &Blocks, buf: &mut Buffer, p: Rect) {
    label(buf, p, 0, "hold");
    if let Some(k) = g.hold {
        preview(buf, p, p.x + 1, p.y + 2, k, g.hold_used);
    }
    let value = Style::new().fg(pal::TEXT);
    let rows = [
        ("score", g.score.to_string()),
        ("lines", g.lines.to_string()),
        ("level", g.speed_level().to_string()),
        ("best", g.best.max(g.score).to_string()),
    ];
    for (i, (name, val)) in rows.iter().enumerate() {
        let y = 7 + i as u16 * 3;
        label(buf, p, y, name);
        draw::put(buf, p, p.x + 1, p.y + y + 1, val, value);
    }
}

fn draw_right(g: &Blocks, buf: &mut Buffer, p: Rect) {
    label(buf, p, 0, "next");
    for (i, &k) in g.queue.iter().take(NEXT_SHOWN).enumerate() {
        preview(buf, p, p.x + 2, p.y + 2 + i as u16 * 3, k, false);
    }
}
