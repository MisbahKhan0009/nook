//! Fun tab behaviour in the app: opening and leaving, keys per focus, paste, music keys and
//! the timers (game ticks while the board has focus, music polls).

use std::time::{Duration, Instant};

use nook_games::GameKey;

use super::fun_model::{FunFocus, FunUi, MusicCmd};
use super::fun_store::FunStore;
use super::tabs::Tab;
use super::App;
use crate::input::{Key, Mods};
use crate::music::{Music, Source};

/// Music is polled 4 times a second while the Fun tab shows, once a second otherwise.
const POLL_VISIBLE: Duration = Duration::from_millis(250);
const POLL_HIDDEN: Duration = Duration::from_secs(1);

/// What the list focus asks of the app beyond changing the `FunUi`.
enum ListAct {
    None,
    Back,
    Music(MusicCmd),
}

/// nook key to game key. Ctrl and Alt chords never reach a game.
pub(super) fn to_game_key(key: Key, mods: Mods) -> Option<GameKey> {
    if mods.ctrl || mods.alt {
        return None;
    }
    Some(match key {
        Key::Up => GameKey::Up,
        Key::Down => GameKey::Down,
        Key::Left => GameKey::Left,
        Key::Right => GameKey::Right,
        Key::Enter => GameKey::Enter,
        Key::Backspace => GameKey::Backspace,
        Key::Tab => GameKey::Tab,
        Key::Char(' ') => GameKey::Space,
        Key::Char(c) if c.is_ascii_digit() => GameKey::Digit(c as u8 - b'0'),
        Key::Char(c) => GameKey::Char(c),
        _ => return None,
    })
}

fn list_key(f: &mut FunUi, key: Key, mods: Mods, now: Instant, wall: i64) -> ListAct {
    if mods.ctrl || mods.alt {
        return ListAct::None;
    }
    let lower = match key {
        Key::Char(c) => Key::Char(c.to_ascii_lowercase()),
        k => k,
    };
    match lower {
        Key::Esc => return ListAct::Back,
        Key::Up => f.select_delta(-1, now),
        Key::Down => f.select_delta(1, now),
        Key::Enter => f.enter(now, wall),
        Key::Char('n') => {
            f.new_game(now, wall);
        }
        Key::Char('d') => f.cycle_level(now),
        Key::Char('m') => return ListAct::Music(MusicCmd::Source),
        Key::Char(' ') => return ListAct::Music(MusicCmd::PlayPause),
        Key::Char(',') => return ListAct::Music(MusicCmd::Prev),
        Key::Char('.') => return ListAct::Music(MusicCmd::Next),
        Key::Char('s') if f.np.source == Source::Local => return ListAct::Music(MusicCmd::Shuffle),
        Key::Char('r') if f.np.source == Source::Local => return ListAct::Music(MusicCmd::Repeat),
        _ => {}
    }
    ListAct::None
}

impl App {
    /// The tab shows and nothing covers it.
    pub(super) fn fun_visible(&self) -> bool {
        self.tab == Tab::Fun && self.overlay.is_none() && self.palette.is_none()
    }

    /// First open creates the games state and the music (nothing before); every open starts on
    /// the list with the selected game shown from its save.
    pub(super) fn fun_open(&mut self) {
        let now = Instant::now();
        if self.fun.is_none() {
            let store = match (&self.fun_dir, self.headless) {
                (Some(dir), _) => FunStore::new(dir.clone()),
                (None, true) => FunStore::disabled(),
                (None, false) => FunStore::new(FunStore::default_dir()),
            };
            self.fun = Some(FunUi::new(store, Music::new(self.cfg.music_dir.clone())));
        }
        let headless = self.headless;
        if let Some(f) = self.fun.as_mut() {
            f.open();
            if !headless && !f.np_fixed {
                f.music_next = Some(now);
            }
        }
        self.fun_flush();
    }

