//! Snakes and Ladders drawing: the 10×10 board (6 columns per square) with the turn panel and
//! the roll log underneath.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use super::{GOAL, LADDERS, Ladders, NAMES, SNAKES};
use crate::draw;
use crate::pal;

const CELL_W: u16 = 6;
const BOARD_W: u16 = CELL_W * 10 + 2;
const BOARD_H: u16 = 12;
const PANEL_H: u16 = 6;
const COLORS: [Color; 4] = [pal::ACCENT, pal::WARN, pal::DANGER, pal::INFO];

/// Row (0 = bottom) and column of square `n` (1..=100) on the zig-zag board.
pub fn square_xy(n: u8) -> (u16, u16) {
    let i = (n as u16).saturating_sub(1);
    let (row, c) = (i / 10, i % 10);
    (row, if row % 2 == 0 { c } else { 9 - c })
}

impl Ladders {
    pub(super) fn render(&self, buf: &mut Buffer, area: Rect) {
        if draw::too_small(buf, area, BOARD_W, BOARD_H + 1 + PANEL_H) {
            return;
        }
        let whole = draw::centered(area, BOARD_W, BOARD_H + 1 + PANEL_H);
        let board = Rect::new(whole.x, whole.y, BOARD_W, BOARD_H);
        draw::frame(buf, board, None);
        let inner = Rect::new(board.x + 1, board.y + 1, BOARD_W - 2, BOARD_H - 2);
        draw::fill(buf, inner, ' ', Style::new().bg(pal::BG_BAR));
        for n in 1..=GOAL {
            self.draw_square(buf, inner, n);
        }
        let panel = Rect::new(whole.x, board.bottom() + 1, BOARD_W, PANEL_H);
        self.draw_panel(buf, panel);
    }

    fn draw_square(&self, buf: &mut Buffer, inner: Rect, n: u8) {
        let (row, col) = square_xy(n);
        let x = inner.x + col * CELL_W;
        let y = inner.y + (9 - row);
        let shade = if (row + col) % 2 == 0 { pal::BG_PANE } else { pal::BG_BAR };
        let ladder = LADDERS.iter().find(|j| j.0 == n);
        let snake = SNAKES.iter().find(|j| j.0 == n);
        let num_fg = match (ladder, snake) {
            (Some(_), _) => pal::ACCENT,
            (_, Some(_)) => pal::DANGER,
            _ => pal::MUTED,
        };
        let base = Style::new().bg(shade);
        draw::put(buf, inner, x, y, &format!("{n:>3}"), base.fg(num_fg));
        draw::put(buf, inner, x + 3, y, "   ", base);
        let here: Vec<usize> = (0..self.pos.len()).filter(|&p| self.pos[p] == n).collect();
        if !here.is_empty() {
            for (i, &p) in here.iter().take(3).enumerate() {
                let sym = if self.turn as usize == p { "◆" } else { "●" };
                draw::put(buf, inner, x + 3 + i as u16, y, sym, base.fg(COLORS[p]));
            }
        } else if let Some(&(_, to)) = ladder.or(snake) {
            let (arrow, color) =
                if ladder.is_some() { ("▲", pal::ACCENT) } else { ("▼", pal::DANGER) };
            let target = if to >= GOAL { "✦".to_string() } else { to.to_string() };
            draw::put(buf, inner, x + 3, y, &format!("{arrow}{target}"), base.fg(color));
        }
    }

    fn draw_panel(&self, buf: &mut Buffer, r: Rect) {
        let turn = self.turn as usize;
        let st = |c: Color| Style::new().fg(c);
        let head = match self.winner {
            Some(0) => "You won".to_string(),
            Some(w) => format!("{} won", NAMES[w as usize]),
            None if turn == 0 => "Your turn · press space to roll".to_string(),
            None => format!("{}'s turn", NAMES[turn]),
        };
        let head_color = if self.winner.is_some() { pal::TEXT } else { COLORS[turn] };
        draw::put(buf, r, r.x, r.y, &head, st(head_color).add_modifier(Modifier::BOLD));
        let last = if self.die > 0 {
            format!("last roll {}", self.die)
        } else {
            "no rolls yet".to_string()
        };
        draw::put(buf, r, r.x, r.y + 1, &last, st(pal::MUTED));
        for (p, &sq) in self.pos.iter().enumerate() {
            let y = r.y + 2 + p as u16;
            draw::put(buf, r, r.x, y, "●", st(COLORS[p]));
            draw::put(buf, r, r.x + 2, y, &format!("{:<6}", NAMES[p]), st(pal::TEXT_2));
            let at = if sq == 0 { "start".to_string() } else { format!("{sq}") };
            draw::put(buf, r, r.x + 9, y, &at, st(pal::TEXT));
        }
        let lx = r.x + 21;
        for (i, e) in self.log.iter().rev().enumerate() {
            let y = r.y + 1 + i as u16;
            let name = NAMES[e.p as usize];
            draw::put(buf, r, lx, y, name, st(COLORS[e.p as usize]));
            draw::put(buf, r, lx + name.len() as u16, y, &format!(" {}", e.text), st(pal::MUTED));
        }
    }
}
