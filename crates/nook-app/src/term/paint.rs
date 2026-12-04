//! Paints a `vt100::Screen` as a cell grid: background rectangles, text runs placed at their
//! column, cursor block.

use egui::{Color32, Context, FontFamily, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, TextFormat, Vec2, text::LayoutJob};
use nook_core::palette::{ACCENT, BG_PANE};

use super::colors::{Palette, blend};
use super::grid::{Metrics, Style, block_shape, cell_colors, row_plan};
use crate::fonts::{MONO_BOLD, MONO_ITALIC};
use crate::theme::color;

pub const FONT_SIZE: f32 = 13.0;

fn font_id(bold: bool, italic: bool) -> FontId {
    let family = if bold {
        FontFamily::Name(MONO_BOLD.into())
    } else if italic {
        FontFamily::Name(MONO_ITALIC.into())
    } else {
        FontFamily::Monospace
    };
    FontId::new(FONT_SIZE, family)
}

/// Cell size from the mono font: the real advance of a long run (so rows do not drift) and a
/// row height of 1.5x the font size.
pub fn metrics(ctx: &Context) -> Metrics {
    const N: usize = 64;
    let galley = ctx.fonts_mut(|f| f.layout_no_wrap("M".repeat(N), font_id(false, false), Color32::WHITE));
    Metrics { cw: galley.size().x / N as f32, ch: (FONT_SIZE * 1.5).round(), size: FONT_SIZE }
}

fn text_galley(painter: &Painter, text: &str, style: &Style, fg: Color32) -> std::sync::Arc<egui::Galley> {
    let format = TextFormat {
        font_id: font_id(style.bold, style.italic),
        color: fg,
        underline: if style.underline { Stroke::new(1.0_f32, fg) } else { Stroke::NONE },
        ..Default::default()
    };
    painter.layout_job(LayoutJob::single_section(text.to_string(), format))
}

fn snap(v: f32, ppp: f32) -> f32 {
    (v * ppp).round() / ppp
}

/// A rectangle on the pixel grid, so neighbouring cells leave no seams.
fn snapped(painter: &Painter, min: Pos2, max: Pos2) -> Rect {
    let ppp = painter.ctx().pixels_per_point();
    Rect::from_min_max(Pos2::new(snap(min.x, ppp), snap(min.y, ppp)), Pos2::new(snap(max.x, ppp), snap(max.y, ppp)))
}

fn put(painter: &Painter, origin: Pos2, m: &Metrics, row: u16, col: u16, text: &str, style: &Style, fg: Color32) {
    let galley = text_galley(painter, text, style, fg);
    let y = origin.y + f32::from(row) * m.ch + (m.ch - galley.size().y) / 2.0;
    painter.galley(Pos2::new(origin.x + f32::from(col) * m.cw, y), galley, fg);
}

pub struct CursorView {
    pub row: u16,
    pub col: u16,
    pub focused: bool,
}

/// Paint the whole screen with the grid's top-left at `origin`.
pub fn paint(painter: &Painter, origin: Pos2, screen: &vt100::Screen, pal: &Palette, m: &Metrics, cursor: Option<CursorView>) {
    let (rows, cols) = screen.size();
    for row in 0..rows {
        let plan = row_plan(screen, pal, row, cols);
        for bg in &plan.bgs {
            let min = Pos2::new(origin.x + f32::from(bg.col) * m.cw, origin.y + f32::from(row) * m.ch);
            let rect = snapped(painter, min, min + Vec2::new(f32::from(bg.len) * m.cw, m.ch));
            painter.rect_filled(rect, 0.0, color(bg.color));
        }
        for b in &plan.blocks {
            let cell_min = Pos2::new(origin.x + f32::from(b.col) * m.cw, origin.y + f32::from(row) * m.ch);
            let (rects, share) = block_shape(b.ch);
            let fill = if share < 1.0 { color(blend(BG_PANE, b.fg, share)) } else { color(b.fg) };
            for r in rects {
                let p = |fx: f32, fy: f32| cell_min + Vec2::new(fx * m.cw, fy * m.ch);
                painter.rect_filled(snapped(painter, p(r[0], r[1]), p(r[2], r[3])), 0.0, fill);
            }
        }
        for run in &plan.texts {
            put(painter, origin, m, row, run.col, &run.text, &run.style, color(run.style.fg));
        }
    }
    if let Some(c) = cursor {
        paint_cursor(painter, origin, screen, pal, m, &c);
    }
}

fn paint_cursor(painter: &Painter, origin: Pos2, screen: &vt100::Screen, pal: &Palette, m: &Metrics, c: &CursorView) {
    let cell = screen.cell(c.row, c.col);
    let wide = cell.is_some_and(vt100::Cell::is_wide);
    let min = Pos2::new(origin.x + f32::from(c.col) * m.cw, origin.y + f32::from(c.row) * m.ch);
    let rect = Rect::from_min_size(min, Vec2::new(if wide { 2.0 } else { 1.0 } * m.cw, m.ch));
    if c.focused {
        painter.rect_filled(rect, 0.0, color(ACCENT));
        if let Some(cell) = cell.filter(|cl| cl.has_contents() && cl.contents() != " ") {
            let (style, _) = (super::grid::cell_style(cell, pal), cell_colors(cell, pal));
            put(painter, origin, m, c.row, c.col, cell.contents(), &style, color(BG_PANE));
        }
    } else {
        painter.rect_stroke(rect.shrink(0.5), 0.0, Stroke::new(1.0_f32, color(ACCENT)), StrokeKind::Inside);
    }
}
