//! Drawing for Sea Battle: your fleet on the left, enemy waters on the right, 2-character cells.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use super::rules::N;
use super::{Phase, SeaBattle, Turn};
use crate::draw;
use crate::pal;

const BOARD_W: u16 = N as u16 * 2 + 2;
const BOARD_H: u16 = N as u16 + 2;

pub(super) fn draw(g: &SeaBattle, buf: &mut Buffer, area: Rect) {
    let (w, h) = (BOARD_W * 2 + 2, BOARD_H + 3);
    if draw::too_small(buf, area, w, h) {
        return;
    }
    let whole = draw::centered(area, w, h);
    let left = Rect::new(whole.x, whole.y, BOARD_W, BOARD_H);
    let right = Rect::new(whole.x + BOARD_W + 2, whole.y, BOARD_W, BOARD_H);
    draw::frame(buf, left, Some("your fleet"));
    draw::frame(buf, right, Some("enemy waters"));
    let (li, ri) = (inner(left), inner(right));
    let water = Style::new().bg(pal::BG_BAR);
    draw::fill(buf, li, ' ', water);
    draw::fill(buf, ri, ' ', water);
    let placing = g.phase == Phase::Place;
    for y in 0..N {
        for x in 0..N {
            own_cell(g, buf, li, x, y);
            enemy_cell(g, buf, ri, x, y);
        }
    }
    if placing {
        if let Some(s) = g.pending() {
            let ok = g.mine.can_place(&s);
            let color = if ok { pal::ACCENT } else { pal::DANGER };
            for (x, y) in s.cells().into_iter().filter(|&(x, y)| x < N && y < N) {
                let (cx, cy) = (li.x + x as u16 * 2, li.y + y as u16);
                draw::put(buf, li, cx, cy, "██", Style::new().fg(color).bg(pal::BG_BAR));
            }
        }
    } else if g.phase == Phase::Play && g.turn == Turn::You {
        let (cx, cy) = (ri.x + g.cx as u16 * 2, ri.y + g.cy as u16);
        let st = Style::new().fg(pal::ACCENT).bg(pal::SELECT);
        draw::put(buf, ri, cx, cy, "[]", st);
    }
    let y = whole.y + BOARD_H;
    let note = match (g.phase, g.pending()) {
        (Phase::Place, Some(s)) => {
            let name = super::rules::FLEET[g.mine.ships.len()].1;
            format!("place the {name} ({}) · space rotates · a places all", s.len)
        }
        (Phase::Over, _) => format!("{} · enter for a new game", g.msg),
        _ => g.msg.clone(),
    };
    draw::put_centered(buf, whole, y, &note, Style::new().fg(pal::TEXT));
    let counts = format!("afloat: you {} · enemy {}", g.mine.afloat(), g.theirs.afloat());
    draw::put_centered(buf, whole, y + 1, &counts, Style::new().fg(pal::MUTED));
}

fn inner(r: Rect) -> Rect {
    Rect::new(r.x + 1, r.y + 1, r.width.saturating_sub(2), r.height.saturating_sub(2))
}

fn own_cell(g: &SeaBattle, buf: &mut Buffer, r: Rect, x: usize, y: usize) {
    let (cx, cy) = (r.x + x as u16 * 2, r.y + y as u16);
    let bg = pal::BG_BAR;
    let (s, st) = match (g.mine.ship_at(x, y), g.mine.shot_at(x, y)) {
        (Some(i), 2) if g.mine.sunk(i) => ("▓▓", Style::new().fg(pal::DANGER).bg(bg)),
        (Some(_), 2) => ("✕ ", Style::new().fg(pal::DANGER).bg(bg)),
        (Some(_), _) => ("██", Style::new().fg(pal::ACCENT_DIM).bg(bg)),
        (None, 1) => ("• ", Style::new().fg(pal::INFO).bg(bg)),
        _ => ("· ", Style::new().fg(pal::LINE).bg(bg)),
    };
    draw::put(buf, r, cx, cy, s, st);
}

fn enemy_cell(g: &SeaBattle, buf: &mut Buffer, r: Rect, x: usize, y: usize) {
    let (cx, cy) = (r.x + x as u16 * 2, r.y + y as u16);
    let bg = pal::BG_BAR;
    let (s, st) = match g.theirs.shot_at(x, y) {
        2 if g.theirs.ship_at(x, y).is_some_and(|i| g.theirs.sunk(i)) => {
            ("▓▓", Style::new().fg(pal::DANGER).bg(bg))
        }
        2 => ("✕ ", Style::new().fg(pal::DANGER).bg(bg)),
        1 => ("• ", Style::new().fg(pal::INFO).bg(bg)),
        _ => ("· ", Style::new().fg(pal::LINE).bg(bg)),
    };
    draw::put(buf, r, cx, cy, s, st);
}
