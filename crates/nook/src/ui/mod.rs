//! Visual building blocks drawn straight into a ratatui `Buffer` (no `Frame`),
//! so each one can be tested and snapshotted without a terminal.
#![allow(dead_code)]

pub mod agents;
pub mod bars;
pub mod bg;
pub mod boxes;
pub mod chip;
pub mod draw;
pub mod fmt;
pub mod glyph_ext;
pub mod gitinfo;
pub mod headers;
pub mod mcp;
pub mod review;
pub mod side_panel;
pub mod snapshot;
pub mod toast;

#[cfg(test)]
mod tests;

#[allow(unused_imports)]
pub use bars::{BadgeKind, BottomBarModel, TabItem, TopBarModel, bottom_bar, bottom_bar_hits, top_bar, top_bar_spans};
#[allow(unused_imports)]
pub use headers::{pane_header, section_header, vline};
#[allow(unused_imports)]
pub use chip::{chip_width, draw_chip};
#[allow(unused_imports)]
pub use side_panel::{
    BurnView, ContextView, GitFileView, GitView, LimitView, McpView, SidePanelModel, TodoStatus, TodoView, side_panel,
};
#[allow(unused_imports)]
pub use snapshot::buffer_to_html;

#[cfg(test)]
/// The ASCII switch in `glyphs` is process-global: tests that render hold this lock.
pub static ASCII_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[allow(unused_imports)]
pub use agents::{AgentsView, CardStatus, CardView, DetailView, LaneRole, LaneView, LogView, MainView, Progress, SegKind, agents_hints, agents_screen};
#[allow(unused_imports)]
pub use bg::{BgView, OutputView, ProcState, ProcView, bg_hints, bg_screen, peek_overlay};
#[allow(unused_imports)]
pub use review::{CommitView, DiffKind, DiffRow, FileView, NoteView, ReviewView, review_header_hints, review_hints, review_screen};
#[allow(unused_imports)]
pub use toast::{ToastKind, ToastView, toasts};
