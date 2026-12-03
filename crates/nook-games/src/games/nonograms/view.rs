//! Drawing the nonogram: column clues above, row clues left, 2-character cells.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use super::Nonograms;
use super::solver::{E, F};
use crate::draw;
use crate::pal;

fn row_text(clue: &[u8]) -> String {
    let parts: Vec<String> = if clue.is_empty() {
        vec!["0".into()]
    } else {
        clue.iter().map(|n| n.to_string()).collect()
    };
    parts.join(" ")
}

pub fn draw(g: &Nonograms, buf: &mut Buffer, area: Rect) {
    let row_w = g
        .clues
        .rows
        .iter()
        .map(|c| row_text(c).len())
        .max()
        .unwrap_or(1) as u16;
    let col_h = g
        .clues
        .cols
        .iter()
        .map(|c| c.len().max(1))
        .max()
        .unwrap_or(1) as u16;
    let (gw, gh) = (g.w as u16 * 2, g.h as u16);
    let (tw, th) = (row_w + 1 + gw, col_h + gh + 2);
    if draw::too_small(buf, area, tw, th) {
        return;
    }
    let outer = draw::centered(area, tw, th);
    let (gx, gy) = (outer.x + row_w + 1, outer.y + col_h);
    let bar = |fg: Color| Style::new().fg(fg).bg(pal::BG_BAR);

    for x in 0..g.w {
        let clue = &g.clues.cols[x];
        let col = if g.col_done(x) {
            pal::ACCENT_DIM
        } else if x == g.cx {
            pal::TEXT
        } else {
            pal::TEXT_2
        };
        let list: Vec<u8> = if clue.is_empty() {
            vec![0]
        } else {
            clue.clone()
        };
        for (t, n) in list.iter().rev().enumerate() {
            let y = gy.saturating_sub(1 + t as u16);
            draw::put(
                buf,
                outer,
                gx + x as u16 * 2,
                y,
                &format!("{n:>2}"),
                bar(col),
            );
        }
    }
    for y in 0..g.h {
        let text = row_text(&g.clues.rows[y]);
        let col = if g.row_done(y) {
            pal::ACCENT_DIM
        } else if y == g.cy {
            pal::TEXT
        } else {
            pal::TEXT_2
        };
        let x = gx.saturating_sub(1 + text.len() as u16);
        draw::put(buf, outer, x, gy + y as u16, &text, bar(col));
    }

    let field = Rect::new(gx, gy, gw, gh);
    for y in 0..g.h {
        for x in 0..g.w {
            let shade = if (x / 5 + y / 5) % 2 == 0 {
                pal::BG_BAR
            } else {
                pal::BG_PANE
            };
            let here = x == g.cx && y == g.cy && !g.solved;
            let bg = if here { pal::SELECT } else { shade };
            let (sym, fg) = match g.cells[y * g.w + x] {
                F => ("██", pal::ACCENT),
                E => ("× ", pal::MUTED),
                _ if here => ("◦ ", pal::TEXT),
                _ => ("· ", pal::LINE),
            };
            draw::put(
                buf,
                field,
                gx + x as u16 * 2,
                gy + y as u16,
                sym,
                Style::new().fg(fg).bg(bg),
            );
        }
    }

    let (msg, color) = if g.solved {
        (" solved · enter: next puzzle ".to_string(), pal::ACCENT)
    } else {
        (
            format!("{}×{} {} · space fill · x mark", g.w, g.h, g.name),
            pal::MUTED,
        )
    };
    draw::put_centered(buf, area, gy + gh + 1, &msg, Style::new().fg(color));
}
