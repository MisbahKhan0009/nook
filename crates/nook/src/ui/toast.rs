//! In-app toasts (design/Notify.dc.html), stacked at the top right of an area.
#![allow(dead_code)]

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::boxes::{boxed, put_in, put_right, put_to, wrap};
use super::draw::{bold, st, truncate, width};
use crate::glyphs::{Glyph, g};
use crate::theme::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    /// Claude finished (accent edge).
    Finished,
    /// Claude needs approval (amber edge).
    Approval,
}

#[derive(Clone, Debug)]
pub struct ToastView {
    pub kind: ToastKind,
    pub project: String,
    pub title: String,
    pub body: String,
    /// `now`, `2m`.
    pub age: String,
}

/// Box width: the design's 420 px is about 45 cells.
const WIDTH: u16 = 45;
/// Narrowest box worth drawing.
const MIN_WIDTH: u16 = 20;

/// Body rows (at most 2, the last cut with `…`).
fn body_lines(t: &ToastView, w: u16) -> Vec<String> {
    let mut lines = wrap(&t.body, w);
    if lines.len() > 2 {
        let rest = lines.split_off(1).join(" ");
        lines.push(truncate(&rest, w));
    }
    lines
}

/// Draw the toasts newest-first from the top right of `area`, one blank row between them.
/// A toast that does not fully fit is left out; nothing is drawn outside `area`.
/// Returns the rect of every toast drawn (for click handling).
pub fn toasts(buf: &mut Buffer, area: Rect, list: &[ToastView]) -> Vec<Rect> {
    let area = area.intersection(buf.area);
    let mut hits = Vec::new();
    if area.width < MIN_WIDTH + 2 || area.height < 6 {
        return hits;
    }
    let w = WIDTH.min(area.width - 2);
    let x = area.right() - w - 1;
    let mut y = area.y;
    for t in list {
        let body = body_lines(t, w - 5);
        // Border, blank row, header, title, body, blank row, border.
        let h = 2 + 2 + 2 + body.len() as u16;
        if y + h > area.bottom() {
            break;
        }
        let r = Rect { x, y, width: w, height: h };
        draw_one(buf, area, r, t, &body);
        hits.push(r);
        y += h + 1;
    }
    hits
}

