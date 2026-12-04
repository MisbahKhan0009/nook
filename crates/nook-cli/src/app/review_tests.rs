//! Review tab and notification behaviour through `App::on_input` / `App::on_event`.

use std::path::Path;
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use super::review_worker::ReviewDone;
use super::tabs::Tab;
use super::{App, AppEvent};
use crate::ingest::SessionState;
use crate::input::{InputEvent, Key, Mods};
use crate::notify::{Kind, from_stop};
use crate::review::ReviewState;
use crate::review::commit::draft_request;
use crate::review::diff::parse_unified;
use crate::ui::BadgeKind;

const NONE: Mods = Mods { ctrl: false, alt: false, shift: false };
const CTRL: Mods = Mods { ctrl: true, alt: false, shift: false };

fn git(dir: &Path, args: &[&str]) -> bool {
    Command::new("git").arg("-C").arg(dir).args(args).output().is_ok_and(|o| o.status.success())
}

/// An app on a temp git repo with `f.txt` committed as "one\ntwo\nthree\n" and then changed.
fn repo_app() -> Option<(App, Receiver<AppEvent>, tempfile::TempDir, tempfile::TempDir)> {
    let repo = tempfile::tempdir().unwrap();
    let p = repo.path();
    let ok = git(p, &["init", "-q"])
        && git(p, &["config", "user.email", "t@example.com"])
        && git(p, &["config", "user.name", "T"])
        && git(p, &["config", "commit.gpgsign", "false"]);
    if !ok {
        return None;
    }
    std::fs::write(p.join("f.txt"), "one\ntwo\nthree\n").unwrap();
    if !(git(p, &["add", "."]) && git(p, &["commit", "-q", "-m", "init"])) {
        return None;
    }
    std::fs::write(p.join("f.txt"), "one\nTWO\nthree\n").unwrap();
    let store = tempfile::tempdir().unwrap();
    let (tx, rx) = mpsc::channel();
    let mut a = App::new(p.to_path_buf(), Vec::new(), tx, true);
    a.review.state = Some(ReviewState::open(store.path(), p));
    let files = crate::review::diff::load(p, false).unwrap();
    a.on_review_loaded(Ok(files));
    a.tab = Tab::Review;
    Some((a, rx, repo, store))
}

fn press(a: &mut App, key: Key, mods: Mods) {
    a.on_input(InputEvent::Key { key, mods, raw: vec![] });
}

fn typed(a: &mut App, s: &str) {
    for c in s.chars() {
        press(a, Key::Char(c), NONE);
    }
}

fn next_done(rx: &Receiver<AppEvent>) -> ReviewDone {
    loop {
        match rx.recv_timeout(Duration::from_secs(20)).expect("a review job result") {
            AppEvent::ReviewDone(d) => return d,
            _ => continue,
        }
    }
}

#[test]
fn note_input_saves_on_enter_and_cancels_on_esc() {
    let Some((mut a, _rx, _r, _s)) = repo_app() else { return };
    press(&mut a, Key::Char('n'), NONE);
    assert_eq!(a.review.note_input.as_deref(), Some(""));
    assert!(a.review.view().note_input.is_some());
    typed(&mut a, "rename it");
    press(&mut a, Key::Backspace, NONE);
    press(&mut a, Key::Esc, NONE);
    assert!(a.review.note_input.is_none() && a.tab == Tab::Review);
    assert!(a.review.state.as_ref().unwrap().notes().is_empty());

    press(&mut a, Key::Char('n'), NONE);
    typed(&mut a, "rename it");
    press(&mut a, Key::Enter, NONE);
    let notes = a.review.state.as_ref().unwrap().notes();
    assert_eq!((notes.len(), notes[0].path.as_str(), notes[0].text.as_str()), (1, "f.txt", "rename it"));
    assert!(a.review.rows.iter().any(|r| r.is_note), "the note shows under its line");
    // `S` without Claude running keeps the note queued.
    press(&mut a, Key::Char('S'), NONE);
    assert_eq!(a.review.state.as_ref().unwrap().queued().len(), 1);
}

#[test]
fn note_needs_a_line_not_a_header() {
    let Some((mut a, _rx, _r, _s)) = repo_app() else { return };
    a.review.cursor = 0;
    press(&mut a, Key::Char('n'), NONE);
    assert!(a.review.note_input.is_none());
}

