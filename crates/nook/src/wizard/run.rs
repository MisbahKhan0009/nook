//! The wizard on its own terminal: the same loop as the standalone launcher. It runs the real
//! machine (`RealSystem`, the real `gh`), so only the user's own `nook` ever gets here.

use std::io::Write;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use anyhow::Result;

use super::first_run::{self, Paths};
use super::login::RealLogin;
use super::{Outcome, WizEnv, WizEvent, Wizard};
use crate::app::terminal;
use crate::glyphs;
use crate::input::{self, InputEvent};
use crate::install::steps::StepId;
use crate::install::system::System;
use crate::ui::setup_screen;

/// Longest gap between two draws while events keep arriving.
const FRAME: Duration = Duration::from_millis(33);
/// Spinner speed.
const SPIN: Duration = Duration::from_millis(100);

pub(super) enum Msg {
    Input(InputEvent),
    Wiz(WizEvent),
}

/// How the wizard ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    /// `esc` on the first step.
    Closed,
    /// `enter` on the last step.
    Finished,
    Quit,
}

/// Feed one message to the wizard.
pub(super) fn step(w: &mut Wizard, msg: Msg) -> Option<Exit> {
    let out = match msg {
        Msg::Input(InputEvent::Key { key, mods, .. }) => w.key(key, mods),
        Msg::Input(InputEvent::Paste { text, .. }) => {
            w.paste(&text);
            Outcome::None
        }
        Msg::Input(_) => Outcome::None,
        Msg::Wiz(ev) => {
            w.on_event(ev);
            Outcome::None
        }
    };
    match out {
        Outcome::None => None,
        Outcome::Close => Some(Exit::Closed),
        Outcome::Finished => Some(Exit::Finished),
        Outcome::Quit => Some(Exit::Quit),
    }
}

/// `cmd /C start <url>`: the default browser, no console window.
fn open_url(url: &str) {
    let mut cmd = std::process::Command::new("cmd");
    cmd.args(["/C", "start", url]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let _ = cmd.spawn();
}

fn write_raw(s: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(s.as_bytes());
    let _ = out.flush();
}

fn real_env(notify: super::Notify) -> WizEnv {
    let sys = crate::install::real::RealSystem;
    let default_clone_dir = sys.home().join("projects").to_string_lossy().into_owned();
    WizEnv {
        sys: Arc::new(sys),
        login: Arc::new(RealLogin),
        notify,
        write_raw: Arc::new(write_raw),
        open_url: Arc::new(open_url),
        default_clone_dir,
    }
}

/// Show the wizard (at `start`, or from the welcome) until it closes. The "seen" marker is
/// written however it ends, so first run shows it only once.
pub fn run(start: Option<StepId>, ascii: bool, seen: &Paths) -> Result<Exit> {
    let result = run_loop(start, ascii);
    first_run::mark_seen(seen);
    result
}

fn run_loop(start: Option<StepId>, ascii: bool) -> Result<Exit> {
    glyphs::set_ascii(ascii);
    let (tx, rx) = mpsc::channel();
    terminal::install_panic_hook();
    let (mut term, _guard) = terminal::enter()?;
    let wiz_tx = tx.clone();
    let notify: super::Notify = Arc::new(move |e| {
        let _ = wiz_tx.send(Msg::Wiz(e));
    });
    let mut wiz = Wizard::new(real_env(notify), start);
    let input_tx = tx;
    // Dropped before `_guard`, so the input modes go off before the screen is restored.
    let _input = input::start(move |ev| {
        let _ = input_tx.send(Msg::Input(ev));
    })?;

    let (mut dirty, mut last_draw, mut last_spin) = (true, None::<Instant>, Instant::now());
    loop {
        let wait = if dirty {
            last_draw.map_or(Duration::ZERO, |t| (t + FRAME).saturating_duration_since(Instant::now()))
        } else if wiz.busy() {
            (last_spin + SPIN).saturating_duration_since(Instant::now())
        } else {
            Duration::from_secs(3600)
        };
        let first = match rx.recv_timeout(wait) {
            Ok(m) => Some(m),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return Ok(Exit::Closed),
        };
        for msg in first.into_iter().chain(std::iter::from_fn(|| rx.try_recv().ok())) {
            if let Some(exit) = step(&mut wiz, msg) {
                return Ok(exit);
            }
            dirty = true;
        }
        if wiz.busy() && last_spin.elapsed() >= SPIN {
            wiz.tick();
            last_spin = Instant::now();
            dirty = true;
        }
        if dirty && last_draw.is_none_or(|t| t.elapsed() >= FRAME) {
            let view = wiz.view();
            term.draw(|f| {
                let area = f.area();
                setup_screen(f.buffer_mut(), area, &view);
            })?;
            (dirty, last_draw) = (false, Some(Instant::now()));
        }
    }
}
