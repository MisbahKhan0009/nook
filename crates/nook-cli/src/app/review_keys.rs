//! Review tab keys and actions: file and line cursor, approve, revert, notes, send, commit.

use std::time::{Duration, Instant};

use super::agents_keys::one_line;
use super::review_worker::{self, ReviewDone};
use super::tabs::Tab;
use super::App;
use crate::ingest::SessionState;
use crate::input::{Key, Mods};
use crate::review::apply::{can_revert, check_revert, hunk_patch};
use crate::review::commit::{clean_message, draft_request, extract_draft, paths_for};
use crate::review::diff::FileDiff;
use crate::review::{ReviewState, notes_prompt};

/// A change in the repo reloads the diff this long after the last nudge.
pub const RELOAD_DEBOUNCE: Duration = Duration::from_millis(500);
/// Rows the diff box is assumed to lose to the header and the commit box.
const CHROME_ROWS: usize = 12;
/// Rows a wheel notch moves.
const WHEEL_ROWS: i32 = 3;

impl App {
    fn review_page(&self) -> usize {
        usize::from(self.layout.center.height).saturating_sub(CHROME_ROWS).max(3)
    }

    /// Open the approvals file once.
    pub(super) fn review_ensure_state(&mut self) {
        if self.review.state.is_none() {
            self.review.state = Some(ReviewState::open_default(&self.root));
        }
    }

    /// Load the diff in a worker; one load at a time (a request meanwhile runs after it).
    pub(super) fn start_review_load(&mut self) {
        self.review.reload_at = None;
        if self.headless {
            return;
        }
        self.review_ensure_state();
        if self.review.loading {
            self.review.reload_again = true;
            return;
        }
        self.review.loading = true;
        review_worker::load(&self.tx, self.root.clone(), self.review.ignore_ws);
    }

    /// The repo changed: reload shortly (the tab keeps its badge current even when hidden).
    pub(super) fn review_nudge(&mut self) {
        if self.review.reload_at.is_none() {
            self.review.reload_at = Some(Instant::now() + RELOAD_DEBOUNCE);
        }
    }

    pub(super) fn on_review_loaded(&mut self, r: Result<Vec<FileDiff>, String>) {
        self.review.loading = false;
        self.review_ensure_state();
        match r {
            Ok(files) => {
                self.review.load_error = None;
                self.review.set_files(files);
            }
            Err(e) => {
                if self.tab == Tab::Review && self.review.load_error.as_ref() != Some(&e) {
                    self.flash(e.lines().next().unwrap_or("could not read the diff").to_string());
                }
                self.review.load_error = Some(e);
                self.review.set_files(Vec::new());
            }
        }
        if std::mem::take(&mut self.review.reload_again) {
            self.start_review_load();
        }
    }

    pub(super) fn on_review_done(&mut self, d: ReviewDone) {
        self.review.busy = false;
        match d {
            ReviewDone::Reverted(Ok(())) => {
                self.review.status = None;
                self.flash("hunk reverted");
            }
            ReviewDone::Reverted(Err(e)) => self.review.status = Some((e, true)),
            ReviewDone::Committed { result: Ok(hash), pushed } => {
                self.review.commit_text.clear();
                self.review.commit_focus = false;
                let tail = match pushed {
                    None => "P to push".to_string(),
                    Some(Ok(())) => "pushed".to_string(),
                    Some(Err(e)) => format!("push failed: {e}"),
                };
                self.review.status = Some((format!("committed {hash} · {tail}"), false));
            }
            ReviewDone::Committed { result: Err(e), .. } => self.review.status = Some((e, true)),
            ReviewDone::Pushed(Ok(())) => self.review.status = Some(("pushed".into(), false)),
            ReviewDone::Pushed(Err(e)) => self.review.status = Some((e, true)),
        }
        self.start_review_load();
    }

