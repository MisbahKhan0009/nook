//! What the Fun tab shows: the `FunView` built from `FunUi`, the music box from a `NowPlaying`,
//! the bottom-bar hints and the drawing of the tab (the board is drawn by the game).

use chrono::TimeZone;
use ratatui::buffer::Buffer;

use super::App;
use super::tabs::Tab;
use super::fun_model::{FunFocus, FunUi, group_name, group_of};
use super::fun_store::Record;
use crate::glyphs;
use crate::music::{NowPlaying, Source};
use crate::theme::*;
use crate::ui::draw::{put, st, truncate, width};
use crate::ui::{Fact, FunView, GameRow, GroupView, MusicBoxView, fun_header_right, fun_screen};

/// `41.2k`, `1.3M`; plain below 1000.
pub fn short(n: u64) -> String {
    match n {
        0..1000 => n.to_string(),
        1000..1_000_000 => format!("{:.1}k", n as f64 / 1000.0),
        _ => format!("{:.1}M", n as f64 / 1_000_000.0),
    }
}

/// `Tue 22:10` in local time.
pub fn started_text(ms: i64) -> String {
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map_or_else(String::new, |d| d.format("%a %H:%M").to_string())
}

/// `38 min`, `1 h 05 min`, `< 1 min`.
pub fn played_text(ms: u64) -> String {
    let min = ms / 60_000;
    match min {
        0 => "< 1 min".into(),
        1..60 => format!("{min} min"),
        _ => format!("{} h {:02} min", min / 60, min % 60),
    }
}

/// `7 W · 5 L`, `best 41.2k`, or both; empty without any.
pub fn record_text(r: &Record) -> String {
    let mut parts: Vec<String> = Vec::new();
    if r.won + r.lost + r.draw > 0 {
        parts.push(format!("{} W", r.won));
        parts.push(format!("{} L", r.lost));
        if r.draw > 0 {
            parts.push(format!("{} D", r.draw));
        }
    }
    if r.best > 0 {
        parts.push(format!("best {}", short(r.best)));
    }
    parts.join(" · ")
}

/// The music box from a snapshot.
pub fn music_box(np: &NowPlaying) -> MusicBoxView {
    let via = "via Windows media controls";
    let subtitle = match (np.source, np.artist.is_empty()) {
        (_, false) => np.artist.clone(),
        (Source::Session, true) => via.to_string(),
        (Source::Local, true) => np.folder.clone().unwrap_or_default(),
    };
    let switch_hint = match (np.source, &np.folder) {
        (Source::Session, Some(d)) => format!("switch to local folder · {d}"),
        (Source::Session, None) => "switch to local folder".into(),
        (Source::Local, _) => "switch to media session".into(),
    };
    let empty_text = np.message.clone().or_else(|| (np.title.is_empty() && !np.playing).then(|| "nothing playing".into()));
    MusicBoxView {
        app_label: np.app_label.clone(),
        levels: np.levels.clone(),
        title: np.title.clone(),
        subtitle,
        position: np.position_ms.zip(np.duration_ms),
        playing: np.playing,
        switch_hint,
        empty_text,
    }
}

impl FunUi {
    /// `♪ <title>` text for the bottom bar, only while something plays.
    pub fn music_title(&self) -> Option<String> {
        (self.np.playing && !self.np.title.is_empty()).then(|| self.np.title.clone())
    }

    fn groups(&self) -> Vec<GroupView> {
        let active_id = self.active.as_ref().map(|_| self.meta().id);
        let mut groups: Vec<GroupView> = Vec::new();
        for &i in &self.order {
            let m = &self.metas[i];
            let name = group_name(group_of(m.id));
            if groups.last().is_none_or(|g| g.name != name) {
                groups.push(GroupView { name: name.into(), items: Vec::new() });
            }
            let status = match (&self.active, active_id) {
                (Some(a), Some(id)) if id == m.id => a.game.status(),
                _ => self.index.get(m.id).map(|e| e.status.clone()).unwrap_or_default(),
            };
            let save = if status == "–" { String::new() } else { status };
            if let Some(g) = groups.last_mut() {
                g.items.push(GameRow { name: m.name.into(), save });
            }
        }
        groups
    }

