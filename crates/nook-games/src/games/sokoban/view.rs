//! Drawing the Sokoban board.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use super::Sokoban;
use crate::draw;
use crate::pal;

pub fn draw(g: &Sokoban, buf: &mut Buffer, area: Rect) {
    let b = &g.board;
    let (bw, bh) = ((b.w * 2) as u16, b.h as u16);
    let (ow, oh) = ((bw + 2).max(34), bh + 4);
    if draw::too_small(buf, area, ow, oh) {
        return;
    }
    let outer = draw::centered(area, ow, oh);
    let title = format!(
        "level {} · moves {} · pushes {}",
        g.idx + 1,
        g.hist.len(),
        g.pushes()
    );
    draw::frame(buf, outer, Some(&title));
    let inner = Rect::new(outer.x + 1, outer.y + 1, outer.width - 2, outer.height - 2);
    draw::fill(buf, inner, ' ', Style::new().bg(pal::BG_BAR));
    let field = draw::centered(Rect::new(inner.x, inner.y, inner.width, bh), bw, bh);
    for i in 0..b.w * b.h {
        let (x, y) = b.xy(i);
        let (cx, cy) = (field.x + x as u16 * 2, field.y + y as u16);
        let bg = Style::new().bg(pal::BG_BAR);
        let boxed = g.boxes.contains(&i);
        let (sym, color) = if i == g.player {
            ("◖◗", pal::TEXT)
        } else if boxed && b.goal[i] {
            ("▐▌", pal::ACCENT)
        } else if boxed {
            ("▐▌", pal::WARN)
        } else if b.wall[i] {
            ("██", pal::SELECT)
        } else if b.goal[i] {
            ("◇ ", pal::ACCENT_DIM)
        } else {
            ("  ", pal::LINE)
        };
        draw::put(buf, field, cx, cy, sym, bg.fg(color));
    }
    let y = inner.y + bh + 1;
    let (msg, color) = if g.all_clear() {
        (" all 50 levels solved ".to_string(), pal::ACCENT)
    } else if g.solved {
        let best = g.best[g.idx].unwrap_or(0);
        (
            format!(" solved · best {best} · enter for next "),
            pal::ACCENT,
        )
    } else {
        let best = g.best[g.idx].map_or("–".to_string(), |b| b.to_string());
        (format!("best {best} · u undo · r restart"), pal::MUTED)
    };
    draw::put_centered(buf, inner, y, &msg, Style::new().fg(color).bg(pal::BG_BAR));
}
