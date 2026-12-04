//! Repos screen (design/Repos.dc.html): owners, searchable repo table, the selected repo
//! with its action, and the new-repository form.
#![allow(dead_code)]

mod list;
mod owners;
mod right;

#[cfg(test)]
mod tests;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::glyphs;
use crate::theme::*;
use crate::ui::draw::fill;
use crate::ui::headers::vline;

/// Shown at the right end of the bottom bar.
pub const RIGHT_NOTE: &str = "✓ = already on this PC, enter opens it";

pub const FIELD_OWNER: usize = 0;
pub const FIELD_NAME: usize = 1;
pub const FIELD_ABOUT: usize = 2;
pub const FIELD_VISIBILITY: usize = 3;
pub const FIELD_START_WITH: usize = 4;
pub const FIELD_LICENSE: usize = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReposFocus {
    Owners,
    #[default]
    List,
    Form,
}

/// Color of the status line in the selected panel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Accent,
    Warn,
    Danger,
    Muted,
}

impl Tone {
    pub fn color(self) -> Color {
        match self {
            Self::Accent => ACCENT,
            Self::Warn => WARN,
            Self::Danger => DANGER,
            Self::Muted => MUTED,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct RepoRow {
    pub name: String,
    pub desc: String,
    pub lang: String,
    pub private: bool,
    pub updated: String,
    /// Already on this PC: shown with a `✓`.
    pub local: bool,
    pub selected: bool,
}

#[derive(Clone, Debug, Default)]
pub struct SelectedView {
    /// `MisbahKhan0009/Fund-Hub`.
    pub full_name: String,
    pub branch: String,
    /// `D:\projects\Fund-Hub`.
    pub clone_to: String,
    /// `not cloned yet` / `on this PC`.
    pub status: (String, Tone),
    /// `clone and open in nook` or `open in nook`.
    pub action_label: String,
}

#[derive(Clone, Debug, Default)]
pub struct FormView {
    pub owner: String,
    pub name: String,
    pub about: String,
    pub private: bool,
    pub readme: bool,
    pub gitignore: Option<String>,
    pub license: Option<String>,
    /// Focused field (`FIELD_*`); only drawn when the focus is on the form.
    pub field: usize,
    pub error: Option<String>,
    /// `Creates it on GitHub, clones to D:\projects\nook-themes and starts Claude Code there.`
    pub note: String,
}

#[derive(Clone, Debug, Default)]
pub struct ReposView {
    /// (login or org, repo count, selected).
    pub owners: Vec<(String, usize, bool)>,
    pub search: String,
    /// `64 · recently updated first`.
    pub count_text: String,
    pub rows: Vec<RepoRow>,
    pub focus: ReposFocus,
    pub selected: Option<SelectedView>,
    pub form: FormView,
    /// Live clone / create status line.
    pub progress: Option<String>,
    /// The repo list is being fetched.
    pub loading: bool,
    /// The last fetch failed (shown under the table).
    pub error: Option<String>,
}

/// Bottom-bar hints for the repos screen.
pub fn repos_hints() -> Vec<(&'static str, &'static str)> {
    let ud = if glyphs::is_ascii() { "up/dn" } else { "↑↓" };
    vec![(ud, "pick"), ("tab", "owner"), ("enter", "clone & open"), ("^N", "new repo"), ("esc", "back")]
}

/// (left, right) column widths, borders included, for a body `w` cells wide.
fn column_widths(w: u16) -> (u16, u16) {
    match w {
        150.. => (33, 48),
        110..150 => (26, 40),
        96..110 => (22, 36),
        _ => (0, 0),
    }
}

pub fn repos_screen(buf: &mut Buffer, area: Rect, v: &ReposView) {
    let area = area.intersection(buf.area);
    if area.width < 4 || area.height < 2 {
        return;
    }
    fill(buf, area, BG_PANE);
    let (lw, rw) = column_widths(area.width);
    if lw > 0 {
        owners::draw_owners(buf, Rect { width: lw, ..area }, v);
        vline(buf, area.x + lw - 1, area.y, area.bottom());
    }
    if rw > 0 {
        let r = Rect { x: area.right() - rw, width: rw, ..area };
        vline(buf, r.x, area.y, area.bottom());
        right::draw_right(buf, r, v);
    }
    let mid = Rect { x: area.x + lw, width: area.width - lw - rw, ..area };
    list::draw_list(buf, mid, v);
}
