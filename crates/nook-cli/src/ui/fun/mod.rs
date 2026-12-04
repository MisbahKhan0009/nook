//! Fun tab (design/Fun.dc.html): game list on the left, the board in the middle (drawn by the
//! caller into the `Rect` `fun_screen` returns), "this game" and the music box on the right.
//! Everything is drawn from plain view structs; nothing here knows about games or audio.
#![allow(dead_code)]

mod list;
mod side;

#[cfg(test)]
mod tests;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::glyphs;
use crate::theme::*;
use crate::ui::boxes::{hrule, put_to};
use crate::ui::draw::{fill, st, width};
use crate::ui::headers::vline;

pub const SAVES_NOTE: &str = "saves in ~/.nook/games/";
/// Shown in the board header while `confirm_new` is set.
pub const CONFIRM_TEXT: &str = "new game replaces the save · y to confirm";

/// The half-filled circle of the "saved" marker, with an ASCII stand-in.
pub(crate) fn half() -> &'static str {
    if glyphs::is_ascii() { "o" } else { "◐" }
}

fn note_mark() -> &'static str {
    if glyphs::is_ascii() { "~" } else { "♪" }
}

#[derive(Clone, Debug, Default)]
pub struct GameRow {
    pub name: String,
    /// `◐ move 22`, `best 41.2k`, `9 W`; empty shows `–`.
    pub save: String,
}

#[derive(Clone, Debug, Default)]
pub struct GroupView {
    /// `ARCADE`, `BOARD`, `PUZZLE`.
    pub name: String,
    pub items: Vec<GameRow>,
}

/// One line of the "this game" box: a muted key and coloured value pieces.
#[derive(Clone, Debug, Default)]
pub struct Fact {
    pub key: String,
    pub value: Vec<(String, Color)>,
}

impl Fact {
    pub fn plain(key: &str, value: &str) -> Self {
        Fact { key: key.into(), value: vec![(value.into(), TEXT)] }
    }
}

/// The music box, from plain data (the app fills it from the music module).
#[derive(Clone, Debug, Default)]
pub struct MusicBoxView {
    /// Right side of the box header: `spotify`, `local folder`.
    pub app_label: String,
    /// Visualizer levels, 0..=7; empty draws nothing.
    pub levels: Vec<u8>,
    pub title: String,
    /// `via Windows media controls`, or the folder.
    pub subtitle: String,
    /// (position, length) in milliseconds.
    pub position: Option<(u64, u64)>,
    pub playing: bool,
    /// `switch to local folder · D:\Music`, drawn after a `m` key.
    pub switch_hint: String,
    /// `nothing playing`: replaces the title; the bar and controls are not drawn.
    pub empty_text: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct FunView {
    pub groups: Vec<GroupView>,
    /// Flat index over all items of all groups.
    pub selected: usize,
    /// `Ludo`.
    pub name: String,
    /// `you vs 3 bots`.
    pub mode: String,
    /// Bot level (`normal`); empty when the game has no bots.
    pub level: String,
    /// `move 41`; `None` before the first autosave.
    pub autosaved: Option<String>,
    pub paused: bool,
    pub confirm_new: bool,
    /// `Tue 22:10`.
    pub started: String,
    /// `38 min`.
    pub played: String,
    /// The game's own fact lines (`home`, `captured`, ...).
    pub facts: Vec<Fact>,
    /// `7 W · 5 L`.
    pub record: String,
    /// The game's own bottom-bar hints (`space` roll).
    pub game_hints: Vec<(String, String)>,
    pub music: MusicBoxView,
}

impl FunView {
    pub fn game_count(&self) -> usize {
        self.groups.iter().map(|g| g.items.len()).sum()
    }

