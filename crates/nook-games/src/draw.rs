//! Drawing helpers shared by all games. Everything clips to the buffer, so a game never panics
//! on a tiny or empty area.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::pal;

/// Write `s` at (x, y), clipped to `area` and the buffer.
pub fn put(buf: &mut Buffer, area: Rect, x: u16, y: u16, s: &str, style: Style) {
    let clip = area.intersection(buf.area);
    if clip.is_empty() || y < clip.y || y >= clip.bottom() || x >= clip.right() || x < clip.x {
        return;
    }
    buf.set_stringn(x, y, s, (clip.right() - x) as usize, style);
}

/// Fill `r` (clipped to the buffer) with `ch` in `style`.
pub fn fill(buf: &mut Buffer, r: Rect, ch: char, style: Style) {
    let r = r.intersection(buf.area);
    let mut tmp = [0u8; 4];
    let s: &str = ch.encode_utf8(&mut tmp);
    for y in r.y..r.bottom() {
        for x in r.x..r.right() {
            if let Some(c) = buf.cell_mut((x, y)) {
                c.set_symbol(s).set_style(style);
            }
        }
    }
}

/// Centre `s` on row `y` of `area`.
pub fn put_centered(buf: &mut Buffer, area: Rect, y: u16, s: &str, style: Style) {
    let w = s.chars().count().min(u16::MAX as usize) as u16;
    let x = area.x + area.width.saturating_sub(w) / 2;
    put(buf, area, x, y, s, style);
}

/// Thin box in the nook style (`─│┌┐└┘` in the border colour), with an optional title.
pub fn frame(buf: &mut Buffer, r: Rect, title: Option<&str>) {
    if r.width < 2 || r.height < 2 {
        return;
    }
    let st = Style::new().fg(pal::SELECT);
    let (x2, y2) = (r.right() - 1, r.bottom() - 1);
    for x in r.x + 1..x2 {
        put(buf, r, x, r.y, "─", st);
        put(buf, r, x, y2, "─", st);
    }
    for y in r.y + 1..y2 {
        put(buf, r, r.x, y, "│", st);
        put(buf, r, x2, y, "│", st);
    }
    put(buf, r, r.x, r.y, "┌", st);
    put(buf, r, x2, r.y, "┐", st);
    put(buf, r, r.x, y2, "└", st);
    put(buf, r, x2, y2, "┘", st);
    if let Some(t) = title {
        put(buf, r, r.x + 2, r.y, &format!(" {t} "), Style::new().fg(pal::MUTED));
    }
}

/// If `area` is smaller than `w`×`h`, draw a centred "make the window bigger" message and return
/// true (the game should then skip its own drawing).
pub fn too_small(buf: &mut Buffer, area: Rect, w: u16, h: u16) -> bool {
    if area.width >= w && area.height >= h {
        return false;
    }
    if area.is_empty() {
        return true;
    }
    let msg = format!("make the window bigger (needs {w}×{h})");
    put_centered(buf, area, area.y + area.height / 2, &msg, Style::new().fg(pal::WARN));
    true
}

/// A `w`×`h` rect centred inside `area` (shrunk to fit if `area` is smaller).
pub fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers_never_panic_on_odd_areas() {
        for (w, h) in [(0, 0), (1, 1), (3, 2), (50, 10)] {
            let area = Rect::new(0, 0, w, h);
            let mut buf = Buffer::empty(area);
            let big = Rect::new(0, 0, 200, 200);
            put(&mut buf, big, 0, 0, "hello world", Style::new());
            put(&mut buf, big, 500, 500, "x", Style::new());
            fill(&mut buf, big, '#', Style::new());
            frame(&mut buf, big, Some("t"));
            put_centered(&mut buf, area, 0, "centre", Style::new());
            too_small(&mut buf, area, 80, 24);
        }
    }

    #[test]
    fn too_small_reports() {
        let a = Rect::new(0, 0, 10, 5);
        let mut b = Buffer::empty(a);
        assert!(too_small(&mut b, a, 20, 5));
        assert!(!too_small(&mut b, a, 10, 5));
    }
}
