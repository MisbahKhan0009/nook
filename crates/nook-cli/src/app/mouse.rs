//! Mouse routing by position: top-bar tabs, explorer, and the center pane.

use ratatui::layout::Position;

use super::App;
use super::keys::Focus;
use super::tabs::Tab;
use crate::input::{MouseButton, MouseEvent, MouseKind};
use crate::pty::PtyMouse;

/// Rows per wheel notch in the explorer.
const WHEEL_ROWS: i32 = 3;

fn button(b: MouseButton) -> u8 {
    match b {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
    }
}

impl App {
    pub(super) fn on_mouse(&mut self, ev: MouseEvent) {
        let pos = Position { x: ev.col, y: ev.row };
        let press = matches!(ev.kind, MouseKind::Press(_));

        // Toasts sit over everything and the notify item sits in the bottom bar.
        if ev.kind == MouseKind::Press(MouseButton::Left) && self.notify_click(pos) {
            return;
        }

        if ev.row == 0 {
            if ev.kind == MouseKind::Press(MouseButton::Left) {
                if let Some(&(_, i)) = self.tab_hits.iter().find(|(r, _)| r.contains(pos)) {
                    self.go_tab(Tab::from_index(i));
                }
            }
            return;
        }

        if let Some(r) = self.layout.explorer.filter(|r| r.contains(pos)) {
            match ev.kind {
                MouseKind::Press(MouseButton::Left) => {
                    self.focus = Focus::Explorer;
                    // Row 0 is the header and the last row the footer; the list sits between.
                    let list_h = r.height.saturating_sub(2);
                    if ev.row > r.y && ev.row - r.y <= list_h {
                        if let Some(path) = self.explorer.click(usize::from(ev.row - r.y - 1)) {
                            self.open_file(&path);
                        }
                    }
                }
                MouseKind::WheelUp => self.explorer.scroll(-WHEEL_ROWS),
                MouseKind::WheelDown => self.explorer.scroll(WHEEL_ROWS),
                _ => {}
            }
            return;
        }

        if !self.layout.center.contains(pos) {
            return;
        }
        if press {
            self.focus = Focus::Pane;
        }
        if self.tab == Tab::Review {
            match ev.kind {
                MouseKind::WheelUp => self.review_wheel(true),
                MouseKind::WheelDown => self.review_wheel(false),
                _ => {}
            }
            return;
        }
        if self.tab == Tab::Bg {
            match ev.kind {
                MouseKind::WheelUp => self.bg_wheel(true),
                MouseKind::WheelDown => self.bg_wheel(false),
                _ => {}
            }
            return;
        }
        let content = self.layout.content;
        if !content.contains(pos) || !self.pty_running() {
            return;
        }
        let (col, row) = (ev.col - content.x, ev.row - content.y);
        let Some(pane) = self.pane_mut() else { return };
        let kind = match ev.kind {
            MouseKind::Press(b) => PtyMouse::Press(button(b)),
            MouseKind::Release(b) => PtyMouse::Release(button(b)),
            MouseKind::Drag(b) => PtyMouse::Drag(button(b)),
            MouseKind::Move => PtyMouse::Move,
            MouseKind::WheelUp => return pane.wheel(true, col, row),
            MouseKind::WheelDown => return pane.wheel(false, col, row),
        };
        if pane.wants_mouse() {
            pane.send_mouse(kind, col, row, ev.mods.shift, ev.mods.alt, ev.mods.ctrl);
        }
    }
}
