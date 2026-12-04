//! Turns events into state changes: palette commands, routed key actions, input and the
//! worker events.

use std::sync::atomic::Ordering;

use ratatui::layout::Rect;

use super::keys::{self, Action};
use super::palette::{Command, Outcome, Palette};
use super::session::GIT_EVERY;
use super::tabs::Tab;
use super::{App, AppEvent};
use crate::input::{InputEvent, Key};
use crate::screens::Screen;

impl App {
    pub(super) fn run_command(&mut self, cmd: Command) {
        match cmd {
            Command::Go(t) => self.go_tab(t),
            Command::ToggleExplorer => self.toggle_explorer(),
            Command::ToggleSide => self.toggle_side(),
            Command::FocusExplorer => self.focus_explorer(),
            Command::RefreshExplorer => self.explorer.refresh(),
            Command::RestartClaude => {
                self.go_tab(Tab::Claude);
                self.spawn_claude();
            }
            Command::Peek => self.toggle_peek(),
            Command::ToggleNotify => self.toggle_notify(),
            Command::Recent => self.open_overlay(Screen::Launcher),
            Command::OpenFolder => self.open_overlay(Screen::Folders),
            Command::Clone => self.open_overlay(Screen::Repos),
            Command::Time => self.open_overlay(Screen::Time),
            Command::Setup => self.flash("setup arrives in Phase 7"),
            Command::Quit => self.quit = true,
        }
    }

    /// The pane with the keyboard, jumped back to the live screen first.
    fn live_pane(&mut self) -> Option<&mut crate::pty::PtyPane> {
        let p = self.pane_mut()?;
        if p.scrolled() > 0 {
            p.scroll_lines(i32::MIN / 2);
        }
        Some(p)
    }

    fn run_action(&mut self, action: Action, ev: &InputEvent) {
        match action {
            Action::Ignore => {}
            Action::Palette => self.palette = Some(Palette::default()),
            Action::Quit => self.quit = true,
            Action::GoTab(t) => self.go_tab(t),
            Action::ToggleShell => self.toggle_shell(),
            Action::ToggleSide => self.toggle_side(),
            Action::ToggleExplorer => self.toggle_explorer(),
            Action::Recent => self.run_command(Command::Recent),
            Action::OpenFolder => self.run_command(Command::OpenFolder),
            Action::Clone => self.run_command(Command::Clone),
            Action::FocusPane => self.focus = keys::Focus::Pane,
            Action::Restart => self.restart_current(),
            Action::Explorer(k) => self.explorer_key(k),
            Action::Peek => self.toggle_peek(),
            Action::TabKey(key, mods) => match self.tab {
                Tab::Agents => self.agents_key(key, mods),
                Tab::Bg => self.bg_key(key, mods),
                Tab::Review => self.review_key(key, mods),
                Tab::Fun => self.fun_key(key, mods),
                _ => {}
            },
            Action::TabPaste => {
                if let InputEvent::Paste { text, .. } = ev {
                    match self.tab {
                        Tab::Agents => self.agents_paste(text),
                        Tab::Bg => self.bg_paste(text),
                        Tab::Review => self.review_paste(text),
                        Tab::Fun => self.fun_paste(text),
                        _ => {}
                    }
                }
            }
            Action::Mouse => {
                if let InputEvent::Mouse { ev, .. } = ev {
                    self.on_mouse(*ev);
                }
            }
            Action::ToPty => {
                if let (InputEvent::Key { raw, .. } | InputEvent::Other(raw), Some(p)) = (ev, self.live_pane()) {
                    p.write(raw);
                }
            }
            Action::PtyPaste => {
                if let (InputEvent::Paste { text, raw }, Some(p)) = (ev, self.live_pane()) {
                    if p.bracketed_paste() {
                        p.write(raw);
                    } else {
                        p.write(text.replace("\r\n", "\r").replace('\n', "\r").as_bytes());
                    }
                }
            }
            Action::PtyPage(up) => {
                if let (InputEvent::Key { raw, .. }, Some(p)) = (ev, self.pane_mut()) {
                    p.page(up, raw);
                }
            }
        }
    }

    /// While the palette is open it takes every key; Ctrl+P closes it and Ctrl+Q quits.
    fn palette_input(&mut self, ev: &InputEvent) {
        let Some(p) = self.palette.as_mut() else { return };
        match ev {
            InputEvent::Key { key, mods, .. } => {
                if mods.ctrl && !mods.alt {
                    match key {
                        Key::Char('p' | 'P') => self.palette = None,
                        Key::Char('q' | 'Q') => self.quit = true,
                        _ => {}
                    }
                    return;
                }
                match p.key(*key, *mods) {
                    Outcome::None => {}
                    Outcome::Close => self.palette = None,
                    Outcome::Run(cmd) => {
                        self.palette = None;
                        self.run_command(cmd);
                    }
                }
            }
            InputEvent::Paste { text, .. } => p.paste(text),
            _ => {}
        }
    }

    pub(super) fn on_input(&mut self, ev: InputEvent) {
        if matches!(ev, InputEvent::Key { .. } | InputEvent::Paste { .. }) {
            self.track.key(chrono::Utc::now().timestamp());
        }
        if let InputEvent::Resize { cols, rows } = ev {
            self.relayout(Rect::new(0, 0, cols, rows));
        } else if let InputEvent::Focus(f) = ev {
            self.notify.focused = f;
        } else if self.overlay.is_some() {
            self.overlay_input(&ev);
        } else if self.palette.is_some() {
            self.palette_input(&ev);
        } else {
            if self.peek {
                match &ev {
                    InputEvent::Key { key, mods, .. } if self.peek_key(*key, *mods) => return,
                    InputEvent::Paste { .. } | InputEvent::Other(_) => return,
                    _ => {}
                }
            }
            let running = self.pty_running();
            let action = keys::route(&ev, self.focus, self.tab, running);
            self.run_action(action, &ev);
        }
    }

    pub(super) fn on_event(&mut self, ev: AppEvent) {
        match ev {
            AppEvent::Input(i) => self.on_input(i),
            AppEvent::PtyOutput => self.pending.store(false, Ordering::Release),
            AppEvent::Tick { n, stats, branch } => {
                self.track.tick(chrono::Utc::now().timestamp());
                self.stats = Some(stats);
                if let Some(b) = branch {
                    self.git_branch = b;
                }
                if n > 0 && n % GIT_EVERY == 0 {
                    self.explorer.refresh_git();
                }
            }
            AppEvent::ShellVersion(label) => self.shell_label = label,
            AppEvent::Session(st) => self.on_session_state(*st),
            AppEvent::Git(g) => {
                self.live.git = g;
                self.review_nudge();
            }
            AppEvent::Mcp(m) => self.live.mcp = Some(m),
            AppEvent::Bg(procs) => {
                self.live.on_bg(procs);
                self.sync_bg_selection();
            }
            AppEvent::BgLog { id, reset, entries } => self.live.on_bg_log(id, reset, entries),
            AppEvent::Review(r) => self.on_review_loaded(r),
            AppEvent::ReviewDone(d) => self.on_review_done(d),
            AppEvent::Screen(ev) => self.on_screen_event(ev),
        }
    }
}
