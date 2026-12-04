//! The launcher, folder browser, repos and time screens as a full-screen overlay, and
//! opening a picked folder in a new Windows Terminal tab.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use super::{App, AppEvent};
use crate::input::InputEvent;
use crate::screens::{Env, Host, Outcome, Screen, ScreenEvent, same_dir};

/// `wt -w 0 nt -d <dir> "<exe>" "<dir>"`: a new tab of this window running nook in `dir`.
pub(super) fn wt_command(exe: &Path, dir: &Path) -> Command {
    let mut c = Command::new("wt");
    c.args(["-w", "0", "nt", "-d"]).arg(dir).arg(exe).arg(dir);
    c
}

impl App {
    /// Real files and `gh`, or an inert environment in headless mode.
    fn screens_env(&self) -> Env {
        if self.headless {
            return Env::inert();
        }
        let tx = self.tx.clone();
        let notify = Arc::new(move |e: ScreenEvent| {
            let _ = tx.send(AppEvent::Screen(e));
        });
        Env::real(&self.cfg, Some(self.root.clone()), notify)
    }

    pub(super) fn open_overlay(&mut self, screen: Screen) {
        self.palette = None;
        self.peek = false;
        let env = self.screens_env();
        self.overlay = Some(Host::new(env, screen));
    }

    /// Keys and paste go to the overlay; everything else is ignored while it is open.
    pub(super) fn overlay_input(&mut self, ev: &InputEvent) {
        let Some(host) = self.overlay.as_mut() else { return };
        let out = match ev {
            InputEvent::Key { key, mods, .. } => host.key(*key, *mods),
            InputEvent::Paste { text, .. } => host.paste(text),
            _ => Outcome::None,
        };
        self.overlay_outcome(out);
    }

    pub(super) fn on_screen_event(&mut self, ev: ScreenEvent) {
        let Some(host) = self.overlay.as_mut() else { return };
        let out = host.on_event(ev);
        self.overlay_outcome(out);
    }

    pub(super) fn overlay_outcome(&mut self, out: Outcome) {
        match out {
            Outcome::None => {}
            Outcome::Close => self.overlay = None,
            Outcome::Quit => self.quit = true,
            Outcome::Open(dir) => self.open_workspace(&dir),
        }
    }

