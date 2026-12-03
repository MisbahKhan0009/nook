//! Bg tab keys, the peek overlay and the mouse wheel for the output.

use super::agents_keys::one_line;
use super::bg_model::{find_match, plain_text, selected_index, send_text};
use super::tabs::Tab;
use super::{App, clip};
use crate::bg::store::{self, BgProc, BgState};
use crate::input::{Key, Mods};
use crate::paths;

/// Lines a wheel notch or an arrow-less scroll moves.
const WHEEL_LINES: i64 = 3;

impl App {
    /// The selected process, with whether it is running.
    fn bg_selected_proc(&self) -> Option<(BgProc, bool)> {
        let i = selected_index(&self.live.bg, &self.bg_ui);
        let p = self.live.bg.get(i)?;
        let alive = self.live.bg_alive.get(i).copied().unwrap_or(false);
        Some((p.clone(), p.state(alive) == BgState::Running))
    }

    /// Point the log tail at the selected process; a changed selection resets the view.
    pub(super) fn sync_bg_selection(&mut self) {
        let id = self.live.bg.get(selected_index(&self.live.bg, &self.bg_ui)).map(|p| p.id.clone());
        if self.live.select_bg(id) {
            self.bg_ui.reset_view();
        }
    }

    pub(super) fn bg_move(&mut self, delta: isize) {
        let n = self.live.bg.len();
        if n == 0 {
            return;
        }
        let i = selected_index(&self.live.bg, &self.bg_ui);
        let next = (i as isize + delta).rem_euclid(n as isize) as usize;
        self.bg_ui.sel_id = Some(self.live.bg[next].id.clone());
        self.sync_bg_selection();
    }

    /// Lines the output box shows at most (a safe estimate for paging).
    fn bg_rows(&self) -> usize {
        usize::from(self.layout.content.height.saturating_sub(8)).max(3)
    }

    /// Scroll the output by `delta` lines (negative = up). Leaves follow mode.
    pub(super) fn bg_scroll(&mut self, delta: i64) {
        let len = self.live.bg_lines.len();
        let rows = self.bg_rows();
        let ui = &mut self.bg_ui;
        if ui.follow {
            ui.scroll = len.saturating_sub(rows);
            ui.follow = false;
        }
        let max = len.saturating_sub(1) as i64;
        ui.scroll = (ui.scroll as i64 + delta).clamp(0, max.max(0)) as usize;
    }

    fn bg_toggle_follow(&mut self) {
        if self.bg_ui.follow {
            self.bg_scroll(0);
        } else {
            self.bg_ui.follow = true;
        }
    }

    /// Mouse wheel over the Bg tab's content.
    pub(super) fn bg_wheel(&mut self, up: bool) {
        self.bg_scroll(if up { -WHEEL_LINES } else { WHEEL_LINES });
    }

    pub(super) fn bg_key(&mut self, key: Key, m: Mods) {
        if m.ctrl || m.alt {
            return;
        }
        if self.bg_ui.confirm_kill {
            self.bg_ui.confirm_kill = false;
            if matches!(key, Key::Char('y' | 'Y')) {
                self.kill_selected();
            }
            return;
        }
        if self.bg_ui.attach.is_some() {
            return self.bg_attach_key(key);
        }
        if self.bg_ui.search_typing {
            return self.bg_search_key(key);
        }
        let page = self.bg_rows() as i64;
        match key {
            Key::Up => self.bg_move(-1),
            Key::Down => self.bg_move(1),
            Key::PageUp => self.bg_scroll(-page),
            Key::PageDown => self.bg_scroll(page),
            Key::End => self.bg_ui.follow = true,
            Key::Char('f') => self.bg_toggle_follow(),
            Key::Char('/') => {
                self.bg_ui.search.get_or_insert_with(String::new);
                self.bg_ui.search_typing = true;
            }
            Key::Char('n') => self.bg_jump(true),
            Key::Char('N') => self.bg_jump(false),
            Key::Char('a') => match self.bg_selected_proc() {
                Some((_, true)) => self.bg_ui.attach = Some(String::new()),
                _ => self.flash("attach needs a running process"),
            },
            Key::Char('s') => self.send_output_to_claude(),
            Key::Char('c') => self.copy_output(),
            Key::Char('k') => match self.bg_selected_proc() {
                Some((_, true)) => self.bg_ui.confirm_kill = true,
                _ => self.flash("that process is not running"),
            },
            Key::Esc if self.bg_ui.search.is_some() => self.bg_ui.search = None,
            Key::Esc => self.go_tab(Tab::Claude),
            _ => {}
        }
    }

