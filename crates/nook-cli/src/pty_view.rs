//! The ratatui side of a `PtyPane`: drawing its screen and placing the cursor.

use nook_core::pty::PtyPane;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::Widget;
use tui_term::widget::{Cursor, PseudoTerminal};

pub trait PtyView {
    /// Draw the screen into `area`. The widget's own cursor is hidden: the app places the
    /// real one using [`cursor`](Self::cursor).
    fn render(&self, area: Rect, buf: &mut Buffer);

    /// Absolute cursor position inside `area`, when the program shows its cursor and we
    /// are not scrolled back.
    fn cursor(&self, area: Rect) -> Option<(u16, u16)>;
}

impl PtyView for PtyPane {
    fn render(&self, area: Rect, buf: &mut Buffer) {
        self.with_screen(|s| PseudoTerminal::new(s).cursor(Cursor::default().visibility(false)).render(area, buf));
    }

    fn cursor(&self, area: Rect) -> Option<(u16, u16)> {
        self.with_screen(|s| {
            if s.hide_cursor() || s.scrollback() != 0 {
                return None;
            }
            let (row, col) = s.cursor_position();
            (col < area.width && row < area.height).then(|| (area.x + col, area.y + row))
        })
    }
}
