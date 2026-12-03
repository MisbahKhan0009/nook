//! Key routing: a pure function from an input event plus focus to an `Action`.
//!
//! Claude Code uses Ctrl+R, Ctrl+O, Ctrl+B and Ctrl+G itself (PLAN section 4 clash rule), so
//! those are nook's only when no running PTY has focus; the always-nook chords are
//! Ctrl+P, Ctrl+Q, Alt+1..6, Ctrl+Space / Ctrl+`, Alt+` (peek) and Alt+.

use super::tabs::Tab;
use crate::input::{InputEvent, Key, Mods};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Pane,
    Explorer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExplorerKey {
    Up,
    Down,
    PageUp,
    PageDown,
    Enter,
    Left,
    Right,
    Refresh,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Ignore,
    Palette,
    Quit,
    GoTab(Tab),
    /// Go to the shell tab, or back to the previous tab when already there.
    ToggleShell,
    ToggleSide,
    ToggleExplorer,
    Recent,
    OpenFolder,
    Clone,
    /// Explorer `Esc`: focus goes back to the center pane.
    FocusPane,
    /// Respawn the ended PTY of the current tab.
    Restart,
    /// Write the event's raw bytes to the focused PTY.
    ToPty,
    PtyPaste,
    /// Shift+PgUp (true) / Shift+PgDn (false).
    PtyPage(bool),
    Explorer(ExplorerKey),
    /// Toggle the background-process peek overlay (Alt+`).
    Peek,
    /// A key for the Agents or Bg tab's own handler.
    TabKey(Key, Mods),
    /// Pasted text for a text box on the Agents or Bg tab.
    TabPaste,
    /// Mouse events are routed by position in the app.
    Mouse,
}

pub fn route(ev: &InputEvent, focus: Focus, tab: Tab, pty_running: bool) -> Action {
    let pty_focused = focus == Focus::Pane && tab.is_pty() && pty_running;
    match ev {
        InputEvent::Key { key, mods, .. } => route_key(*key, *mods, focus, tab, pty_focused, pty_running),
        InputEvent::Paste { .. } if pty_focused => Action::PtyPaste,
        InputEvent::Paste { .. } if focus == Focus::Pane && tab.has_keys() => Action::TabPaste,
        InputEvent::Other(_) if pty_focused => Action::ToPty,
        InputEvent::Mouse { .. } => Action::Mouse,
        _ => Action::Ignore,
    }
}

