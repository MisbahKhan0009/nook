//! Terminal input: reads the terminal itself and forwards exact bytes.
//!
//! crossterm's Windows key events drop emoji (surrogate pairs) and never report pastes, so
//! nook reads console input (VT mode on Windows, raw stdin elsewhere), parses it with
//! [`vt::Parser`] and hands out [`InputEvent`]s that keep the raw bytes for the embedded PTY.
#![allow(dead_code)]

use std::io::Write;

pub mod vt;
#[cfg(not(windows))]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(not(windows))]
use unix as platform;
#[cfg(windows)]
use windows as platform;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Tab,
    BackTab,
    Backspace,
    Esc,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    F(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseKind {
    Press(MouseButton),
    Release(MouseButton),
    Drag(MouseButton),
    Move,
    WheelUp,
    WheelDown,
}

/// Position is in 0-based cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseEvent {
    pub kind: MouseKind,
    pub col: u16,
    pub row: u16,
    pub mods: Mods,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputEvent {
    /// `raw` is the exact bytes received for this key.
    Key { key: Key, mods: Mods, raw: Vec<u8> },
    /// `raw` includes the ESC[200~ and ESC[201~ markers.
    Paste { text: String, raw: Vec<u8> },
    Mouse { ev: MouseEvent, raw: Vec<u8> },
    Resize { cols: u16, rows: u16 },
    /// ESC[I = true, ESC[O = false.
    Focus(bool),
    /// Any sequence not understood, verbatim.
    Other(Vec<u8>),
}

type Callback = Box<dyn FnMut(InputEvent) + Send + 'static>;

const MODES_ON: &[u8] = b"\x1b[?1000h\x1b[?1002h\x1b[?1006h\x1b[?2004h\x1b[?1004h";
const MODES_OFF: &[u8] = b"\x1b[?1004l\x1b[?2004l\x1b[?1006l\x1b[?1002l\x1b[?1000l";

/// Restores the console / terminal input state and disables the modes on Drop.
pub struct InputGuard {
    // Dropped after `InputGuard::drop` has written the mode resets.
    _sys: platform::Sys,
}

/// Start reading terminal input on a background thread and call `on_event` for each event.
///
/// The caller must already be in raw mode and on the alternate screen. Enables SGR mouse,
/// bracketed paste and focus events; dropping the guard turns them off again.
pub fn start(on_event: impl FnMut(InputEvent) + Send + 'static) -> anyhow::Result<InputGuard> {
    let sys = platform::start(Box::new(on_event))?;
    let mut out = std::io::stdout();
    out.write_all(MODES_ON)?;
    out.flush()?;
    Ok(InputGuard { _sys: sys })
}

impl Drop for InputGuard {
    fn drop(&mut self) {
        let mut out = std::io::stdout();
        let _ = out.write_all(MODES_OFF);
        let _ = out.flush();
    }
}
