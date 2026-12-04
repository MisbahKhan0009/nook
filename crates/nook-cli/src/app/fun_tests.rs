//! Fun tab: key routing per focus, lazy creation, saves, records and the tick policy.
//! Files go to temp folders; the music is never polled or controlled (headless apps).

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nook_games::{Game, GameKey, Level, Outcome};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::fun_model::{Active, FunFocus, FunUi, MusicCmd};
use super::fun_store::FunStore;
use super::tabs::Tab;
use super::App;
use crate::input::{InputEvent, Key, Mods};
use crate::music::{Music, NowPlaying, Source};

pub(super) const NONE: Mods = Mods { ctrl: false, alt: false, shift: false };
pub(super) const CTRL: Mods = Mods { ctrl: true, alt: false, shift: false };
pub(super) const ALT: Mods = Mods { ctrl: false, alt: true, shift: false };

pub(super) fn app() -> (App, tempfile::TempDir) {
    let d = tempfile::tempdir().unwrap();
    let (tx, _rx) = mpsc::channel();
    let mut a = App::new(d.path().to_path_buf(), Vec::new(), tx, true);
    a.fun_dir = Some(d.path().join("games"));
    (a, d)
}

pub(super) fn press(a: &mut App, key: Key, mods: Mods) {
    a.on_input(InputEvent::Key { key, mods, raw: vec![] });
}

pub(super) fn open_fun(a: &mut App) {
    press(a, Key::Char('6'), ALT);
    assert_eq!(a.tab, Tab::Fun);
}

pub(super) fn fun(a: &mut App) -> &mut FunUi {
    a.fun.as_mut().expect("fun state")
}

pub(super) fn select(a: &mut App, id: &str) {
    let f = fun(a);
    f.selected = f.order.iter().position(|&i| f.metas[i].id == id).unwrap();
}

pub(super) fn text(buf: &Buffer) -> String {
    (0..buf.area.height).map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect::<String>()).collect::<Vec<_>>().join("\n")
}

// ---- a game that records what the host does to it ----

#[derive(Clone, Default)]
pub(super) struct Probe {
    pub(super) ticks: Arc<Mutex<Vec<u32>>>,
    pub(super) keys: Arc<Mutex<Vec<GameKey>>>,
    pub(super) outcome: Arc<Mutex<Option<Outcome>>>,
}

pub(super) struct Fake {
    pub(super) probe: Probe,
    pub(super) realtime: bool,
    pub(super) moves: u32,
    pub(super) tick_returns: bool,
    pub(super) level: Level,
}

impl Fake {
    pub(super) fn new(probe: &Probe, realtime: bool) -> Self {
        Fake { probe: probe.clone(), realtime, moves: 0, tick_returns: true, level: Level::Normal }
    }
}

impl Game for Fake {
    fn key(&mut self, k: GameKey) -> bool {
        self.probe.keys.lock().unwrap().push(k);
        self.moves += 1;
        true
    }
    fn tick(&mut self, dt_ms: u32) -> bool {
        self.probe.ticks.lock().unwrap().push(dt_ms);
        self.tick_returns
    }
    fn draw(&self, _buf: &mut Buffer, _area: Rect) {}
    fn status(&self) -> String {
        format!("◐ move {}", self.moves)
    }
    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        vec![("x", "fake")]
    }
    fn save(&self) -> serde_json::Value {
        serde_json::json!({ "moves": self.moves, "ticks": self.probe.ticks.lock().unwrap().len() })
    }
    fn level(&self) -> Level {
        self.level
    }
    fn set_level(&mut self, l: Level) {
        self.level = l;
    }
    fn outcome(&self) -> Option<Outcome> {
        *self.probe.outcome.lock().unwrap()
    }
    fn realtime(&self) -> bool {
        self.realtime
    }
    fn moves(&self) -> u32 {
        self.moves
    }
    fn facts(&self) -> Vec<(String, String)> {
        vec![]
    }
}

pub(super) fn unit_ui(dir: &std::path::Path) -> FunUi {
    FunUi::new(FunStore::new(dir.to_path_buf()), Music::new(None))
}