#[test]
fn revert_confirm_n_cancels_and_y_reverts() {
    let Some((mut a, rx, repo, _s)) = repo_app() else { return };
    press(&mut a, Key::Char('x'), NONE);
    assert_eq!(a.prompt().as_deref(), Some("revert hunk 1 of 1 in f.txt? y yes · n no"));
    press(&mut a, Key::Char('n'), NONE);
    assert!(a.review.confirm.is_none() && !a.review.busy);
    assert_eq!(std::fs::read_to_string(repo.path().join("f.txt")).unwrap().replace("\r\n", "\n"), "one\nTWO\nthree\n");

    press(&mut a, Key::Char('x'), NONE);
    press(&mut a, Key::Char('y'), NONE);
    assert!(a.review.busy);
    let d = next_done(&rx);
    assert!(matches!(d, ReviewDone::Reverted(Ok(()))));
    a.on_review_done(d);
    assert!(!a.review.busy);
    assert_eq!(std::fs::read_to_string(repo.path().join("f.txt")).unwrap().replace("\r\n", "\n"), "one\ntwo\nthree\n");
}

#[test]
fn revert_refuses_untracked_files() {
    let Some((mut a, _rx, repo, _s)) = repo_app() else { return };
    std::fs::write(repo.path().join("new.txt"), "x\n").unwrap();
    let files = crate::review::diff::load(repo.path(), false).unwrap();
    a.on_review_loaded(Ok(files));
    let i = a.review.files.iter().position(|f| f.path == "new.txt").unwrap();
    a.review.sel = i;
    a.review.rebuild_rows();
    a.review.reset_cursor();
    press(&mut a, Key::Char('x'), NONE);
    assert!(a.review.confirm.is_none());
    assert!(a.review.status.as_ref().is_some_and(|(m, e)| *e && m.contains("untracked")));
}

#[test]
fn commit_box_typing_and_the_commit_keys() {
    let Some((mut a, rx, repo, _s)) = repo_app() else { return };
    press(&mut a, Key::Char('c'), NONE);
    assert!(a.review.commit_focus);
    typed(&mut a, "fix: two");
    press(&mut a, Key::Enter, NONE);
    typed(&mut a, "bodyx");
    press(&mut a, Key::Backspace, NONE);
    assert_eq!(a.review.commit_text, "fix: two\nbody");
    // 'a' typed in the box is text, not approve.
    typed(&mut a, "a");
    assert_eq!(a.review.commit_text, "fix: two\nbodya");
    press(&mut a, Key::Backspace, NONE);
    a.on_input(InputEvent::Paste { text: "\r\nmore".into(), raw: vec![] });
    assert_eq!(a.review.commit_text, "fix: two\nbody\nmore");

    // Nothing approved yet: Ctrl+Enter (LF) refuses.
    press(&mut a, Key::Enter, CTRL);
    assert!(a.review.status.as_ref().is_some_and(|(m, e)| *e && m.contains("nothing to commit")));
    press(&mut a, Key::Esc, NONE);
    assert!(!a.review.commit_focus);

    press(&mut a, Key::Char('a'), NONE);
    assert_eq!(a.review.unreviewed(), 0);
    press(&mut a, Key::Char('c'), NONE);
    // Ctrl+J is accepted like Ctrl+Enter.
    press(&mut a, Key::Char('j'), CTRL);
    assert!(a.review.busy);
    let d = next_done(&rx);
    a.on_review_done(d);
    let (msg, err) = a.review.status.clone().unwrap();
    assert!(!err && msg.starts_with("committed ") && msg.ends_with("· P to push"), "{msg}");
    assert!(a.review.commit_text.is_empty());
    let log = Command::new("git").arg("-C").arg(repo.path()).args(["log", "-1", "--format=%B"]).output().unwrap();
    assert!(String::from_utf8_lossy(&log.stdout).starts_with("fix: two\nbody\nmore"));
}

#[test]
fn empty_message_is_refused() {
    let Some((mut a, _rx, _r, _s)) = repo_app() else { return };
    press(&mut a, Key::Char('a'), NONE);
    press(&mut a, Key::Char('c'), NONE);
    press(&mut a, Key::Enter, CTRL);
    assert!(!a.review.busy);
    assert!(a.review.status.as_ref().is_some_and(|(m, e)| *e && m.contains("commit message")));
}

#[test]
fn navigation_keys_and_toggles() {
    let Some((mut a, _rx, _r, _s)) = repo_app() else { return };
    assert_eq!(a.badge(Tab::Review), Some((1, BadgeKind::Review)));
    press(&mut a, Key::Char('u'), NONE);
    assert!(a.review.split && a.review.view().split);
    press(&mut a, Key::Char('u'), NONE);
    press(&mut a, Key::Char('j'), NONE);
    press(&mut a, Key::Char('k'), NONE);
    press(&mut a, Key::Char(']'), NONE);
    press(&mut a, Key::Char('a'), NONE);
    assert_eq!(a.badge(Tab::Review), None);
    press(&mut a, Key::Char('a'), NONE);
    assert_eq!(a.badge(Tab::Review), Some((1, BadgeKind::Review)));
    press(&mut a, Key::Esc, NONE);
    assert_eq!(a.tab, Tab::Claude);
}