    /// Text pasted into whichever Bg text box has the keyboard.
    pub(super) fn bg_paste(&mut self, text: &str) {
        let text = one_line(text);
        if let Some(a) = self.bg_ui.attach.as_mut() {
            a.push_str(&text);
        } else if self.bg_ui.search_typing {
            self.bg_ui.search.get_or_insert_with(String::new).push_str(&text);
        }
    }

    fn bg_search_key(&mut self, key: Key) {
        let ui = &mut self.bg_ui;
        match key {
            Key::Esc => (ui.search, ui.search_typing) = (None, false),
            Key::Enter => {
                ui.search_typing = false;
                if ui.search.as_deref() == Some("") {
                    ui.search = None;
                }
            }
            Key::Backspace => {
                if let Some(s) = ui.search.as_mut() {
                    s.pop();
                }
            }
            Key::Char(c) if !c.is_control() => ui.search.get_or_insert_with(String::new).push(c),
            _ => {}
        }
    }

    fn bg_attach_key(&mut self, key: Key) {
        match key {
            Key::Esc => self.bg_ui.attach = None,
            Key::Backspace => {
                if let Some(a) = self.bg_ui.attach.as_mut() {
                    a.pop();
                }
            }
            Key::Char(c) if !c.is_control() => {
                if let Some(a) = self.bg_ui.attach.as_mut() {
                    a.push(c);
                }
            }
            Key::Enter => self.send_attached_line(),
            _ => {}
        }
    }

    /// Enter while attached: queue the line (plus a newline) for the process's stdin.
    fn send_attached_line(&mut self) {
        let Some((p, true)) = self.bg_selected_proc() else {
            self.bg_ui.attach = None;
            return self.flash("process is not running");
        };
        let line = self.bg_ui.attach.take().unwrap_or_default();
        match store::send_input(&paths::bg_dir(), &p.id, &format!("{line}\n")) {
            Ok(()) => self.bg_ui.attach = Some(String::new()),
            Err(e) => self.flash(format!("could not send: {e}")),
        }
    }

    /// `n` / `N`: jump to the next / previous search match.
    fn bg_jump(&mut self, forward: bool) {
        let Some(term) = self.bg_ui.search.clone().filter(|t| !t.is_empty()) else {
            return self.flash("press / to search first");
        };
        match find_match(&self.live.bg_lines, &term, self.bg_ui.match_at, forward) {
            Some(i) => {
                self.bg_ui.match_at = Some(i);
                self.bg_ui.follow = false;
                self.bg_ui.scroll = i.saturating_sub(2);
            }
            None => self.flash("no match"),
        }
    }

    fn send_output_to_claude(&mut self) {
        let Some((p, _)) = self.bg_selected_proc() else { return self.flash("no process selected") };
        let text = send_text(&p.cmd, &self.live.bg_lines);
        if self.type_into_claude(&text) {
            self.go_tab(Tab::Claude);
            self.flash("output typed into Claude, press Enter to send");
        } else {
            self.flash("Claude is not running");
        }
    }

    fn copy_output(&mut self) {
        let n = self.live.bg_lines.len();
        if n == 0 {
            return self.flash("no output to copy");
        }
        if !self.headless {
            clip::copy(&plain_text(&self.live.bg_lines));
        }
        self.flash(format!("copied {n} lines"));
    }

    fn kill_selected(&mut self) {
        let Some((p, true)) = self.bg_selected_proc() else { return self.flash("that process is not running") };
        match store::kill(p.pid) {
            Ok(()) => self.flash("process killed"),
            Err(e) => self.flash(format!("{e}")),
        }
    }

    /// Open or close the peek overlay.
    pub(super) fn toggle_peek(&mut self) {
        self.peek = !self.peek;
        if self.peek {
            self.sync_bg_selection();
        }
    }

    /// Keys while the peek overlay is open. True when the event was used up; chords (ctrl or
    /// alt) go on to the normal routing so the palette, quit and tab switches still work.
    pub(super) fn peek_key(&mut self, key: Key, m: Mods) -> bool {
        if m.alt && key == Key::Char('`') {
            self.peek = false;
            return true;
        }
        if m.ctrl || m.alt {
            return false;
        }
        match key {
            Key::Esc => self.peek = false,
            Key::Up => self.bg_move(-1),
            Key::Down => self.bg_move(1),
            _ => {}
        }
        true
    }
}
