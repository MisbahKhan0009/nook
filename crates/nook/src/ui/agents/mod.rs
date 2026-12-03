//! Agents tab (design/Agents.dc.html): graph, timeline and the selected-agent panel,
//! drawn from a view model. No data, no numbers: unknown values show `–`.
#![allow(dead_code)]

mod detail;
mod graph;
mod list;
mod timeline;

#[cfg(test)]
mod tests;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::draw::fill;
use super::headers::{pane_header, vline};
use crate::glyphs;
use crate::theme::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardStatus {
    Running,
    Done,
    Queued,
    Failed,
}

impl CardStatus {
    /// `● running`, `✓ done`, `○ queued`, `✗ failed`.
    pub fn label(self) -> String {
        use glyphs::{Glyph, g};
        match self {
            Self::Running => format!("{} running", g(Glyph::Dot)),
            Self::Done => format!("{} done", g(Glyph::Check)),
            Self::Queued => format!("{} queued", g(Glyph::Circle)),
            Self::Failed => format!("{} failed", g(Glyph::Cross)),
        }
    }

    pub fn color(self) -> Color {
        match self {
            Self::Running => ACCENT,
            Self::Done | Self::Queued => MUTED,
            Self::Failed => DANGER,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Progress {
    /// 0.0..=1.0 from the agent's own todos.
    Ratio(f32),
    /// Indeterminate: the animation frame (a 3-cell window moves with it).
    Sweep(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegKind {
    Read,
    Edit,
    Shell,
    Thinking,
}

impl SegKind {
    pub fn color(self) -> Color {
        match self {
            Self::Read => TEXT_2,
            Self::Edit => ACCENT,
            Self::Shell => WARN,
            Self::Thinking => ACCENT_DIM,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaneRole {
    Main,
    Running,
    Done,
    Queued,
}

#[derive(Clone, Debug)]
pub struct MainView {
    pub status_text: String,
    pub model: String,
    pub elapsed: String,
}

#[derive(Clone, Debug)]
pub struct CardView {
    pub name: String,
    /// `sonnet 5.5 · general`.
    pub model_line: String,
    pub now: String,
    pub status: CardStatus,
    pub progress: Progress,
    pub tokens: Option<u64>,
    pub elapsed: Option<String>,
    /// Nesting under the agent that spawned it.
    pub depth: u8,
    pub selected: bool,
}

#[derive(Clone, Debug)]
pub struct LaneView {
    pub name: String,
    pub color_role: LaneRole,
    /// (start, end, kind) with start/end in 0..=1 of the time axis.
    pub segs: Vec<(f32, f32, SegKind)>,
}

#[derive(Clone, Debug)]
pub struct LogView {
    /// `HH:MM`.
    pub time: String,
    pub tool: String,
    pub cat: SegKind,
    pub arg: String,
    /// Result line under the call: (text, failed).
    pub result: Option<(String, bool)>,
}

#[derive(Clone, Debug)]
pub struct DetailView {
    pub name: String,
    pub status: CardStatus,
    pub model: String,
    pub time: String,
    pub tokens: Option<u64>,
    pub tool_calls: Option<u32>,
    pub task: String,
    pub log: Vec<LogView>,
    pub following: bool,
    /// Message box text.
    pub input: String,
    pub input_focused: bool,
}

#[derive(Clone, Debug)]
pub struct AgentsView {
    pub main: MainView,
    pub cards: Vec<CardView>,
    /// `3 running · 1 done · 1 queued`.
    pub counts_text: String,
    pub lanes: Vec<LaneView>,
    /// Time labels left to right; the last is `now`.
    pub axis: Vec<String>,
    pub detail: Option<DetailView>,
    /// Compact table instead of the graph.
    pub list_mode: bool,
}

/// Bottom-bar hints for the Agents tab.
pub fn agents_hints() -> Vec<(&'static str, &'static str)> {
    vec![
        ("tab", "next agent"),
        ("enter", "full transcript"),
        ("x", "stop agent"),
        ("v", "graph / list"),
        ("esc", "back to claude"),
    ]
}

/// Width of the right-hand detail panel (border column included); 0 hides it.
fn detail_width(w: u16) -> u16 {
    if w < 70 {
        0
    } else if w >= 130 {
        48
    } else {
        (w * 2 / 5).max(30)
    }
}

pub fn agents_screen(buf: &mut Buffer, area: Rect, v: &AgentsView) {
    let area = area.intersection(buf.area);
    if area.width < 4 || area.height < 2 {
        return;
    }
    fill(buf, area, BG_PANE);
    let dw = detail_width(area.width);
    let left = Rect { width: area.width - dw, ..area };

    let title = if v.list_mode { "Agent list" } else { "Agent graph" };
    pane_header(buf, Rect { height: 1, ..left }, title, &v.counts_text, true);
    let body = Rect { y: left.y + 1, height: left.height - 1, ..left };
    if v.list_mode {
        list::draw_list(buf, body, v);
    } else {
        draw_left(buf, body, v);
    }

    if dw > 0 {
        let dr = Rect { x: left.right(), width: dw, ..area };
        vline(buf, dr.x, dr.y, dr.bottom());
        detail::draw_detail(buf, Rect { x: dr.x + 1, width: dr.width - 1, ..dr }, v.detail.as_ref());
    }
}

/// Graph on top, timeline below it; the timeline shrinks or hides on short terminals.
fn draw_left(buf: &mut Buffer, body: Rect, v: &AgentsView) {
    let graph_need = graph::needed_height(v.cards.len(), body.width);
    let avail = body.height;
    let n = v.lanes.len() as u16;
    let (spaced, compact) = (2 + (2 * n).saturating_sub(1), 2 + n);
    let (tl_h, is_spaced) = if n == 0 {
        (0, false)
    } else if graph_need + 1 + spaced <= avail {
        (spaced, true)
    } else if graph_need + 1 + compact <= avail {
        (compact, false)
    } else {
        let room = avail.saturating_sub(graph::MIN_GRAPH_H);
        (compact.min(room), false)
    };
    let tl_h = if tl_h < 3 { 0 } else { tl_h };
    let graph_h = (graph_need + 1).min(avail - tl_h);
    graph::draw_graph(buf, Rect { height: graph_h, ..body }, v);
    if tl_h > 0 {
        let tr = Rect { y: body.y + graph_h, height: tl_h, ..body };
        timeline::draw_timeline(buf, tr, v, is_spaced);
    }
}
