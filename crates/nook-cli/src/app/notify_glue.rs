//! Notifications: spot Stop / approval transitions in the session state, keep the in-app toasts
//! (max 3, 6 s each) and raise a native toast when nook's terminal is not focused.

use std::time::{Duration, Instant};

use ratatui::layout::{Position, Rect};
use serde_json::json;

use super::App;
use super::tabs::Tab;
use crate::ingest::SessionState;
use crate::notify::{self, Kind, Note, Notifier};
use crate::ui::{ToastKind, ToastView};

/// How long a toast stays.
pub const TOAST_FOR: Duration = Duration::from_secs(6);
/// Most toasts on screen; the oldest goes first.
pub const MAX_TOASTS: usize = 3;

pub struct Toast {
    pub id: u64,
    pub note: Note,
    born: Instant,
    expires: Instant,
}

pub struct NotifyUi {
    /// Runtime toggle (starts from `config.notify`).
    pub enabled: bool,
    /// nook's terminal has focus (focus reports); a native toast is only for the unfocused case.
    pub focused: bool,
    notifier: Notifier,
    /// Oldest first.
    pub toasts: Vec<Toast>,
    next_id: u64,
    /// Toast rects of the last draw (newest first) and the bottom-bar item, for clicks.
    pub hits: Vec<(Rect, u64)>,
    pub bar_hit: Option<Rect>,
    /// The first state of a Claude session only sets the baseline.
    primed: bool,
    last_stop: Option<i64>,
    was_waiting: bool,
}

impl Default for NotifyUi {
    fn default() -> Self {
        Self {
            enabled: true,
            focused: true,
            notifier: Notifier::new(),
            toasts: Vec::new(),
            next_id: 0,
            hits: Vec::new(),
            bar_hit: None,
            primed: false,
            last_stop: None,
            was_waiting: false,
        }
    }
}

impl NotifyUi {
    /// A new Claude session: its first state is a baseline again, not news.
    pub fn reset_baseline(&mut self) {
        (self.primed, self.last_stop, self.was_waiting) = (false, None, false);
    }

    /// Notes for what changed since the previous state; the first state gives none.
    pub fn detect(&mut self, project: &str, st: &SessionState, now_ms: i64) -> Vec<Note> {
        let mut out = Vec::new();
        if self.primed {
            if st.last_stop_ms.is_some() && st.last_stop_ms > self.last_stop {
                out.push(notify::from_stop(project, st.last_assistant_message.as_deref(), now_ms));
            }
            if st.needs_approval && !self.was_waiting {
                let payload = json!({"notification_type": "permission_prompt", "message": st.last_notification});
                out.extend(notify::from_notification(project, &payload, now_ms));
            }
        }
        (self.primed, self.last_stop, self.was_waiting) = (true, st.last_stop_ms, st.needs_approval);
        out
    }

    /// Add `note` as a toast when notifications are on and it passes the throttle.
    /// True when a native toast should be raised too.
    pub fn push(&mut self, note: Note, now: Instant) -> bool {
        if !self.enabled || !self.notifier.should_send(&note) {
            return false;
        }
        self.next_id += 1;
        self.toasts.push(Toast { id: self.next_id, note, born: now, expires: now + TOAST_FOR });
        if self.toasts.len() > MAX_TOASTS {
            self.toasts.remove(0);
        }
        !self.focused
    }

    /// Drop expired toasts; true when one went.
    pub fn sweep(&mut self, now: Instant) -> bool {
        let n = self.toasts.len();
        self.toasts.retain(|t| t.expires > now);
        self.toasts.len() != n
    }

    pub fn next_expiry(&self) -> Option<Instant> {
        self.toasts.iter().map(|t| t.expires).min()
    }

    /// The toasts newest first, with their ids in the same order.
    pub fn views(&self, now: Instant) -> (Vec<ToastView>, Vec<u64>) {
        self.toasts
            .iter()
            .rev()
            .map(|t| {
                let mins = now.saturating_duration_since(t.born).as_secs() / 60;
                let view = ToastView {
                    kind: if t.note.kind == Kind::Finished { ToastKind::Finished } else { ToastKind::Approval },
                    project: t.note.project.clone(),
                    title: t.note.title.clone(),
                    body: t.note.body.clone(),
                    age: if mins == 0 { "now".into() } else { format!("{mins}m") },
                };
                (view, t.id)
            })
            .unzip()
    }

    /// Remove the toast with `id`; its kind when it existed.
    pub fn dismiss(&mut self, id: u64) -> Option<Kind> {
        let i = self.toasts.iter().position(|t| t.id == id)?;
        Some(self.toasts.remove(i).note.kind)
    }

    pub fn hit_at(&self, pos: Position) -> Option<u64> {
        self.hits.iter().find(|(r, _)| r.contains(pos)).map(|(_, id)| *id)
    }
}

impl App {
    /// A new session state from the reader: notify on transitions, feed the commit draft, store it.
    pub(super) fn on_session_state(&mut self, st: SessionState) {
        let now_ms = chrono::Utc::now().timestamp_millis();
        let notes = self.notify.detect(&self.project, &st, now_ms);
        self.track.session(&st, now_ms / 1000);
        self.review_draft_from(&st);
        self.live.on_session(st);
        for n in notes {
            self.raise(n);
        }
    }

    fn raise(&mut self, note: Note) {
        if self.notify.push(note.clone(), Instant::now()) && !self.headless {
            // Best effort: a failed toast is logged by `show_native`, never shown here.
            let _ = notify::show_native(&note);
        }
    }

