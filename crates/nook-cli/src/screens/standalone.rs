//! Bare `nook`: run the launcher on its own terminal, return the folder the user picked.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use anyhow::Result;

use super::{Env, Host, Outcome, Screen, ScreenEvent};
use crate::app::terminal;
use crate::config::Config;
use crate::glyphs;
use crate::input::{self, InputEvent};

/// Longest gap between two draws while events keep arriving (same pacing as the workspace).
const FRAME: Duration = Duration::from_millis(33);

pub(super) enum Msg {
    Input(InputEvent),
    Screen(ScreenEvent),
}

/// What to do after one message.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Flow {
    Continue,
    /// Leave with this folder (`None`: the user backed out or quit).
    Exit(Option<PathBuf>),
}

/// Feed one message to the host.
pub(super) fn step(host: &mut Host, msg: Msg) -> Flow {
    let out = match msg {
        Msg::Input(InputEvent::Key { key, mods, .. }) => host.key(key, mods),
        Msg::Input(InputEvent::Paste { text, .. }) => host.paste(&text),
        Msg::Input(_) => Outcome::None,
        Msg::Screen(ev) => host.on_event(ev),
    };
    match out {
        Outcome::None => Flow::Continue,
        Outcome::Open(p) => Flow::Exit(Some(p)),
        Outcome::Close | Outcome::Quit => Flow::Exit(None),
    }
}

/// Show the launcher until the user picks a folder (`Some`) or leaves (`None`).
pub fn run(cfg: &Config) -> Result<Option<PathBuf>> {
    glyphs::set_ascii(cfg.ascii_fallback);
    let (tx, rx) = mpsc::channel();
    terminal::install_panic_hook();
    let (mut term, _guard) = terminal::enter()?;
    let screen_tx = tx.clone();
    let notify = Arc::new(move |e| {
        let _ = screen_tx.send(Msg::Screen(e));
    });
    let mut host = Host::new(Env::real(cfg, None, notify), Screen::Launcher);
    let input_tx = tx;
    // Dropped before `_guard`, so the input modes go off before the screen is restored.
    let _input = input::start(move |ev| {
        let _ = input_tx.send(Msg::Input(ev));
    })?;

    let (mut dirty, mut last_draw) = (true, None::<Instant>);
    loop {
        let wait = dirty.then(|| last_draw.map_or(Duration::ZERO, |t| (t + FRAME).saturating_duration_since(Instant::now())));
        let first = match wait {
            Some(d) => match rx.recv_timeout(d) {
                Ok(m) => Some(m),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return Ok(None),
            },
            None => match rx.recv() {
                Ok(m) => Some(m),
                Err(_) => return Ok(None),
            },
        };
        for msg in first.into_iter().chain(std::iter::from_fn(|| rx.try_recv().ok())) {
            if let Flow::Exit(r) = step(&mut host, msg) {
                return Ok(r);
            }
            dirty = true;
        }
        if dirty && last_draw.is_none_or(|t| t.elapsed() >= FRAME) {
            term.draw(|f| {
                let area = f.area();
                host.draw(f.buffer_mut(), area);
            })?;
            (dirty, last_draw) = (false, Some(Instant::now()));
        }
    }
}