    /// A new session state: when a Stop arrives after the draft was asked for, its message fills the box.
    pub(super) fn review_draft_from(&mut self, st: &SessionState) {
        let r = &mut self.review;
        let later = st.last_stop_ms.is_some_and(|s| Some(s) > r.draft_base);
        // Only the Stop that answers the draft request: if Claude was busy when `d` was
        // pressed, the earlier turn's Stop must not fill the box.
        let ask: String = draft_request().chars().take(24).collect();
        let answered = st.prompts.last().is_some_and(|p| p.done && p.head.starts_with(&ask));
        if r.drafting && later && answered {
            if let Some(m) = st.last_assistant_message.as_deref() {
                r.commit_text = extract_draft(m);
                r.drafting = false;
                self.flash("commit draft ready");
            }
        }
    }

    pub(super) fn review_wheel(&mut self, up: bool) {
        let page = self.review_page();
        self.review.move_cursor(if up { -WHEEL_ROWS } else { WHEEL_ROWS }, page);
    }

    pub(super) fn review_key(&mut self, key: Key, m: Mods) {
        if m.alt {
            return;
        }
        if self.review.commit_focus {
            return self.commit_box_key(key, m);
        }
        if m.ctrl {
            return;
        }
        if self.review.confirm.is_some() {
            let yes = matches!(key, Key::Char('y' | 'Y'));
            if let Some((path, hunk)) = self.review.confirm.take().filter(|_| yes) {
                self.run_revert(&path, hunk);
            }
            return;
        }
        if self.review.note_input.is_some() {
            return self.note_key(key);
        }
        let page = self.review_page();
        match key {
            Key::Up => self.review.select_file(-1),
            Key::Down => self.review.select_file(1),
            Key::Char('j') => self.review.move_cursor(1, page),
            Key::Char('k') => self.review.move_cursor(-1, page),
            Key::PageDown => self.review.move_cursor(page as i32, page),
            Key::PageUp => self.review.move_cursor(-(page as i32), page),
            Key::Char(']') => self.review.jump_hunk(true, page),
            Key::Char('[') => self.review.jump_hunk(false, page),
            Key::Char('a') => self.approve_selected(),
            Key::Char('x') => self.ask_revert(),
            Key::Char('n') => self.start_note(),
            Key::Char('S') => self.send_notes(),
            Key::Char('P') => self.push_now(),
            Key::Char('u') => {
                self.review.split = !self.review.split;
                self.review.rebuild_rows();
            }
            Key::Char('w') => {
                self.review.ignore_ws = !self.review.ignore_ws;
                self.start_review_load();
            }
            Key::Char('c') | Key::Tab => self.review.commit_focus = true,
            Key::Char('d') => self.ask_draft(),
            Key::Esc => self.go_tab(Tab::Claude),
            _ => {}
        }
    }

    fn approve_selected(&mut self) {
        match self.review.toggle_approve() {
            Some(true) => self.flash("file approved"),
            Some(false) => self.flash("approval removed"),
            None => {}
        }
    }

    fn ask_revert(&mut self) {
        let (Some(file), Some(h)) = (self.review.selected_file(), self.review.cursor_hunk()) else {
            return self.flash("no hunk under the cursor");
        };
        let Some(hunk) = file.hunks.get(h) else { return };
        let path = file.path.clone();
        let check = can_revert(file).and_then(|()| check_revert(&self.root, &hunk_patch(file, hunk)));
        match check {
            Ok(()) => self.review.confirm = Some((path, h)),
            Err(e) => {
                let msg = format!("{e:#}");
                self.flash(msg.lines().next().unwrap_or("cannot revert this hunk").to_string());
                self.review.status = Some((msg, true));
            }
        }
    }

    fn run_revert(&mut self, path: &str, hunk: usize) {
        let file = self.review.files.iter().find(|f| f.path == path).cloned();
        let Some((file, hunk)) = file.and_then(|f| f.hunks.get(hunk).cloned().map(|h| (f, h))) else {
            return self.flash("that hunk is gone: the diff changed");
        };
        self.review.busy = true;
        review_worker::revert(&self.tx, self.root.clone(), file, hunk);
    }

    fn start_note(&mut self) {
        match self.review.rows.get(self.review.cursor) {
            Some(r) if r.target.is_some() => self.review.note_input = Some(String::new()),
            _ => self.flash("put the cursor on a line to add a note"),
        }
    }