#[test]
fn draft_fills_the_box_on_the_next_stop() {
    let mut a = repo_app().map_or_else(
        || {
            let (tx, _rx) = mpsc::channel();
            App::new(std::env::temp_dir(), Vec::new(), tx, true)
        },
        |(a, ..)| a,
    );
    a.review.drafting = true;
    a.review.draft_base = Some(100);
    let mut st = SessionState { last_stop_ms: Some(100), last_assistant_message: Some("old".into()), ..SessionState::default() };
    a.review_draft_from(&st);
    assert!(a.review.drafting, "the same Stop is not the answer");
    // A later Stop for some other prompt (Claude was busy) is not the answer either.
    let other = |done| crate::ingest::state::PromptCost { head: "fix the tests".into(), done, ..Default::default() };
    st.prompts.push(other(true));
    st.last_stop_ms = Some(150);
    a.review_draft_from(&st);
    assert!(a.review.drafting, "a Stop for another prompt is not the answer");
    let ask = crate::ingest::state::PromptCost { head: draft_request().chars().take(60).collect(), done: true, ..Default::default() };
    st.prompts.push(ask);
    st.last_stop_ms = Some(200);
    st.last_assistant_message = Some("```\nfeat: add review\n```".into());
    a.review_draft_from(&st);
    assert!(!a.review.drafting);
    assert_eq!(a.review.commit_text, "feat: add review");
}

#[test]
fn diff_load_events_and_debounce() {
    let (tx, _rx) = mpsc::channel();
    let mut a = App::new(std::env::temp_dir(), Vec::new(), tx, true);
    let files = parse_unified("diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a\n+b\n");
    a.on_event(AppEvent::Review(Ok(files)));
    assert_eq!(a.review.files.len(), 1);
    a.on_event(AppEvent::Git(None));
    let due = a.review.reload_at.expect("a git change schedules a reload");
    a.on_event(AppEvent::Git(None));
    assert_eq!(a.review.reload_at, Some(due), "nudges inside the window do not move it");
    assert_eq!(a.next_timer(), Some(due));
    // Headless apps never spawn the worker, but the timer is consumed.
    assert!(!a.on_timers(due));
    assert!(a.review.reload_at.is_none());
}

#[test]
fn toasts_from_session_events_and_clicks() {
    let (tx, _rx) = mpsc::channel();
    let mut a = App::new(std::env::temp_dir(), Vec::new(), tx, true);
    a.on_event(AppEvent::Session(Box::new(SessionState::default())));
    assert!(a.notify.toasts.is_empty(), "the first state is a baseline");
    let st = SessionState { needs_approval: true, last_notification: Some("Run it?".into()), ..SessionState::default() };
    a.on_event(AppEvent::Session(Box::new(st)));
    assert_eq!(a.notify.toasts.len(), 1);
    assert_eq!(a.notify.toasts[0].note.kind, Kind::Approval);
    // Draw once so the toast has a hit box, then click it: it goes and Claude opens.
    let mut buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 120, 34));
    a.tab = Tab::Shell;
    super::view::draw(&mut a, &mut buf);
    let (r, _) = a.notify.hits[0];
    let ev = crate::input::MouseEvent {
        kind: crate::input::MouseKind::Press(crate::input::MouseButton::Left),
        col: r.x + 2,
        row: r.y + 1,
        mods: NONE,
    };
    a.on_input(InputEvent::Mouse { ev, raw: vec![] });
    assert!(a.notify.toasts.is_empty());
    assert_eq!(a.tab, Tab::Claude);
}

#[test]
fn bottom_bar_item_and_palette_toggle_notifications() {
    let (tx, _rx) = mpsc::channel();
    let mut a = App::new(std::env::temp_dir(), Vec::new(), tx, true);
    let mut buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 120, 34));
    super::view::draw(&mut a, &mut buf);
    let r = a.notify.bar_hit.expect("the notify item is drawn on the claude tab");
    assert!(a.notify.enabled);
    let ev = crate::input::MouseEvent {
        kind: crate::input::MouseKind::Press(crate::input::MouseButton::Left),
        col: r.x + 1,
        row: r.y,
        mods: NONE,
    };
    a.on_input(InputEvent::Mouse { ev, raw: vec![] });
    assert!(!a.notify.enabled);
    a.run_command(super::palette::Command::ToggleNotify);
    assert!(a.notify.enabled);
    // A note is dropped while off.
    a.notify.enabled = false;
    assert!(!a.notify.push(from_stop("p", None, 1), std::time::Instant::now()));
    assert!(a.notify.toasts.is_empty());
}

#[test]
fn focus_events_track_terminal_focus() {
    let (tx, _rx) = mpsc::channel();
    let mut a = App::new(std::env::temp_dir(), Vec::new(), tx, true);
    assert!(a.notify.focused);
    a.on_input(InputEvent::Focus(false));
    assert!(!a.notify.focused);
    a.on_input(InputEvent::Focus(true));
    assert!(a.notify.focused);
}