/// A `FunUi` with the fake as its game and the board focused at `t0`.
pub(super) fn playing(dir: &std::path::Path, probe: &Probe, realtime: bool, t0: Instant) -> FunUi {
    let mut f = unit_ui(dir);
    f.active = Some(Active {
        game: Box::new(Fake::new(probe, realtime)),
        seed: 1,
        started_ms: 1000,
        played_ms: 0,
        saved_moves: None,
        outcome_seen: false,
        last_save: t0,
        dirty: false,
    });
    f.enter(t0, 1000);
    f
}

pub(super) fn ms(base: Instant, n: u64) -> Instant {
    base + Duration::from_millis(n)
}

// ---- lazy creation, focus and key routing ----

#[test]
fn nothing_exists_before_the_tab_is_opened() {
    let (mut a, d) = app();
    assert!(a.fun.is_none());
    assert!(a.fun_next_timer().is_none());
    assert!(a.bar_music().is_none());
    open_fun(&mut a);
    let f = fun(&mut a);
    assert!(f.music.is_some() && f.active.is_none());
    assert_eq!(f.focus, FunFocus::List);
    // Opening reads, never writes.
    assert!(!d.path().join("games").exists());
    // Full-screen: no explorer or side panel, no PTY resize target change.
    a.relayout(Rect::new(0, 0, 184, 45));
    assert!(a.layout.explorer.is_none() && a.layout.side.is_none());
}

#[test]
fn list_keys_select_play_and_esc_goes_back() {
    let (mut a, d) = app();
    open_fun(&mut a);
    select(&mut a, "snake");
    press(&mut a, Key::Down, NONE);
    assert_eq!(fun(&mut a).meta().id, "g2048");
    press(&mut a, Key::Up, NONE);
    press(&mut a, Key::Enter, NONE);
    {
        let f = fun(&mut a);
        assert_eq!(f.focus, FunFocus::Board);
        assert!(f.active.is_some());
    }
    assert!(d.path().join("games").join("snake.json").exists(), "a new game is written at once");
    // Board focus: Esc pauses and returns to the list, the game stays shown.
    press(&mut a, Key::Esc, NONE);
    assert_eq!((a.tab, fun(&mut a).focus), (Tab::Fun, FunFocus::List));
    assert!(fun(&mut a).active.is_some());
    // List focus: Esc leaves; the game is saved and dropped.
    press(&mut a, Key::Esc, NONE);
    assert_eq!(a.tab, Tab::Claude);
    assert!(fun(&mut a).active.is_none());
    // Re-entering loads from the save.
    open_fun(&mut a);
    assert!(fun(&mut a).active.is_some());
    assert_eq!(fun(&mut a).meta().id, "snake");
}

#[test]
fn board_focus_sends_keys_to_the_game_but_not_globals() {
    let (mut a, _d) = app();
    open_fun(&mut a);
    let probe = Probe::default();
    let t0 = Instant::now();
    let d2 = tempfile::tempdir().unwrap();
    *fun(&mut a) = playing(d2.path(), &probe, false, t0);
    for (k, m) in [
        (Key::Up, NONE),
        (Key::Down, NONE),
        (Key::Left, NONE),
        (Key::Right, NONE),
        (Key::Enter, NONE),
        (Key::Char(' '), NONE),
        (Key::Backspace, NONE),
        (Key::Tab, NONE),
        (Key::Char('x'), NONE),
        (Key::Char('7'), NONE),
        // Letters the list uses stay with the game.
        (Key::Char('n'), NONE),
        (Key::Char('d'), NONE),
        (Key::Char('m'), NONE),
        (Key::Char('p'), NONE),
        // Chords never reach a game.
        (Key::Char('x'), CTRL),
        (Key::Char('b'), CTRL),
    ] {
        press(&mut a, k, m);
    }
    let keys = probe.keys.lock().unwrap().clone();
    let g = GameKey::Char;
    assert_eq!(
        keys,
        [
            GameKey::Up,
            GameKey::Down,
            GameKey::Left,
            GameKey::Right,
            GameKey::Enter,
            GameKey::Space,
            GameKey::Backspace,
            GameKey::Tab,
            g('x'),
            GameKey::Digit(7),
            g('n'),
            g('d'),
            g('m'),
            g('p'),
        ]
    );
    let f = fun(&mut a);
    assert!(!f.confirm_new && f.last_music.is_none() && f.focus == FunFocus::Board);
    assert_eq!(f.active.as_ref().unwrap().game.level(), Level::Normal);
    // Global keys still work in board focus.
    press(&mut a, Key::Char('p'), CTRL);
    assert!(a.palette.is_some());
    press(&mut a, Key::Char('p'), CTRL);
    press(&mut a, Key::Char('1'), ALT);
    assert_eq!(a.tab, Tab::Claude);
    press(&mut a, Key::Char('6'), ALT);
    press(&mut a, Key::Char('q'), CTRL);
    assert!(a.quit);
}

