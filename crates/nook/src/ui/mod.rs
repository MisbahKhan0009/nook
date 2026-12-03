//! Visual building blocks drawn straight into a ratatui `Buffer` (no `Frame`),
//! so each one can be tested and snapshotted without a terminal.
#![allow(dead_code)]

pub mod bars;
pub mod chip;
pub mod draw;
pub mod fmt;
pub mod gitinfo;
pub mod headers;
pub mod mcp;
pub mod side_panel;
pub mod snapshot;

#[cfg(test)]
mod tests;

#[allow(unused_imports)]
pub use bars::{BadgeKind, BottomBarModel, TabItem, TopBarModel, bottom_bar, top_bar};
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