    fn note_key(&mut self, key: Key) {
        let Some(buf) = self.review.note_input.as_mut() else { return };
        match key {
            Key::Esc => self.review.note_input = None,
            Key::Backspace => {
                buf.pop();
            }
            Key::Char(c) if !c.is_control() => buf.push(c),
            Key::Enter => self.save_note(),
            _ => {}
        }
    }

    fn save_note(&mut self) {
        let text = self.review.note_input.take().unwrap_or_default();
        let line = self.review.rows.get(self.review.cursor).and_then(|r| r.target);
        let path = self.review.selected_file().map(|f| f.path.clone());
        if let (Some(line), Some(path), Some(st)) = (line, path, self.review.state.as_mut()) {
            if st.add_note(&path, line, &text).is_some() {
                self.review.rebuild_rows();
                self.flash("note queued · S sends it to Claude");
            }
        }
    }

    /// `S`: type every queued note into Claude as one prompt and submit it.
    fn send_notes(&mut self) {
        let prompt = notes_prompt(self.review.state.iter().flat_map(|s| s.queued()));
        if prompt.is_empty() {
            return self.flash("no queued notes");
        }
        if self.type_into_claude(&prompt) && self.claude_write(b"\r") {
            if let Some(st) = self.review.state.as_mut() {
                st.mark_sent();
            }
            self.review.rebuild_rows();
            self.go_tab(Tab::Claude);
            self.flash("notes sent to Claude");
        } else {
            self.flash("Claude is not running: notes stay queued");
        }
    }

    /// `d`: ask Claude for a commit message; the next Stop fills the box.
    fn ask_draft(&mut self) {
        if self.type_into_claude(draft_request()) && self.claude_write(b"\r") {
            self.review.drafting = true;
            self.review.draft_base = self.live.session.as_ref().and_then(|s| s.last_stop_ms);
            self.flash("asked Claude for a commit message");
        } else {
            self.flash("Claude is not running");
        }
    }

    fn push_now(&mut self) {
        if self.review.busy {
            return self.flash("busy: wait for the last action");
        }
        self.review.busy = true;
        self.review.status = Some(("pushing…".into(), false));
        review_worker::push_job(&self.tx, self.root.clone());
    }

    fn commit_box_key(&mut self, key: Key, m: Mods) {
        match key {
            Key::Esc => self.review.commit_focus = false,
            // Ctrl+Enter arrives as LF (Ctrl+J): the parser reports it as Enter + ctrl.
            Key::Enter | Key::Char('j' | 'J') if m.ctrl => self.start_commit(m.shift),
            Key::Enter if !m.ctrl => self.review.commit_text.push('\n'),
            Key::Backspace => {
                self.review.commit_text.pop();
            }
            Key::Char(c) if !m.ctrl && !c.is_control() => self.review.commit_text.push(c),
            _ => {}
        }
    }

    /// Text pasted into the note line or the commit box.
    pub(super) fn review_paste(&mut self, text: &str) {
        if self.review.commit_focus {
            self.review.commit_text.push_str(&text.replace("\r\n", "\n").replace('\r', "\n"));
        } else if let Some(n) = self.review.note_input.as_mut() {
            n.push_str(&one_line(text));
        }
    }

    fn start_commit(&mut self, and_push: bool) {
        if self.review.busy {
            return self.flash("busy: wait for the last action");
        }
        let err = |s: &str| Some((s.to_string(), true));
        let refs: Vec<&FileDiff> =
            self.review.files.iter().zip(&self.review.reviewed).filter(|(_, r)| **r).map(|(f, _)| f).collect();
        let msg = clean_message(&self.review.commit_text);
        if refs.is_empty() {
            self.review.status = err("nothing to commit: approve files with a first");
        } else if msg.is_empty() {
            self.review.status = err("write a commit message first (d asks Claude for a draft)");
        } else {
            let paths = paths_for(&refs);
            self.review.busy = true;
            self.review.status = Some(("committing…".into(), false));
            review_worker::commit_job(&self.tx, self.root.clone(), paths, msg, and_push);
        }
    }
}
