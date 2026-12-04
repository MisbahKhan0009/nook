//! Screen layout: which panels show at a given terminal size, and where.

use ratatui::layout::Rect;

pub const EXPLORER_W: u16 = 34;
pub const SIDE_W: u16 = 40;
/// Explorer hides below this width, the side panel below `MIN_SIDE`.
pub const MIN_EXPLORER: u16 = 100;
pub const MIN_SIDE: u16 = 150;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Layout {
    pub top: Rect,
    pub bottom: Rect,
    /// Includes the explorer's own right border column.
    pub explorer: Option<Rect>,
    /// The whole center column (header + content).
    pub center: Rect,
    pub header: Rect,
    /// Where the tab's body (the PTY) is drawn: one column of left padding, under the header.
    pub content: Rect,
    /// Includes the side panel's own left border column.
    pub side: Option<Rect>,
}

impl Layout {
    /// Terminal width this layout was computed for.
    pub fn width(&self) -> u16 {
        self.top.width
    }
}

pub fn compute(cols: u16, rows: u16, show_explorer: bool, show_side: bool) -> Layout {
    let top = Rect { x: 0, y: 0, width: cols, height: rows.min(1) };
    let bottom = Rect { x: 0, y: rows.saturating_sub(1), width: cols, height: rows.saturating_sub(1).min(1) };
    let body_y = 1.min(rows);
    let body_h = rows.saturating_sub(2);
    let ex_w = if show_explorer && cols >= MIN_EXPLORER { EXPLORER_W } else { 0 };
    let side_w = if show_side && cols >= MIN_SIDE { SIDE_W } else { 0 };
    let center_w = cols.saturating_sub(ex_w + side_w);
    let explorer = (ex_w > 0).then_some(Rect { x: 0, y: body_y, width: ex_w, height: body_h });
    let side = (side_w > 0).then_some(Rect { x: cols - side_w, y: body_y, width: side_w, height: body_h });
    let center = Rect { x: ex_w, y: body_y, width: center_w, height: body_h };
    let header = Rect { height: center.height.min(1), ..center };
    let content = Rect {
        x: center.x + 1.min(center.width),
        y: center.y + 1.min(center.height),
        width: center.width.saturating_sub(1),
        height: center.height.saturating_sub(1),
    };
    Layout { top, bottom, explorer, center, header, content, side }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_184x45() {
        let l = compute(184, 45, true, true);
        assert_eq!(l.explorer.unwrap().width, 34);
        assert_eq!(l.side.unwrap(), Rect { x: 144, y: 1, width: 40, height: 43 });
        assert_eq!(l.center, Rect { x: 34, y: 1, width: 110, height: 43 });
        assert_eq!(l.content, Rect { x: 35, y: 2, width: 109, height: 42 });
        assert_eq!(l.bottom, Rect { x: 0, y: 44, width: 184, height: 1 });
    }

    #[test]
    fn narrower_sizes_drop_panels() {
        let l = compute(120, 34, true, true);
        assert!(l.explorer.is_some() && l.side.is_none());
        assert_eq!(l.center.width, 86);
        let l = compute(99, 30, true, true);
        assert!(l.explorer.is_none() && l.side.is_none());
        assert_eq!(l.center, Rect { x: 0, y: 1, width: 99, height: 28 });
        let l = compute(149, 40, true, true);
        assert!(l.explorer.is_some() && l.side.is_none());
        assert_eq!(l.center.width, 115);
        let l = compute(150, 40, true, true);
        assert!(l.side.is_some());
    }

    #[test]
    fn toggles_hide_panels() {
        let l = compute(184, 45, false, false);
        assert!(l.explorer.is_none() && l.side.is_none());
        assert_eq!(l.center.width, 184);
    }

    #[test]
    fn tiny_sizes_do_not_panic() {
        for (c, r) in [(0, 0), (1, 1), (5, 2), (3, 3)] {
            let _ = compute(c, r, true, true);
        }
    }
}
