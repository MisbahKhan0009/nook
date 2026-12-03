//! Review tab (design/Review.dc.html), drawn from a view model: changed files and notes on
//! the left, the diff and the commit box on the right.
#![allow(dead_code)]

mod commit;
mod diff;
mod files;

#[cfg(test)]
mod tests;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::boxes::put_in;
use super::draw::{fill, st};
use super::headers::vline;
use crate::glyphs;
use crate::theme::*;

#[derive(Clone, Debug)]
pub struct FileView {
    pub path: String,
    pub reviewed: bool,
    pub added: u32,
    pub removed: u32,
    pub selected: bool,
}

#[derive(Clone, Debug)]
pub struct NoteView {
    /// `FundTable.vue:143`.
    pub loc: String,
    pub text: String,
    pub sent: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffKind {
    Context,
    Add,
    Del,
}

#[derive(Clone, Debug)]
pub enum DiffRow {
    /// `@@ -138,9 +138,24 @@ script setup`.
    HunkHeader(String),
    Line { kind: DiffKind, old_no: Option<u32>, new_no: Option<u32>, text: String },
    /// Side-by-side row: (line number, kind, text) per side.
    Split { left: Option<(u32, DiffKind, String)>, right: Option<(u32, DiffKind, String)> },
    /// A queued or sent note under a line. `who` is `you · queued`.
    Note { text: String, who: String },
}

#[derive(Clone, Debug, Default)]
pub struct CommitView {
    pub text: String,
    pub focused: bool,
    /// Claude is writing a draft.
    pub drafting: bool,
    /// (message, is_error).
    pub status: Option<(String, bool)>,
}

#[derive(Clone, Debug, Default)]
pub struct ReviewView {
    pub files: Vec<FileView>,
    pub reviewed_count: usize,
    pub notes: Vec<NoteView>,
    pub queued_notes: usize,
    /// Path of the selected file, shown in the header.
    pub path_title: String,
    /// (current, total), 1-based.
    pub hunk_pos: Option<(usize, usize)>,
    pub rows: Vec<DiffRow>,
    /// Index of the first visible row.
    pub scroll: usize,
    /// Index of the selected row.
    pub cursor: Option<usize>,
    pub split: bool,
    pub commit: CommitView,
    /// Typing buffer of the note under the cursor row.
    pub note_input: Option<String>,
    /// Question replacing the header hints, e.g. `revert hunk 1? y yes · n no`.
    pub confirm: Option<String>,
    pub ignore_ws: bool,
}

pub const EMPTY: &str = "Nothing to review: no changes since the last commit.";

/// Bottom-bar hints for the Review tab.
pub fn review_hints() -> Vec<(&'static str, &'static str)> {
    let ud = if glyphs::is_ascii() { "up/dn" } else { "↑↓" };
    vec![(ud, "file"), ("u", "unified / split"), ("w", "hide whitespace"), ("esc", "back")]
}

/// Key hints on the right of the diff header.
pub fn review_header_hints() -> &'static [(&'static str, &'static str)] {
    &[("a", "approve file"), ("x", "revert hunk"), ("n", "note"), ("]", "next")]
}

/// Width of the left column, border column included.
fn left_width(w: u16) -> u16 {
    if w >= 120 { 38 } else { (w * 36 / 100).max(16).min(w) }
}

pub fn review_screen(buf: &mut Buffer, area: Rect, v: &ReviewView) {
    let area = area.intersection(buf.area);
    if area.width < 4 || area.height < 2 {
        return;
    }
    fill(buf, area, BG_PANE);
    if v.files.is_empty() {
        put_in(buf, area, area.x + 2, area.y + 1, EMPTY, st(MUTED, BG_PANE));
        return;
    }
    let lw = left_width(area.width);
    let left = Rect { width: lw, ..area };
    files::draw_left(buf, left, v);
    vline(buf, left.right() - 1, area.y, area.bottom());
    if lw < area.width {
        diff::draw_right(buf, Rect { x: area.x + lw, width: area.width - lw, ..area }, v);
    }
}
