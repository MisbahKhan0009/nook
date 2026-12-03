//! Mancala drawing: bot pits on top (right to left), your pits below, stores at the ends.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use super::Mancala;
use super::rules::{PITS, pit as abs, store};
use crate::draw;
use crate::pal;

const CELL: u16 = 6;
const BW: u16 = (PITS as u16 + 2) * CELL + 2;
const BH: u16 = 8;

pub fn draw(g: &Mancala, buf: &mut Buffer, area: Rect) {
    if draw::too_small(buf, area, BW, BH) {
        return;
    }
    let outer = draw::centered(area, BW, BH);
    let frame = Rect::new(outer.x, outer.y + 1, BW, 5);
    let inner_x = frame.x + 1;
    let col_x = |c: u16| inner_x + c * CELL;
    let me = Style::new().fg(pal::ACCENT);
    draw::put(
        buf,
        outer,
        col_x(0) + 1,
        outer.y,
        "bot",
        Style::new().fg(pal::WARN),
    );
    draw::put(buf, outer, col_x(PITS as u16 + 1) + 1, outer.y, "you", me);
    draw::frame(buf, frame, Some("mancala"));
    let bg = Style::new().bg(pal::BG_BAR);
    draw::fill(buf, Rect::new(inner_x, frame.y + 1, BW - 2, 3), ' ', bg);
    let cell = |buf: &mut Buffer, col: u16, row: u16, n: u8, abs_i: usize, sel: bool, color| {
        let mut st = Style::new().fg(color).bg(pal::BG_BAR);
        if sel {
            st = st.bg(pal::SELECT);
        }
        if g.last == Some(abs_i) {
            st = st.add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
        }
        let x = col_x(col);
        let y = frame.y + 1 + row;
        draw::put(
            buf,
            frame,
            x,
            y,
            &format!("{:^w$}", n, w = CELL as usize - 1),
            st,
        );
        draw::put(buf, frame, x + CELL - 1, y, " ", st);
    };
    let human_turn = g.turn == 0 && g.result.is_none();
    for i in 0..PITS {
        let mine = g.pits[abs(0, i)];
        let sel = human_turn && g.cursor == i;
        let color = if mine == 0 { pal::LINE } else { pal::TEXT };
        cell(buf, i as u16 + 1, 2, mine, abs(0, i), sel, color);
        let theirs = g.pits[abs(1, i)];
        let color = if theirs == 0 { pal::LINE } else { pal::TEXT_2 };
        cell(
            buf,
            PITS as u16 - i as u16,
            0,
            theirs,
            abs(1, i),
            false,
            color,
        );
    }
    cell(buf, 0, 1, g.pits[store(1)], store(1), false, pal::WARN);
    cell(
        buf,
        PITS as u16 + 1,
        1,
        g.pits[store(0)],
        store(0),
        false,
        pal::ACCENT,
    );
    for i in 0..PITS {
        let st = if human_turn && g.cursor == i {
            me
        } else {
            Style::new().fg(pal::MUTED)
        };
        let x = col_x(i as u16 + 1) + CELL / 2 - 1;
        draw::put(buf, outer, x, frame.y + 5, &(i + 1).to_string(), st);
    }
    let (msg, color) = match g.result {
        Some(1) => ("you win · enter for a new game".to_string(), pal::ACCENT),
        Some(2) => ("bot wins · enter for a new game".to_string(), pal::DANGER),
        Some(_) => ("draw · enter for a new game".to_string(), pal::INFO),
        None if !g.note.is_empty() => (g.note.clone(), pal::INFO),
        None if g.turn == 0 => ("your move".to_string(), pal::TEXT_2),
        None => ("bot is thinking…".to_string(), pal::MUTED),
    };
    draw::put_centered(buf, outer, outer.y + BH - 1, &msg, Style::new().fg(color));
}
