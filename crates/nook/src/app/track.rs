//! Time tracking glue (PLAN 8.7): feeds key presses and Claude hook activity of this
//! workspace into a `Tracker` and appends the closed spans to the time log.

use std::path::PathBuf;

use crate::ingest::SessionState;
use crate::timelog::tracker::Tracker;
use crate::timelog::{Span, store};

/// What counts as "Claude did something": hook counters, edits, prompts and the last stop.
type Sig = (u32, u32, u64, usize, Option<i64>);

pub(super) struct Track {
    tracker: Tracker,
    /// The span log; `None` switches tracking off (headless snapshots and tests).
    file: Option<PathBuf>,
    /// The activity of the last session state; the first state is only a baseline.
    sig: Option<Sig>,
}

fn signature(st: &SessionState) -> Sig {
    (st.hooks_ok, st.hooks_failed, st.edits_seen, st.prompts.len(), st.last_stop_ms)
}

impl Track {
    pub fn off() -> Self {
        Track { tracker: Tracker::new("", "", 300), file: None, sig: None }
    }

    pub fn new(project: &str, path: &str, idle_secs: i64, file: PathBuf) -> Self {
        Track { tracker: Tracker::new(project, path, idle_secs), file: Some(file), sig: None }
    }

    pub fn enabled(&self) -> bool {
        self.file.is_some()
    }

    /// A key or paste in this nook window.
    pub fn key(&mut self, now: i64) {
        if self.enabled() {
            self.tracker.key(now);
        }
    }

    /// A new session state: a hook event arrived when its activity changed.
    pub fn session(&mut self, st: &SessionState, now: i64) {
        let sig = signature(st);
        if self.enabled() && self.sig.is_some_and(|old| old != sig) {
            self.tracker.hook(now);
        }
        self.sig = Some(sig);
    }

    /// Claude restarted: its next state is a baseline again.
    pub fn reset_baseline(&mut self) {
        self.sig = None;
    }

    /// About every couple of seconds: write the spans that closed.
    pub fn tick(&mut self, now: i64) {
        if let Some(s) = self.tracker.tick(now) {
            self.write(&[s]);
        }
        let rest = self.tracker.drain();
        self.write(&rest);
    }

    /// At exit: close the open span and write everything.
    pub fn flush(&mut self, now: i64) {
        if let Some(s) = self.tracker.flush(now) {
            self.write(&[s]);
        }
        let rest = self.tracker.drain();
        self.write(&rest);
    }

    fn write(&self, spans: &[Span]) {
        let Some(file) = &self.file else { return };
        for s in spans {
            // Best effort: losing a span must never crash the workspace.
            let _ = store::append(file, s);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::mpsc;

    use super::super::{App, AppEvent};
    use super::*;
    use crate::input::{InputEvent, Key, Mods};
    use crate::timelog::Kind;

    /// A minute boundary, so spans are easy to read.
    const T: i64 = 1_800_000_000;

    fn load(f: &Path) -> Vec<Span> {
        store::load(f, 0, i64::MAX)
    }

    fn file() -> (PathBuf, tempfile::TempDir) {
        let d = tempfile::tempdir().unwrap();
        (d.path().join("time.jsonl"), d)
    }

    #[test]
    fn a_key_then_idle_appends_a_you_span_to_the_log() {
        let (f, _d) = file();
        let mut t = Track::new("demo", "C:\\p", 300, f.clone());
        t.key(T);
        t.key(T + 90);
        t.tick(T + 100);
        assert!(load(&f).is_empty(), "still active: nothing written yet");
        t.tick(T + 90 + 301);
        let spans = load(&f);
        assert_eq!(spans.len(), 1);
        let s = &spans[0];
        assert_eq!((s.project.as_str(), s.path.as_str(), s.kind), ("demo", "C:\\p", Kind::You));
        assert_eq!(s.start, T);
        assert_eq!(s.end, T + 120, "two active minutes");
    }

    #[test]
    fn hook_activity_makes_the_minute_claude_and_the_first_state_is_a_baseline() {
        let (f, _d) = file();
        let mut t = Track::new("demo", "p", 300, f.clone());
        let mut st = SessionState::default();
        t.session(&st, T);
        t.flush(T + 600);
        assert!(load(&f).is_empty(), "the first state only sets the baseline");
        st.hooks_ok += 1;
        t.session(&st, T + 10);
        t.session(&st, T + 20); // unchanged: not activity
        t.flush(T + 30);
        let spans = load(&f);
        assert_eq!(spans.len(), 1);
        assert_eq!((spans[0].kind, spans[0].start), (Kind::Claude, T));
        // A restart of Claude makes the next state a baseline again.
        t.reset_baseline();
        st.hooks_ok += 5;
        t.session(&st, T + 3600);
        t.flush(T + 7200);
        assert_eq!(load(&f).len(), 1);
    }

    #[test]
    fn off_writes_nothing() {
        let mut t = Track::off();
        t.key(T);
        t.session(&SessionState::default(), T);
        t.flush(T + 1000);
        assert!(!t.enabled());
    }

    #[test]
    fn keys_and_pastes_in_the_app_feed_the_tracker_but_other_input_does_not() {
        let d = tempfile::tempdir().unwrap();
        let (tx, _rx) = mpsc::channel();
        let mut a = App::new(d.path().to_path_buf(), Vec::new(), tx, true);
        let (f, _fd) = file();
        a.track = Track::new("demo", "x", 300, f.clone());
        let now = || chrono::Utc::now().timestamp();
        a.on_input(InputEvent::Resize { cols: 100, rows: 30 });
        a.on_input(InputEvent::Focus(true));
        a.track.flush(now() + 1000);
        assert!(load(&f).is_empty());
        a.on_input(InputEvent::Key { key: Key::Char('a'), mods: Mods::default(), raw: vec![] });
        a.track.flush(now() + 1000);
        let spans = load(&f);
        assert_eq!((spans.len(), spans[0].kind, spans[0].project.as_str()), (1, Kind::You, "demo"));
        a.on_input(InputEvent::Paste { text: "x".into(), raw: vec![] });
        a.track.flush(now() + 1000);
        assert_eq!(load(&f).len(), 2, "a paste counts as typing");
    }

    #[test]
    fn a_session_state_with_new_hook_events_marks_claude_active() {
        let d = tempfile::tempdir().unwrap();
        let (tx, _rx) = mpsc::channel();
        let mut a = App::new(d.path().to_path_buf(), Vec::new(), tx, true);
        let (f, _fd) = file();
        a.track = Track::new("demo", "x", 300, f.clone());
        let mut st = SessionState::default();
        a.on_event(AppEvent::Session(Box::new(st.clone())));
        st.hooks_ok = 3;
        a.on_event(AppEvent::Session(Box::new(st)));
        a.track.flush(chrono::Utc::now().timestamp() + 1000);
        let spans = load(&f);
        assert_eq!((spans.len(), spans[0].kind), (1, Kind::Claude));
    }
}