    /// Close the overlay; open `dir` in a new tab unless it is this workspace.
    fn open_workspace(&mut self, dir: &Path) {
        self.overlay = None;
        if self.headless || same_dir(dir, &self.root) {
            return;
        }
        let spawned = std::env::current_exe()
            .map_err(|e| e.to_string())
            .and_then(|exe| wt_command(&exe, dir).spawn().map(drop).map_err(|e| e.to_string()));
        match spawned {
            Ok(()) => self.flash("opened in a new tab"),
            Err(e) => self.flash(format!("could not open a new tab: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Mutex, mpsc};

    use ratatui::layout::Rect;

    use super::super::palette::{Command, Palette};
    use super::*;
    use crate::github::gh::fake::FakeGh;
    use crate::input::{Key, Mods};
    use crate::screens::tools::fake::FakeTools;

    const NONE: Mods = Mods { ctrl: false, alt: false, shift: false };
    const CTRL: Mods = Mods { ctrl: true, alt: false, shift: false };

    fn app() -> (App, tempfile::TempDir) {
        let d = tempfile::tempdir().unwrap();
        let (tx, _rx) = mpsc::channel();
        (App::new(d.path().to_path_buf(), Vec::new(), tx, true), d)
    }

    fn press(a: &mut App, key: Key, mods: Mods) {
        a.on_input(InputEvent::Key { key, mods, raw: vec![] });
    }

    fn screen(a: &App) -> Option<Screen> {
        a.overlay.as_ref().map(Host::screen)
    }

    #[test]
    fn ctrl_keys_open_the_overlays_when_no_pty_has_focus() {
        let (mut a, _d) = app();
        // Headless: no PTY is running, so these are nook's.
        for (c, want) in [('r', Screen::Launcher), ('o', Screen::Folders), ('g', Screen::Repos)] {
            press(&mut a, Key::Char(c), CTRL);
            assert_eq!(screen(&a), Some(want), "ctrl+{c}");
            press(&mut a, Key::Esc, NONE);
            assert!(a.overlay.is_none(), "Esc closes {want:?}");
        }
    }

    #[test]
    fn the_palette_opens_time_launcher_folders_and_repos() {
        for (filter, cmd, want) in [
            ("time", Command::Time, Screen::Time),
            ("launcher", Command::Recent, Screen::Launcher),
            ("open folder", Command::OpenFolder, Screen::Folders),
            ("github repos", Command::Clone, Screen::Repos),
        ] {
            let mut p = Palette::default();
            p.filter = filter.into();
            assert_eq!(p.filtered().first().map(|i| i.cmd), Some(cmd), "{filter}");
            let (mut a, _d) = app();
            a.run_command(cmd);
            assert_eq!(screen(&a), Some(want));
        }
        // Through the keys: Ctrl+P, type, Enter.
        let (mut a, _d) = app();
        press(&mut a, Key::Char('p'), CTRL);
        for c in "time".chars() {
            press(&mut a, Key::Char(c), NONE);
        }
        press(&mut a, Key::Enter, NONE);
        assert_eq!(screen(&a), Some(Screen::Time));
        assert!(a.palette.is_none());
    }

    #[test]
    fn the_overlay_gets_every_key_except_ctrl_q() {
        let (mut a, _d) = app();
        a.open_overlay(Screen::Time);
        press(&mut a, Key::Char('m'), NONE);
        press(&mut a, Key::Char('p'), CTRL);
        press(&mut a, Key::Char('1'), Mods { alt: true, ..NONE });
        assert!(a.palette.is_none() && screen(&a) == Some(Screen::Time), "the palette and tab keys stay out");
        assert!(!a.quit);
        press(&mut a, Key::Char('q'), CTRL);
        assert!(a.quit);
    }

    #[test]
    fn opening_the_current_root_just_closes_and_another_folder_does_not_spawn_when_headless() {
        let (mut a, d) = app();
        a.open_overlay(Screen::Launcher);
        a.overlay_outcome(Outcome::Open(d.path().to_path_buf()));
        assert!(a.overlay.is_none() && a.message.is_none());
        a.open_overlay(Screen::Launcher);
        a.overlay_outcome(Outcome::Open(d.path().join("elsewhere")));
        assert!(a.overlay.is_none() && a.message.is_none(), "no wt in headless mode");
    }

    #[test]
    fn the_new_tab_command_is_wt_nt_with_the_folder_and_this_exe() {
        let c = wt_command(Path::new("C:\\bin\\nook.exe"), Path::new("D:\\p\\demo"));
        assert_eq!(c.get_program(), "wt");
        let args: Vec<_> = c.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(args, ["-w", "0", "nt", "-d", "D:\\p\\demo", "C:\\bin\\nook.exe", "D:\\p\\demo"]);
    }

    #[test]
    fn worker_events_reach_the_overlay_and_a_finished_clone_closes_it() {
        let (mut a, d) = app();
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let mut env = Env::inert();
        env.clone_dir = d.path().join("clones");
        env.tools = std::sync::Arc::new(FakeTools::new(FakeGh::new()));
        env.notify = std::sync::Arc::new(move |e| {
            let _ = tx.lock().unwrap().send(e);
        });
        a.overlay = Some(Host::new(env, Screen::Launcher));
        a.on_input(InputEvent::Paste { text: "https://github.com/alice/tool".into(), raw: vec![] });
        assert!(a.overlay.is_some(), "still cloning");
        while a.overlay.is_some() {
            let ev = rx.recv_timeout(std::time::Duration::from_secs(10)).expect("worker event");
            a.on_event(AppEvent::Screen(ev));
        }
        assert!(a.message.is_none(), "headless: no new tab was spawned");
        // Events that arrive after the overlay closed are dropped.
        a.on_event(AppEvent::Screen(ScreenEvent::Locals(Default::default())));
    }

    #[test]
    fn the_overlay_draws_over_the_workspace() {
        let (mut a, _d) = app();
        a.open_overlay(Screen::Launcher);
        let mut buf = ratatui::buffer::Buffer::empty(Rect::new(0, 0, 120, 34));
        assert!(super::super::view::draw(&mut a, &mut buf).is_none());
        let all: String = (0..34).flat_map(|y| (0..120).map(move |x| (x, y))).map(|(x, y)| buf[(x, y)].symbol().to_string()).collect();
        assert!(all.contains("no workspace open") && !all.contains("EXPLORER"));
    }
}
