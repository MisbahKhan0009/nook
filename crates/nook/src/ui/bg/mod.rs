//! Background tab (design/Background.dc.html) and the peek overlay, drawn from a view model.
#![allow(dead_code)]

mod list;
mod output;
mod peek;

#[cfg(test)]
mod tests;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::draw::fill;
use super::headers::vline;
use crate::glyphs::{self, Glyph, g};
use crate::theme::*;

pub use peek::peek_overlay;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcState {
    Running,
    Ok,
    Failed,
    Stopped,
}

impl ProcState {
    pub fn color(self) -> Color {
        match self {
            Self::Running => ACCENT,
            Self::Ok | Self::Stopped => MUTED,
            Self::Failed => DANGER,
        }
    }

    /// `●`, `✓`, `✗`, `■`.
    pub fn icon(self) -> &'static str {
        match self {
            Self::Running => g(Glyph::Dot),
            Self::Ok => g(Glyph::Check),
            Self::Failed => g(Glyph::Cross),
            Self::Stopped => g(Glyph::Square),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ProcView {
    pub icon_state: ProcState,
    pub cmd: String,
    /// `running`, `exit 0`, `exit 1`, `stopped`.
    pub state_text: String,
    /// `main · 20:01`.
    pub by: String,
    /// `12:41 · :3000`.
    pub meta: String,
    pub selected: bool,
}

#[derive(Clone, Debug)]
pub struct OutputView {
    /// The command.
    pub title: String,
    /// `pid 18244 · 12:41 · port 3000`.
    pub info: String,
    /// (`HH:MM:SS`, text, is_stderr).
    pub lines: Vec<(String, String, bool)>,
    /// Index of the first visible line when not following.
    pub scroll: usize,
    pub following: bool,
    pub running: bool,
    pub search: Option<String>,
    /// Typing buffer while attached to the process.
    pub attach: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct BgView {
    pub procs: Vec<ProcView>,
    pub output: Option<OutputView>,
    pub confirm_kill: bool,
}

/// Bottom-bar hints for the Bg tab.
pub fn bg_hints() -> Vec<(&'static str, &'static str)> {
    let ud = if glyphs::is_ascii() { "up/dn" } else { "↑↓" };
    vec![
        (ud, "pick"),
        ("/", "search output"),
        ("alt+`", "peek from any tab"),
        ("esc", "back"),
    ]
}

/// Width of the left list column (border column included).
fn left_width(w: u16) -> u16 {
    if w >= 130 { 67 } else { (w * 45 / 100).max(20).min(w) }
}

pub fn bg_screen(buf: &mut Buffer, area: Rect, v: &BgView) {
    let area = area.intersection(buf.area);
    if area.width < 4 || area.height < 2 {
        return;
    }
    fill(buf, area, BG_PANE);
    let lw = left_width(area.width);
    let left = Rect { width: lw, ..area };
    list::draw_list(buf, left, &v.procs);
    vline(buf, left.right() - 1, area.y, area.bottom());
    if lw < area.width {
        let right = Rect { x: area.x + lw, width: area.width - lw, ..area };
        output::draw_output(buf, right, v);
    }
}