    pub(super) fn toggle_notify(&mut self) {
        self.notify.enabled = !self.notify.enabled;
        self.flash(if self.notify.enabled { "notifications on" } else { "notifications off" });
    }

    /// Click on a toast (dismiss; an approval also opens Claude) or the bottom-bar item (toggle).
    /// True when the click was used.
    pub(super) fn notify_click(&mut self, pos: Position) -> bool {
        if let Some(id) = self.notify.hit_at(pos) {
            if self.notify.dismiss(id) == Some(Kind::Approval) {
                self.go_tab(Tab::Claude);
            }
            return true;
        }
        if self.notify.bar_hit.is_some_and(|r| r.contains(pos)) {
            self.toggle_notify();
            return true;
        }
        false
    }

    /// The soonest time something needs a redraw without input: a message, a toast, a reload.
    pub(super) fn next_timer(&self) -> Option<Instant> {
        [self.message.as_ref().map(|(_, t)| *t), self.notify.next_expiry(), self.review.reload_at, self.fun_next_timer()]
            .into_iter()
            .flatten()
            .min()
    }

    /// Run what is due at `now`; true when the screen changed.
    pub(super) fn on_timers(&mut self, now: Instant) -> bool {
        let mut changed = self.notify.sweep(now);
        if self.message.as_ref().is_some_and(|(_, t)| now >= *t) {
            self.message = None;
            changed = true;
        }
        if self.review.reload_at.is_some_and(|t| now >= t) {
            self.start_review_load();
        }
        changed |= self.fun_timers(now);
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(stop: Option<i64>, waiting: bool) -> SessionState {
        SessionState {
            last_stop_ms: stop,
            needs_approval: waiting,
            last_assistant_message: Some("Fixed the bug\nmore".into()),
            last_notification: Some("Run cargo test?".into()),
            ..SessionState::default()
        }
    }

    #[test]
    fn first_state_is_only_a_baseline() {
        let mut n = NotifyUi::default();
        assert!(n.detect("nook", &st(Some(5), true), 100).is_empty());
        assert!(n.detect("nook", &st(Some(5), true), 200).is_empty(), "nothing changed");
    }

    #[test]
    fn a_new_stop_is_a_finished_note() {
        let mut n = NotifyUi::default();
        n.detect("nook", &st(None, false), 1);
        let notes = n.detect("nook", &st(Some(9), false), 2);
        assert_eq!(notes.len(), 1);
        assert_eq!((notes[0].kind, notes[0].body.as_str()), (Kind::Finished, "Fixed the bug"));
        assert!(n.detect("nook", &st(Some(9), false), 3).is_empty());
        assert_eq!(n.detect("nook", &st(Some(10), false), 4).len(), 1);
    }

    #[test]
    fn approval_fires_when_needs_approval_rises() {
        let mut n = NotifyUi::default();
        n.detect("nook", &st(Some(1), false), 1);
        let notes = n.detect("nook", &st(Some(1), true), 2);
        assert_eq!(notes.len(), 1);
        assert_eq!((notes[0].kind, notes[0].body.as_str()), (Kind::Approval, "Run cargo test?"));
        assert_eq!(notes[0].title, "Claude needs approval");
        assert!(n.detect("nook", &st(Some(1), true), 3).is_empty(), "still waiting");
        n.detect("nook", &st(Some(1), false), 4);
        assert_eq!(n.detect("nook", &st(Some(1), true), 5).len(), 1, "waiting again");
    }

    #[test]
    fn reset_makes_the_next_state_a_baseline() {
        let mut n = NotifyUi::default();
        n.detect("p", &st(Some(1), false), 1);
        n.reset_baseline();
        assert!(n.detect("p", &st(Some(50), true), 2).is_empty());
    }

    fn note(at: i64) -> Note {
        notify::from_stop("p", None, at)
    }

    #[test]
    fn throttle_toggle_and_native_flag() {
        let mut n = NotifyUi::default();
        let t0 = Instant::now();
        assert!(!n.push(note(1_000), t0), "focused: in-app only");
        assert!(n.toasts.len() == 1);
        n.push(note(2_000), t0);
        assert_eq!(n.toasts.len(), 1, "same kind and project within 10 s is dropped");
        n.focused = false;
        assert!(n.push(note(20_000), t0), "unfocused: native toast too");
        n.enabled = false;
        assert!(!n.push(note(40_000), t0));
        assert_eq!(n.toasts.len(), 2);
    }

    #[test]
    fn at_most_three_toasts_and_they_expire() {
        let mut n = NotifyUi::default();
        let t0 = Instant::now();
        for i in 0..5 {
            n.push(note(i * 20_000), t0 + Duration::from_secs(i as u64));
        }
        assert_eq!(n.toasts.len(), MAX_TOASTS);
        let (views, ids) = n.views(t0);
        assert_eq!((views.len(), ids.len()), (3, 3));
        assert!(ids[0] > ids[2], "newest first");
        assert_eq!(n.next_expiry(), Some(t0 + Duration::from_secs(2) + TOAST_FOR));
        assert!(!n.sweep(t0 + Duration::from_secs(7)));
        assert!(n.sweep(t0 + Duration::from_secs(8) + Duration::from_millis(1)));
        assert_eq!(n.toasts.len(), 2);
        assert!(n.sweep(t0 + Duration::from_secs(60)));
        assert!(n.toasts.is_empty() && n.next_expiry().is_none());
    }

    #[test]
    fn dismiss_returns_the_kind() {
        let mut n = NotifyUi::default();
        n.push(note(1), Instant::now());
        let id = n.toasts[0].id;
        assert_eq!(n.dismiss(id), Some(Kind::Finished));
        assert_eq!(n.dismiss(id), None);
    }
}