fn route_key(key: Key, m: Mods, focus: Focus, tab: Tab, pty_focused: bool, pty_running: bool) -> Action {
    let lower = match key {
        Key::Char(c) => Key::Char(c.to_ascii_lowercase()),
        k => k,
    };
    // Always nook's. Ctrl+Space and Ctrl+` both arrive as NUL (Char(' ') + ctrl).
    if m.ctrl && !m.alt {
        match lower {
            Key::Char('p') => return Action::Palette,
            Key::Char('q') => return Action::Quit,
            Key::Char(' ' | '`') => return Action::ToggleShell,
            _ => {}
        }
    }
    if m.alt && !m.ctrl {
        match lower {
            Key::Char(c @ '1'..='6') => return Action::GoTab(Tab::from_index(c as usize - '1' as usize)),
            Key::Char('.') => return Action::ToggleSide,
            Key::Char('`') => return Action::Peek,
            _ => {}
        }
    }
    // The clashing chords: nook's only when the key would not reach a running PTY.
    if m.ctrl && !m.alt && !pty_focused {
        match lower {
            Key::Char('b') => return Action::ToggleExplorer,
            Key::Char('r') => return Action::Recent,
            Key::Char('o') => return Action::OpenFolder,
            Key::Char('g') => return Action::Clone,
            _ => {}
        }
    }
    if pty_focused {
        return match key {
            Key::PageUp if m.shift => Action::PtyPage(true),
            Key::PageDown if m.shift => Action::PtyPage(false),
            _ => Action::ToPty,
        };
    }
    if focus == Focus::Explorer {
        if m.ctrl || m.alt {
            return Action::Ignore;
        }
        return match key {
            Key::Up | Key::Char('k') => Action::Explorer(ExplorerKey::Up),
            Key::Down | Key::Char('j') => Action::Explorer(ExplorerKey::Down),
            Key::PageUp => Action::Explorer(ExplorerKey::PageUp),
            Key::PageDown => Action::Explorer(ExplorerKey::PageDown),
            Key::Enter => Action::Explorer(ExplorerKey::Enter),
            Key::Left | Key::Char('h') => Action::Explorer(ExplorerKey::Left),
            Key::Right | Key::Char('l') => Action::Explorer(ExplorerKey::Right),
            Key::Char('r') => Action::Explorer(ExplorerKey::Refresh),
            Key::Esc => Action::FocusPane,
            _ => Action::Ignore,
        };
    }
    // Agents and Bg have their own keys (Esc included: it may close a text box first).
    if tab.has_keys() {
        return Action::TabKey(key, m);
    }
    // Pane focus without a live PTY: ended session, or a tab that arrives later.
    match key {
        Key::Enter if tab.is_pty() && !pty_running && !m.ctrl && !m.alt => Action::Restart,
        Key::Esc if tab != Tab::Claude => Action::GoTab(Tab::Claude),
        _ => Action::Ignore,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{MouseEvent, MouseKind};

    const NONE: Mods = Mods { ctrl: false, alt: false, shift: false };
    const CTRL: Mods = Mods { ctrl: true, alt: false, shift: false };
    const ALT: Mods = Mods { ctrl: false, alt: true, shift: false };
    const SHIFT: Mods = Mods { ctrl: false, alt: false, shift: true };

    fn r(key: Key, mods: Mods, focus: Focus, tab: Tab, running: bool) -> Action {
        route(&InputEvent::Key { key, mods, raw: vec![] }, focus, tab, running)
    }

    /// Every (focus, tab, running) combination the app can be in.
    fn states() -> Vec<(Focus, Tab, bool)> {
        let mut v = Vec::new();
        for f in [Focus::Pane, Focus::Explorer] {
            for t in Tab::ALL {
                for run in [true, false] {
                    v.push((f, t, run));
                }
            }
        }
        v
    }

    #[test]
    fn always_nook_chords_work_in_every_state() {
        for (f, t, run) in states() {
            assert_eq!(r(Key::Char('p'), CTRL, f, t, run), Action::Palette);
            assert_eq!(r(Key::Char('q'), CTRL, f, t, run), Action::Quit);
            assert_eq!(r(Key::Char(' '), CTRL, f, t, run), Action::ToggleShell);
            assert_eq!(r(Key::Char('`'), CTRL, f, t, run), Action::ToggleShell);
            assert_eq!(r(Key::Char('.'), ALT, f, t, run), Action::ToggleSide);
            assert_eq!(r(Key::Char('`'), ALT, f, t, run), Action::Peek);
            for (i, c) in "123456".chars().enumerate() {
                assert_eq!(r(Key::Char(c), ALT, f, t, run), Action::GoTab(Tab::from_index(i)));
            }
        }
    }

    #[test]
    fn clash_keys_go_to_a_focused_running_pty() {
        for t in [Tab::Claude, Tab::Shell] {
            for c in ['b', 'r', 'o', 'g'] {
                assert_eq!(r(Key::Char(c), CTRL, Focus::Pane, t, true), Action::ToPty, "ctrl+{c} on {t:?}");
            }
        }
    }

    #[test]
    fn clash_keys_are_nooks_everywhere_else() {
        let cases = [
            ('b', Action::ToggleExplorer),
            ('r', Action::Recent),
            ('o', Action::OpenFolder),
            ('g', Action::Clone),
        ];
        for (c, want) in cases {
            // Explorer focus, even when a PTY runs.
            assert_eq!(r(Key::Char(c), CTRL, Focus::Explorer, Tab::Claude, true), want);
            // Non-PTY tabs.
            assert_eq!(r(Key::Char(c), CTRL, Focus::Pane, Tab::Agents, false), want);
            // Ended sessions.
            assert_eq!(r(Key::Char(c), CTRL, Focus::Pane, Tab::Claude, false), want);
            assert_eq!(r(Key::Char(c), CTRL, Focus::Pane, Tab::Shell, false), want);
        }
    }

    #[test]
    fn pty_gets_ordinary_keys_paste_and_unknown_sequences() {
        assert_eq!(r(Key::Char('a'), NONE, Focus::Pane, Tab::Claude, true), Action::ToPty);
        assert_eq!(r(Key::Esc, NONE, Focus::Pane, Tab::Claude, true), Action::ToPty);
        assert_eq!(r(Key::Esc, NONE, Focus::Pane, Tab::Shell, true), Action::ToPty);
        assert_eq!(r(Key::Enter, NONE, Focus::Pane, Tab::Shell, true), Action::ToPty);
        let paste = InputEvent::Paste { text: "x".into(), raw: vec![] };
        assert_eq!(route(&paste, Focus::Pane, Tab::Claude, true), Action::PtyPaste);
        assert_eq!(route(&paste, Focus::Explorer, Tab::Claude, true), Action::Ignore);
        assert_eq!(route(&paste, Focus::Pane, Tab::Fun, false), Action::Ignore);
        let other = InputEvent::Other(vec![0x1b, b'[', b'Z']);
        assert_eq!(route(&other, Focus::Pane, Tab::Claude, true), Action::ToPty);
        assert_eq!(route(&other, Focus::Pane, Tab::Agents, false), Action::Ignore);
    }

    #[test]
    fn shift_page_keys_scroll_the_pty() {
        assert_eq!(r(Key::PageUp, SHIFT, Focus::Pane, Tab::Claude, true), Action::PtyPage(true));
        assert_eq!(r(Key::PageDown, SHIFT, Focus::Pane, Tab::Shell, true), Action::PtyPage(false));
        assert_eq!(r(Key::PageUp, NONE, Focus::Pane, Tab::Claude, true), Action::ToPty);
    }

    #[test]
    fn explorer_keys() {
        let e = |k, m| r(k, m, Focus::Explorer, Tab::Claude, true);
        assert_eq!(e(Key::Up, NONE), Action::Explorer(ExplorerKey::Up));
        assert_eq!(e(Key::Char('k'), NONE), Action::Explorer(ExplorerKey::Up));
        assert_eq!(e(Key::Down, NONE), Action::Explorer(ExplorerKey::Down));
        assert_eq!(e(Key::Char('j'), NONE), Action::Explorer(ExplorerKey::Down));
        assert_eq!(e(Key::PageUp, NONE), Action::Explorer(ExplorerKey::PageUp));
        assert_eq!(e(Key::PageDown, NONE), Action::Explorer(ExplorerKey::PageDown));
        assert_eq!(e(Key::Enter, NONE), Action::Explorer(ExplorerKey::Enter));
        assert_eq!(e(Key::Left, NONE), Action::Explorer(ExplorerKey::Left));
        assert_eq!(e(Key::Char('h'), NONE), Action::Explorer(ExplorerKey::Left));
        assert_eq!(e(Key::Right, NONE), Action::Explorer(ExplorerKey::Right));
        assert_eq!(e(Key::Char('l'), NONE), Action::Explorer(ExplorerKey::Right));
        assert_eq!(e(Key::Char('r'), NONE), Action::Explorer(ExplorerKey::Refresh));
        assert_eq!(e(Key::Esc, NONE), Action::FocusPane);
        assert_eq!(e(Key::Char('x'), NONE), Action::Ignore);
        assert_eq!(e(Key::Char('j'), ALT), Action::Ignore);
    }

    #[test]
    fn esc_and_enter_on_non_pty_and_ended_tabs() {
        for t in [Tab::Fun, Tab::Shell] {
            assert_eq!(r(Key::Esc, NONE, Focus::Pane, t, false), Action::GoTab(Tab::Claude));
        }
        // Esc on the Claude tab goes to the PTY while it runs, nowhere once ended.
        assert_eq!(r(Key::Esc, NONE, Focus::Pane, Tab::Claude, true), Action::ToPty);
        assert_eq!(r(Key::Esc, NONE, Focus::Pane, Tab::Claude, false), Action::Ignore);
        // Enter restarts an ended session, and does nothing on tabs without a PTY.
        assert_eq!(r(Key::Enter, NONE, Focus::Pane, Tab::Claude, false), Action::Restart);
        assert_eq!(r(Key::Enter, NONE, Focus::Pane, Tab::Shell, false), Action::Restart);
        assert_eq!(r(Key::Enter, NONE, Focus::Pane, Tab::Fun, false), Action::Ignore);
    }

    #[test]
    fn agents_and_bg_tabs_get_their_own_keys() {
        for t in [Tab::Agents, Tab::Bg, Tab::Review] {
            for k in [Key::Char('x'), Key::Esc, Key::Tab, Key::Enter, Key::Up, Key::Char('/')] {
                assert_eq!(r(k, NONE, Focus::Pane, t, false), Action::TabKey(k, NONE), "{k:?} on {t:?}");
            }
            assert_eq!(r(Key::BackTab, SHIFT, Focus::Pane, t, false), Action::TabKey(Key::BackTab, SHIFT));
            // Explorer focus and the always-nook chords still win.
            assert_eq!(r(Key::Char('x'), NONE, Focus::Explorer, t, false), Action::Ignore);
            assert_eq!(r(Key::Char('1'), ALT, Focus::Pane, t, false), Action::GoTab(Tab::Claude));
            assert_eq!(r(Key::Char('b'), CTRL, Focus::Pane, t, false), Action::ToggleExplorer);
            let paste = InputEvent::Paste { text: "x".into(), raw: vec![] };
            assert_eq!(route(&paste, Focus::Pane, t, false), Action::TabPaste);
            assert_eq!(route(&paste, Focus::Explorer, t, false), Action::Ignore);
        }
        // Other non-PTY tabs keep ignoring plain keys.
        assert_eq!(r(Key::Char('x'), NONE, Focus::Pane, Tab::Fun, false), Action::Ignore);
        // Ctrl+Enter (LF) reaches the review commit box.
        assert_eq!(r(Key::Enter, CTRL, Focus::Pane, Tab::Review, false), Action::TabKey(Key::Enter, CTRL));
    }

    #[test]
    fn mouse_resize_focus_events() {
        let m = InputEvent::Mouse { ev: MouseEvent { kind: MouseKind::Move, col: 0, row: 0, mods: NONE }, raw: vec![] };
        assert_eq!(route(&m, Focus::Pane, Tab::Claude, true), Action::Mouse);
        let rs = InputEvent::Resize { cols: 1, rows: 1 };
        assert_eq!(route(&rs, Focus::Pane, Tab::Claude, true), Action::Ignore);
        assert_eq!(route(&InputEvent::Focus(true), Focus::Pane, Tab::Claude, true), Action::Ignore);
    }
}