#[test]
fn ctrl_backtick_leaves_to_the_shell_from_the_board() {
    let (mut a, _d) = app();
    open_fun(&mut a);
    fun(&mut a).focus = FunFocus::Board;
    press(&mut a, Key::Char('`'), CTRL);
    assert_eq!(a.tab, Tab::Shell);
    assert!(fun(&mut a).active.is_none());
}

#[test]
fn paste_in_board_focus_is_typed_into_the_game() {
    let (mut a, _d) = app();
    open_fun(&mut a);
    let probe = Probe::default();
    let d2 = tempfile::tempdir().unwrap();
    *fun(&mut a) = playing(d2.path(), &probe, true, Instant::now());
    a.on_input(InputEvent::Paste { text: "a 1\nB".into(), raw: vec![] });
    assert_eq!(
        *probe.keys.lock().unwrap(),
        [GameKey::Char('a'), GameKey::Space, GameKey::Digit(1), GameKey::Char('B')]
    );
    // On the list a paste goes nowhere.
    fun(&mut a).focus = FunFocus::List;
    a.on_input(InputEvent::Paste { text: "zzz".into(), raw: vec![] });
    assert_eq!(probe.keys.lock().unwrap().len(), 4);
}

#[test]
fn confirm_new_game_y_replaces_anything_else_cancels() {
    let (mut a, _d) = app();
    open_fun(&mut a);
    select(&mut a, "connect4");
    press(&mut a, Key::Enter, NONE);
    press(&mut a, Key::Esc, NONE);
    let seed = fun(&mut a).active.as_ref().unwrap().seed;
    fun(&mut a).active.as_mut().unwrap().played_ms = 5000;
    // `n` asks; the view and the bar show the question.
    press(&mut a, Key::Char('n'), NONE);
    assert!(fun(&mut a).confirm_new);
    assert!(fun(&mut a).view().confirm_new);
    assert_eq!(fun(&mut a).hints()[0].0, "y");
    // Anything but `y` cancels and keeps the save.
    press(&mut a, Key::Char('x'), NONE);
    assert!(!fun(&mut a).confirm_new);
    assert_eq!(fun(&mut a).active.as_ref().unwrap().seed, seed);
    // Esc cancels too.
    press(&mut a, Key::Char('n'), NONE);
    press(&mut a, Key::Esc, NONE);
    assert!(!fun(&mut a).confirm_new && a.tab == Tab::Fun);
    // `y` replaces the game and moves to the board.
    press(&mut a, Key::Char('n'), NONE);
    press(&mut a, Key::Char('y'), NONE);
    let f = fun(&mut a);
    assert!(!f.confirm_new && f.focus == FunFocus::Board);
    let act = f.active.as_ref().unwrap();
    assert_ne!(act.seed, seed);
    assert_eq!(act.played_ms, 0);
    let saved = f.store.load_save("connect4").unwrap();
    assert_eq!(saved.seed, act.seed, "the save was replaced");
}

#[test]
fn n_without_a_save_starts_a_game_at_once() {
    let (mut a, _d) = app();
    open_fun(&mut a);
    select(&mut a, "reversi");
    press(&mut a, Key::Char('n'), NONE);
    let f = fun(&mut a);
    assert!(!f.confirm_new && f.active.is_some() && f.focus == FunFocus::Board);
}

