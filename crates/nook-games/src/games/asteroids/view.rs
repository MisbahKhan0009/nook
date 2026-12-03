//! Half-block drawing: a pixel canvas twice as tall as the character grid, flattened into
//! `▀` cells (top pixel as foreground, bottom pixel as background).

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use super::{Asteroids, PH, W};
use crate::draw;
use crate::pal;

const CELLS_W: u16 = W as u16;
const CELLS_H: u16 = PH as u16 / 2;

/// A grid of optional colours, one per half-block pixel.
pub struct Canvas {
    w: i32,
    h: i32,
    px: Vec<Option<Color>>,
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Canvas {
        Canvas { w, h, px: vec![None; (w * h) as usize] }
    }

    pub fn set(&mut self, x: i32, y: i32, c: Color) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.px[(y * self.w + x) as usize] = Some(c);
        }
    }

    pub fn get(&self, x: i32, y: i32) -> Option<Color> {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return None;
        }
        self.px[(y * self.w + x) as usize]
    }

    /// Bresenham line, clipped by `set`.
    pub fn line(&mut self, a: (f64, f64), b: (f64, f64), c: Color) {
        let (mut x0, mut y0) = (a.0.round() as i32, a.1.round() as i32);
        let (x1, y1) = (b.0.round() as i32, b.1.round() as i32);
        let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
        let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
        let mut err = dx + dy;
        for _ in 0..(dx - dy + 1).min(400) {
            self.set(x0, y0, c);
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
    }

    /// Closed outline through `pts`.
    pub fn outline(&mut self, pts: &[(f64, f64)], c: Color) {
        for i in 0..pts.len() {
            self.line(pts[i], pts[(i + 1) % pts.len()], c);
        }
    }

    /// Write the canvas into `buf` with its top-left cell at `origin`.
    pub fn blit(&self, buf: &mut Buffer, clip: Rect, origin: (u16, u16)) {
        for cy in 0..(self.h / 2) {
            for cx in 0..self.w {
                let (top, bottom) = (self.get(cx, cy * 2), self.get(cx, cy * 2 + 1));
                let (sym, st) = match (top, bottom) {
                    (None, None) => continue,
                    (Some(t), None) => ("▀", Style::new().fg(t).bg(pal::BG_BAR)),
                    (None, Some(b)) => ("▄", Style::new().fg(b).bg(pal::BG_BAR)),
                    (Some(t), Some(b)) if t == b => ("█", Style::new().fg(t).bg(pal::BG_BAR)),
                    (Some(t), Some(b)) => ("▀", Style::new().fg(t).bg(b)),
                };
                draw::put(buf, clip, origin.0 + cx as u16, origin.1 + cy as u16, sym, st);
            }
        }
    }
}

fn rotate(p: (f64, f64), a: f64, at: (f64, f64)) -> (f64, f64) {
    let (s, c) = a.sin_cos();
    (at.0 + p.0 * c - p.1 * s, at.1 + p.0 * s + p.1 * c)
}

/// Render the whole field to a canvas (also used by tests).
pub fn render(g: &Asteroids) -> Canvas {
    let mut cv = Canvas::new(W as i32, PH as i32);
    // wrapped copies so shapes crossing an edge show on the other side too
    let offsets = [-1.0, 0.0, 1.0];
    for r in &g.rocks {
        let n = r.shape.len();
        for ox in offsets {
            for oy in offsets {
                let at = (r.x + ox * W, r.y + oy * PH);
                let pts: Vec<(f64, f64)> = (0..n)
                    .map(|i| {
                        let a = r.angle + i as f64 / n as f64 * std::f64::consts::TAU;
                        let rad = r.radius() * r.shape[i];
                        (at.0 + a.cos() * rad, at.1 + a.sin() * rad)
                    })
                    .collect();
                cv.outline(&pts, pal::TEXT_2);
            }
        }
    }
    for b in &g.bullets {
        cv.set(b.x.round() as i32, b.y.round() as i32, pal::ACCENT);
        cv.set(b.x.round() as i32, b.y.round() as i32 + 1, pal::ACCENT);
    }
    let blink = g.invuln > 0.0 && (g.invuln * 8.0) as u32 % 2 == 0;
    if !g.over && !blink {
        let s = &g.ship;
        for ox in offsets {
            for oy in offsets {
                let at = (s.x + ox * W, s.y + oy * PH);
                let pts =
                    [(0.0, -3.2), (-2.2, 2.4), (0.0, 1.2), (2.2, 2.4)].map(|p| rotate(p, s.angle, at));
                cv.outline(&pts, pal::ACCENT);
                if g.thrust > 0.0 {
                    cv.line(rotate((0.0, 1.6), s.angle, at), rotate((0.0, 4.4), s.angle, at), pal::WARN);
                }
            }
        }
    }
    cv
}

pub fn draw(g: &Asteroids, buf: &mut Buffer, area: Rect) {
    let (bw, bh) = (CELLS_W + 2, CELLS_H + 2);
    if draw::too_small(buf, area, bw, bh) {
        return;
    }
    let outer = draw::centered(area, bw, bh);
    let hearts = "♥".repeat(g.lives.min(9) as usize);
    draw::frame(buf, outer, Some(&format!("score {} · wave {} · {}", g.score, g.wave, hearts)));
    let inner = Rect::new(outer.x + 1, outer.y + 1, CELLS_W, CELLS_H);
    draw::fill(buf, inner, ' ', Style::new().bg(pal::BG_BAR));
    render(g).blit(buf, inner, (inner.x, inner.y));
    let msg = if g.over {
        format!(" game over · score {} · enter to restart ", g.score)
    } else if g.inter > 0.0 {
        format!(" wave {} ", g.wave)
    } else {
        return;
    };
    draw::put_centered(buf, inner, inner.y + inner.height / 2, &msg, Style::new().fg(pal::TEXT).bg(pal::LINE));
}