    pub fn view(&self) -> FunView {
        let m = self.meta();
        let a = self.active.as_ref();
        let level = a.map_or(self.level, |a| a.game.level());
        let mut facts: Vec<Fact> = Vec::new();
        if let Some(a) = a {
            facts.extend(a.game.facts().iter().map(|(k, v)| Fact::plain(k, v)));
        }
        facts.push(Fact::plain("level", level.label()));
        FunView {
            groups: self.groups(),
            selected: self.selected,
            name: m.name.into(),
            mode: m.mode.into(),
            level: level.label().into(),
            autosaved: a.and_then(|a| a.saved_moves).map(|n| format!("move {n}")),
            paused: a.is_some() && self.focus == FunFocus::List,
            confirm_new: self.confirm_new,
            started: a.map_or_else(String::new, |a| started_text(a.started_ms)),
            played: a.map_or_else(String::new, |a| played_text(a.played_ms)),
            facts,
            record: self.records.get(m.id).map(record_text).unwrap_or_default(),
            game_hints: a.map_or_else(Vec::new, |a| a.game.hints().iter().map(|(k, t)| ((*k).into(), (*t).into())).collect()),
            music: music_box(&self.np),
        }
    }

    /// Bottom-bar hints for the current focus.
    pub fn hints(&self) -> Vec<(String, String)> {
        let h = |k: &str, l: &str| (k.to_string(), l.to_string());
        if self.confirm_new {
            return vec![h("y", "confirm new game"), h("esc", "cancel")];
        }
        match self.focus {
            FunFocus::Board => {
                let mut out: Vec<(String, String)> = self
                    .active
                    .as_ref()
                    .map(|a| a.game.hints().iter().map(|(k, t)| h(k, t)).collect())
                    .unwrap_or_default();
                out.push(h("esc", "list"));
                out
            }
            FunFocus::List => vec![
                h(if glyphs::is_ascii() { "up/down" } else { "↑↓" }, "games"),
                h("enter", "play"),
                h("n", "new"),
                h("d", "level"),
                h("m", "music"),
                h("esc", "back to work"),
            ],
        }
    }
}

/// `♪ ` (or `~ `) before a title.
pub fn note_mark() -> &'static str {
    if glyphs::is_ascii() { "~" } else { "♪" }
}

impl App {
    /// Top-bar note of the Fun tab: the playing title, then where saves go.
    pub(super) fn fun_header_note(&self) -> String {
        let music = MusicBoxView {
            title: self.fun.as_ref().and_then(FunUi::music_title).unwrap_or_default(),
            ..MusicBoxView::default()
        };
        fun_header_right(&FunView { music, ..FunView::default() })
    }

    /// `♪ <title>` for the bottom bar (any tab).
    pub(super) fn bar_music(&self) -> Option<String> {
        self.fun.as_ref()?.music_title().map(|t| format!("{} {t}", note_mark()))
    }

    /// Draw the tab over the whole body: list, header, side panel and the game on the board.
    pub(super) fn draw_fun(&mut self, buf: &mut Buffer) {
        let center = self.layout.center;
        let Some(fun) = self.fun.as_ref() else { return };
        let view = fun.view();
        let board = fun_screen(buf, center, &view);
        if board.is_empty() {
            return;
        }
        match &fun.active {
            Some(a) => a.game.draw(buf, board),
            None => {
                let text = truncate("enter to play · n for a new game", board.width);
                let x = board.x + board.width.saturating_sub(width(&text)) / 2;
                put(buf, x, board.y + board.height / 2, &text, st(MUTED, BG_PANE), board.right());
            }
        }
    }
}

/// 2026-12-01 about 22:10 UTC: the start time of the snapshot game.
const SNAPSHOT_STARTED_MS: i64 = 1_796_163_000_000;

impl App {
    /// `nook dev snapshot fun`: Ludo, fixed seed, a few bot moves, a fixed music snapshot. No
    /// files are read or written and the media session is never touched.
    pub(super) fn fun_snapshot(&mut self) {
        self.tab = Tab::Fun;
        self.fun_open();
        let Some(f) = self.fun.as_mut() else { return };
        let base = std::time::Instant::now();
        f.selected = f.order.iter().position(|&i| f.metas[i].id == "ludo").unwrap_or(0);
        f.seed = 7;
        f.level = nook_games::Level::Normal;
        f.start_new(base, SNAPSHOT_STARTED_MS);
        f.enter(base, SNAPSHOT_STARTED_MS);
        for i in 1..=40u32 {
            f.game_key(nook_games::GameKey::Space, base);
            f.game_key(nook_games::GameKey::Digit(1), base);
            f.tick(base + std::time::Duration::from_millis(u64::from(i) * 100));
        }
        if let Some(a) = f.active.as_mut() {
            a.played_ms = 38 * 60_000;
        }
        f.np_fixed = true;
        f.np = NowPlaying {
            source: Source::Session,
            app_label: "spotify".into(),
            title: "Night Drive".into(),
            position_ms: Some(84_000),
            duration_ms: Some(232_000),
            playing: true,
            levels: [2u8, 4, 6, 5, 3, 1, 2, 5, 6, 4, 2, 1, 3, 5, 4, 2, 1, 2, 4, 5, 3, 1].to_vec(),
            folder: Some(r"D:\Music".into()),
            ..NowPlaying::default()
        };
    }
}