    /// Leaving the tab (or quitting): write the game and drop it; the music keeps its slow poll.
    pub(super) fn fun_leave(&mut self) {
        let now = Instant::now();
        if let Some(f) = self.fun.as_mut() {
            f.leave(now);
            if f.music_next.is_some() {
                f.music_next = Some(now + POLL_HIDDEN);
            }
        }
        self.fun_flush();
    }

    /// Show a failed write once.
    fn fun_flush(&mut self) {
        if let Some(e) = self.fun.as_mut().and_then(|f| f.error.take()) {
            self.flash(e);
        }
    }

    pub(super) fn fun_key(&mut self, key: Key, mods: Mods) {
        let (now, wall) = (Instant::now(), chrono::Utc::now().timestamp_millis());
        let Some(f) = self.fun.as_mut() else { return };
        let act = if f.confirm_new {
            let yes = matches!(key, Key::Char('y' | 'Y')) && !mods.ctrl && !mods.alt;
            f.answer_new(yes, now, wall);
            ListAct::None
        } else if f.focus == FunFocus::Board {
            if key == Key::Esc {
                f.pause(now);
            } else if let Some(k) = to_game_key(key, mods) {
                f.game_key(k, now);
            }
            ListAct::None
        } else {
            list_key(f, key, mods, now, wall)
        };
        match act {
            ListAct::None => {}
            ListAct::Back => self.go_tab(Tab::Claude),
            ListAct::Music(c) => self.fun_music(c),
        }
        self.fun_flush();
    }

    /// Pasted text goes to the game as typed characters (the typing race).
    pub(super) fn fun_paste(&mut self, text: &str) {
        let now = Instant::now();
        let Some(f) = self.fun.as_mut().filter(|f| f.focus == FunFocus::Board && !f.confirm_new) else { return };
        for c in text.chars().filter(|c| !c.is_control()) {
            let k = match c {
                ' ' => GameKey::Space,
                d if d.is_ascii_digit() => GameKey::Digit(d as u8 - b'0'),
                c => GameKey::Char(c),
            };
            f.game_key(k, now);
        }
        self.fun_flush();
    }

    /// Run a music key. Headless runs and snapshots only record it: no media session, no audio.
    fn fun_music(&mut self, cmd: MusicCmd) {
        let real = !self.headless;
        let Some(f) = self.fun.as_mut() else { return };
        f.last_music = Some(cmd);
        if !real || f.np_fixed {
            return;
        }
        if let Some(m) = f.music.as_mut() {
            match cmd {
                MusicCmd::Source => m.toggle_source(),
                MusicCmd::PlayPause => m.play_pause(),
                MusicCmd::Prev => m.prev(),
                MusicCmd::Next => m.next(),
                MusicCmd::Shuffle => m.toggle_shuffle(),
                MusicCmd::Repeat => m.toggle_repeat(),
            }
            f.np = m.snapshot();
        }
    }

    /// The soonest game tick or music poll, for the event loop.
    pub(super) fn fun_next_timer(&self) -> Option<Instant> {
        let f = self.fun.as_ref()?;
        let tick = if self.fun_visible() { f.next_tick() } else { None };
        [tick, f.music_next].into_iter().flatten().min()
    }

    /// Run what is due at `now`; true when the screen changed.
    pub(super) fn fun_timers(&mut self, now: Instant) -> bool {
        let visible = self.fun_visible();
        let Some(f) = self.fun.as_mut() else { return false };
        let mut changed = visible && f.tick(now);
        if f.music_next.is_some_and(|t| now >= t) {
            if let Some(m) = f.music.as_mut() {
                m.poll();
                let np = m.snapshot();
                // Hidden: only the bottom bar's title matters.
                let diff = if visible { np != f.np } else { (&np.title, np.playing) != (&f.np.title, f.np.playing) };
                changed |= diff;
                f.np = np;
            }
            f.music_next = Some(now + if visible { POLL_VISIBLE } else { POLL_HIDDEN });
        }
        self.fun_flush();
        changed
    }
}
