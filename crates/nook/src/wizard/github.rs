//! The GitHub step: reading accounts, the device sign-in worker, copy and reopen, and the
//! clone-folder text field.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::{GhInfo, LoginState, WizEvent, Wizard};
use crate::app::clip;
use crate::input::{Key, Mods};
use crate::install::steps::github::{gh_accounts, parse_device_code};

pub const DEVICE_URL: &str = "https://github.com/login/device";

impl Wizard {
    /// Read the signed-in accounts on a worker.
    pub(crate) fn refresh_accounts(&mut self) {
        self.gh = GhInfo::Loading;
        let (sys, notify) = (self.env.sys.clone(), self.env.notify.clone());
        std::thread::spawn(move || notify(WizEvent::Accounts(gh_accounts(&*sys))));
    }

    /// `a`: run `gh auth login --web` on a worker, reading the one-time code from its output.
    pub(crate) fn start_login(&mut self) {
        if matches!(self.login, LoginState::Running { .. }) {
            return;
        }
        self.next_login += 1;
        let id = self.next_login;
        self.login = LoginState::Running { id, code: None, copied: false };
        self.cancel = Arc::new(AtomicBool::new(false));
        let (login, notify, cancel) = (self.env.login.clone(), self.env.notify.clone(), self.cancel.clone());
        std::thread::spawn(move || {
            let mut on_line = |line: &str| {
                if let Some(code) = parse_device_code(line) {
                    notify(WizEvent::LoginCode { id, code });
                }
            };
            let result = login.run(&mut on_line, &cancel).map_err(|e| format!("{e:#}"));
            if !cancel.load(Ordering::SeqCst) {
                notify(WizEvent::LoginDone { id, result });
            }
        });
    }

    /// Stop a sign-in in progress (leaving the step, quitting, dropping the wizard).
    pub(crate) fn cancel_login(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        if matches!(self.login, LoginState::Running { .. }) {
            self.login = LoginState::Idle;
        }
    }

    /// `c`: the one-time code to the clipboard through the terminal (OSC 52).
    pub(crate) fn copy_code(&mut self) {
        if let LoginState::Running { code: Some(code), copied, .. } = &mut self.login {
            (self.env.write_raw)(&clip::osc52(code));
            *copied = true;
        }
    }

    /// `o`: open the device page again.
    pub(crate) fn open_browser(&self) {
        if matches!(self.login, LoginState::Running { .. }) {
            (self.env.open_url)(DEVICE_URL);
        }
    }

    fn clone_chars(&self) -> Vec<char> {
        self.clone_dir.chars().collect()
    }

    fn set_clone(&mut self, chars: &[char], cursor: usize) {
        self.clone_dir = chars.iter().collect();
        self.clone_cursor = cursor.min(chars.len());
    }

    pub(crate) fn insert_clone_char(&mut self, c: char) {
        let mut chars = self.clone_chars();
        let at = self.clone_cursor.min(chars.len());
        chars.insert(at, c);
        self.set_clone(&chars, at + 1);
    }

    /// Keys while the clone-folder field has focus.
    pub(crate) fn input_key(&mut self, key: Key, mods: Mods) {
        let mut chars = self.clone_chars();
        let at = self.clone_cursor.min(chars.len());
        match key {
            Key::Enter | Key::Tab | Key::Esc => self.focus_input = false,
            Key::Char(c) if !mods.ctrl && !mods.alt => self.insert_clone_char(c),
            Key::Backspace if at > 0 => {
                chars.remove(at - 1);
                self.set_clone(&chars, at - 1);
            }
            Key::Delete if at < chars.len() => {
                chars.remove(at);
                self.set_clone(&chars, at);
            }
            Key::Left => self.clone_cursor = at.saturating_sub(1),
            Key::Right => self.clone_cursor = (at + 1).min(chars.len()),
            Key::Home => self.clone_cursor = 0,
            Key::End => self.clone_cursor = chars.len(),
            _ => {}
        }
    }
}