fn draw_one(buf: &mut Buffer, clip: Rect, r: Rect, t: &ToastView, body: &[String]) {
    if !boxed(buf, clip, r, SELECT, BG_PANE, false) {
        return;
    }
    let edge = match t.kind {
        ToastKind::Finished => ACCENT,
        ToastKind::Approval => WARN,
    };
    // The design's thick left border.
    for y in r.y..r.bottom() {
        put_in(buf, clip, r.x, y, g(Glyph::BarLeft), st(edge, BG_PANE));
    }
    let (x, end) = (r.x + 3, r.right() - 2);
    let y = r.y + 2;
    let age_w = width(&t.age);
    let head_end = end.saturating_sub(age_w + 2);
    let mut cx = put_to(buf, clip, x, y, g(Glyph::Diamond), st(edge, BG_PANE), end);
    let head = truncate(&format!(" nook · {}", t.project), head_end.saturating_sub(cx));
    cx = put_to(buf, clip, cx, y, &head, st(MUTED, BG_PANE), head_end);
    if end > cx + age_w {
        put_right(buf, clip, end, y, &t.age, st(MUTED, BG_PANE));
    }
    let tw = end.saturating_sub(x);
    put_to(buf, clip, x, y + 1, &truncate(&t.title, tw), bold(st(TEXT, BG_PANE)), end);
    for (i, l) in body.iter().enumerate() {
        put_to(buf, clip, x, y + 2 + i as u16, l, st(TEXT_2, BG_PANE), end);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs;
    use crate::ui::ASCII_LOCK;

    fn t(kind: ToastKind, project: &str, title: &str, body: &str, age: &str) -> ToastView {
        ToastView { kind, project: project.into(), title: title.into(), body: body.into(), age: age.into() }
    }

    fn two() -> Vec<ToastView> {
        vec![
            t(ToastKind::Finished, "fund-hub", "Claude finished", "Deadline filter added, 12 tests pass. 4 files to review.", "now"),
            t(ToastKind::Approval, "Big-Brain", "Claude needs approval", "Run: npx prisma migrate dev · click to open", "2m"),
        ]
    }

    fn row(b: &Buffer, y: u16) -> String {
        (0..b.area.width).map(|x| b[(x, y)].symbol()).collect()
    }

    fn all(b: &Buffer) -> String {
        (0..b.area.height).map(|y| row(b, y)).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn two_toasts_stack_top_right_like_the_design() {
        let _l = ASCII_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        glyphs::set_ascii(false);
        let area = Rect::new(0, 0, 100, 30);
        let mut b = Buffer::empty(area);
        let hits = toasts(&mut b, area, &two());
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0], Rect { x: 54, y: 0, width: 45, height: 8 });
        assert_eq!(hits[1].y, 9, "one blank row between toasts");
        let a = all(&b);
        for s in ["nook · fund-hub", "Claude finished", "Deadline filter added", "nook · Big-Brain", "Claude needs approval"] {
            assert!(a.contains(s), "missing {s:?}\n{a}");
        }
        // Edges: ACCENT for finished, WARN for approval; the body is TEXT_2.
        assert_eq!(b[(54, 2)].symbol(), "▌");
        assert_eq!(b[(54, 2)].fg, ACCENT);
        assert_eq!(b[(hits[1].x, hits[1].y + 2)].fg, WARN);
        assert_eq!(b[(57, 2)].symbol(), "◆");
        assert_eq!(b[(59, 2)].fg, MUTED);
        assert_eq!(b[(57, 4)].fg, TEXT_2);
        assert_eq!(b[(57, 3)].fg, TEXT);
        // Age at the right inside the box; the box border is SELECT.
        assert!(row(&b, 2).contains("now"));
        assert_eq!(b[(98, 3)].symbol(), "│");
        assert_eq!(b[(98, 3)].fg, SELECT);
        // Nothing left of the toasts.
        assert!((0..54).all(|x| b[(x, 2)].symbol() == " "));
    }

    #[test]
    fn body_is_two_rows_at_most_and_empty_body_is_shorter() {
        let area = Rect::new(0, 0, 100, 30);
        let mut b = Buffer::empty(area);
        let long = t(ToastKind::Finished, "p", "Title", &"word ".repeat(60), "now");
        assert_eq!(toasts(&mut b, area, &[long])[0].height, 8);
        assert!(all(&b).contains('…'));
        let mut b = Buffer::empty(area);
        let none = t(ToastKind::Approval, "p", "Title", "", "now");
        assert_eq!(toasts(&mut b, area, &[none])[0].height, 6);
    }

    #[test]
    fn clips_to_the_area_and_drops_toasts_that_do_not_fit() {
        let area = Rect::new(20, 3, 80, 12);
        let mut b = Buffer::empty(Rect::new(0, 0, 120, 30));
        let hits = toasts(&mut b, area, &two());
        assert_eq!(hits.len(), 1, "the second toast does not fit under the first");
        for r in &hits {
            assert!(r.x >= area.x && r.right() <= area.right() && r.y >= area.y && r.bottom() <= area.bottom());
        }
        // Cells outside the area stay blank.
        for y in 0..30 {
            for x in 0..120 {
                let inside = x >= area.x && x < area.right() && y >= area.y && y < area.bottom();
                if !inside {
                    assert_eq!(b[(x, y)].symbol(), " ", "({x},{y})");
                }
            }
        }
    }

    #[test]
    fn narrow_area_shrinks_and_tiny_areas_draw_nothing() {
        let _l = ASCII_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        glyphs::set_ascii(false);
        let area = Rect::new(0, 0, 30, 20);
        let mut b = Buffer::empty(area);
        let hits = toasts(&mut b, area, &two());
        assert_eq!(hits[0].width, 28);
        for w in 0..40u16 {
            for h in 0..12u16 {
                let a = Rect::new(0, 0, w, h);
                let mut b = Buffer::empty(a);
                toasts(&mut b, a, &two());
            }
        }
        let mut b = Buffer::empty(Rect::new(0, 0, 10, 4));
        assert!(toasts(&mut b, Rect::new(0, 0, 10, 4), &two()).is_empty());
        assert!(toasts(&mut b, Rect::new(0, 0, 10, 4), &[]).is_empty());
    }

    #[test]
    fn ascii_fallback() {
        let _l = ASCII_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        glyphs::set_ascii(true);
        let area = Rect::new(0, 0, 100, 30);
        let mut b = Buffer::empty(area);
        toasts(&mut b, area, &two());
        glyphs::set_ascii(false);
        // The middle dot is the design's own separator text, not a glyph from `glyphs`.
        let bad: Vec<char> = all(&b).chars().filter(|c| !c.is_ascii() && *c != '·').collect();
        assert!(bad.is_empty(), "non-ascii: {bad:?}");
        assert_eq!(b[(54, 2)].symbol(), "|");
    }
}