    fn music_title(&self) -> Option<&str> {
        if self.music.empty_text.is_none() && !self.music.title.is_empty() { Some(&self.music.title) } else { None }
    }
}

/// Bottom-bar hints: the game's own, then the tab's.
pub fn fun_hints(v: &FunView) -> Vec<(&str, &str)> {
    if v.confirm_new {
        return vec![("y", "confirm new game"), ("esc", "cancel")];
    }
    let mut out: Vec<(&str, &str)> = v.game_hints.iter().map(|(k, t)| (k.as_str(), t.as_str())).collect();
    out.push((if glyphs::is_ascii() { "up/down" } else { "↑↓" }, "games"));
    out.push(("p", "pause"));
    out.push(("esc", "back to work"));
    out
}

/// Top-bar note: the playing title when there is one, then where saves go.
pub fn fun_header_right(v: &FunView) -> String {
    match v.music_title() {
        Some(t) => format!("{} {t} · {SAVES_NOTE}", note_mark()),
        None => SAVES_NOTE.to_string(),
    }
}

fn list_width(w: u16) -> u16 {
    match w {
        140.. => 38,
        100..140 => 32,
        60..100 => 24,
        _ => 0,
    }
}

fn side_width(w: u16) -> u16 {
    match w {
        160.. => 42,
        120..160 => 34,
        _ => 0,
    }
}

/// Draw the tab body. Returns the board rectangle for `game.draw` (empty when it does not fit).
pub fn fun_screen(buf: &mut Buffer, area: Rect, v: &FunView) -> Rect {
    let area = area.intersection(buf.area);
    if area.width < 4 || area.height < 2 {
        return Rect::default();
    }
    fill(buf, area, BG_PANE);
    let (lw, rw) = (list_width(area.width), side_width(area.width));
    if lw > 0 {
        let r = Rect { width: lw, ..area };
        vline(buf, r.right() - 1, r.y, r.bottom());
        list::draw_list(buf, r, v);
    }
    if rw > 0 {
        let r = Rect { x: area.right() - rw, width: rw, ..area };
        vline(buf, r.x, r.y, r.bottom());
        side::draw_side(buf, r, v);
    }
    let centre = Rect { x: area.x + lw, width: area.width - lw - rw, ..area };
    draw_centre(buf, centre, v, rw == 0)
}

fn draw_centre(buf: &mut Buffer, area: Rect, v: &FunView, show_music: bool) -> Rect {
    if area.width < 4 || area.height < 3 {
        return Rect::default();
    }
    let (y, end) = (area.y, area.right());
    let title = if v.mode.is_empty() { v.name.clone() } else { format!("{} · {}", v.name, v.mode) };
    let after = put_to(buf, area, area.x + 2, y, &title.to_uppercase(), st(ACCENT, BG_PANE), end);
    let fits = |s: &str| {
        let w = width(s);
        w > 0 && end >= w + 2 && end - w - 2 > after + 1
    };
    if v.confirm_new {
        if fits(CONFIRM_TEXT) {
            put_to(buf, area, end - width(CONFIRM_TEXT) - 2, y, CONFIRM_TEXT, st(WARN, BG_PANE), end);
        }
    } else {
        // Longest form that fits: with the music title, the plain status, then just "paused".
        let forms = [status_text(v, show_music), status_text(v, false), if v.paused { "paused".into() } else { String::new() }];
        if let Some(s) = forms.iter().find(|s| fits(s)) {
            put_to(buf, area, end - width(s) - 2, y, s, st(MUTED, BG_PANE), end);
        }
    }
    hrule(buf, area, area.x, end, y + 1);
    // One cell of air around the board.
    let board = Rect { x: area.x + 1, y: y + 3, width: area.width.saturating_sub(2), height: area.height.saturating_sub(4) };
    if board.width < 2 || board.height < 1 { Rect::default() } else { board }
}

/// `bots: normal · autosaved move 41`, or `paused`; with the music title in front when asked.
fn status_text(v: &FunView, with_music: bool) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(t) = v.music_title().filter(|_| with_music) {
        parts.push(format!("{} {t}", note_mark()));
    }
    if v.paused {
        parts.push("paused".into());
    } else {
        if !v.level.is_empty() {
            parts.push(format!("bots: {}", v.level));
        }
        if let Some(a) = &v.autosaved {
            parts.push(format!("autosaved {a}"));
        }
    }
    parts.join(" · ")
}