#[test]
fn d_cycles_the_level_and_applies_it() {
    let (mut a, _d) = app();
    open_fun(&mut a);
    select(&mut a, "connect4");
    // Before a game exists it sets the level of the next one.
    press(&mut a, Key::Char('d'), NONE);
    assert_eq!(fun(&mut a).level, Level::Hard);
    press(&mut a, Key::Enter, NONE);
    assert_eq!(fun(&mut a).active.as_ref().unwrap().game.level(), Level::Hard);
    press(&mut a, Key::Esc, NONE);
    assert_eq!(fun(&mut a).view().level, "hard");
    press(&mut a, Key::Char('d'), NONE);
    assert_eq!(fun(&mut a).active.as_ref().unwrap().game.level(), Level::Easy);
    assert_eq!(fun(&mut a).view().level, "easy");
    assert_eq!(fun(&mut a).store.load_save("connect4").unwrap().level, Level::Easy);
    press(&mut a, Key::Char('d'), NONE);
    press(&mut a, Key::Char('d'), NONE);
    assert_eq!(fun(&mut a).active.as_ref().unwrap().game.level(), Level::Hard);
}

#[test]
fn music_keys_route_on_the_list_only() {
    let (mut a, _d) = app();
    open_fun(&mut a);
    for (k, want) in [
        (Key::Char('m'), MusicCmd::Source),
        (Key::Char(' '), MusicCmd::PlayPause),
        (Key::Char(','), MusicCmd::Prev),
        (Key::Char('.'), MusicCmd::Next),
    ] {
        fun(&mut a).last_music = None;
        press(&mut a, k, NONE);
        assert_eq!(fun(&mut a).last_music, Some(want));
    }
    // Shuffle and repeat are for the local player.
    for c in ['s', 'r'] {
        fun(&mut a).last_music = None;
        press(&mut a, Key::Char(c), NONE);
        assert_eq!(fun(&mut a).last_music, None, "{c} with the media session");
    }
    fun(&mut a).np = NowPlaying { source: Source::Local, ..NowPlaying::default() };
    press(&mut a, Key::Char('s'), NONE);
    assert_eq!(fun(&mut a).last_music, Some(MusicCmd::Shuffle));
    press(&mut a, Key::Char('r'), NONE);
    assert_eq!(fun(&mut a).last_music, Some(MusicCmd::Repeat));
    // Chords are ignored on the list.
    fun(&mut a).last_music = None;
    press(&mut a, Key::Char('m'), CTRL);
    assert_eq!(fun(&mut a).last_music, None);
}

#[test]
fn hints_follow_the_focus() {
    let (mut a, _d) = app();
    open_fun(&mut a);
    let line = |f: &FunUi| f.hints().iter().map(|(k, l)| format!("{k} {l}")).collect::<Vec<_>>().join(" · ");
    assert_eq!(line(fun(&mut a)), "↑↓ games · enter play · n new · d level · m music · esc back to work");
    let probe = Probe::default();
    let d2 = tempfile::tempdir().unwrap();
    *fun(&mut a) = playing(d2.path(), &probe, false, Instant::now());
    assert_eq!(line(fun(&mut a)), "x fake · esc list");
}

#[test]
fn selecting_another_game_saves_and_loads_its_save() {
    let (mut a, _d) = app();
    open_fun(&mut a);
    select(&mut a, "snake");
    press(&mut a, Key::Enter, NONE);
    press(&mut a, Key::Esc, NONE);
    press(&mut a, Key::Down, NONE);
    let f = fun(&mut a);
    assert_eq!(f.meta().id, "g2048");
    assert!(f.active.is_none(), "no save for 2048: nothing shown");
    assert!(f.index.contains_key("snake"));
    press(&mut a, Key::Up, NONE);
    assert!(fun(&mut a).active.is_some(), "snake is back from its save");
    // The list reads the index for games that are not shown.
    let v = fun(&mut a).view();
    assert_eq!(v.groups[0].items[2].name, "Snake");
    assert_eq!(v.selected, 2);
    assert_eq!(v.groups.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["ARCADE", "BOARD", "PUZZLE"]);
    assert_eq!(v.game_count(), 22);
}

