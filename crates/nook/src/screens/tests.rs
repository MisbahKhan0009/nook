//! Host navigation, Esc behaviour, `Outcome::Open`, and the launcher (filter, number keys,
//! `Del`, pasted paths), all on temp folders. No real home, no `gh`, no network.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::standalone::{Flow, Msg, step};
use super::*;
use crate::glyphs;
use crate::input::InputEvent;
use crate::recent;
use crate::ui::ASCII_LOCK;

pub(super) const NONE: Mods = Mods { ctrl: false, alt: false, shift: false };
pub(super) const CTRL: Mods = Mods { ctrl: true, alt: false, shift: false };
/// Thursday 2026-12-03 12:00 UTC.
pub(super) const NOW: i64 = 1_796_299_200;

pub(super) fn lock() -> MutexGuard<'static, ()> {
    let g = ASCII_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    glyphs::set_ascii(false);
    g
}

/// An environment whose files all live in `dir`; events arrive on the receiver.
pub(super) fn env(dir: &Path) -> (Env, Receiver<ScreenEvent>) {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let mut e = Env::inert();
    e.recent_file = dir.join("recent.json");
    e.time_file = dir.join("time.jsonl");
    e.cache_file = dir.join("repos-cache.json");
    e.export_dir = dir.join("export");
    e.clone_dir = dir.join("clones");
    e.now = Some(NOW);
    e.notify = Arc::new(move |ev| {
        let _ = tx.lock().unwrap().send(ev);
    });
    (e, rx)
}

pub(super) fn press(h: &mut Host, key: Key) -> Outcome {
    h.key(key, NONE)
}

pub(super) fn ctrl(h: &mut Host, c: char) -> Outcome {
    h.key(Key::Char(c), CTRL)
}

pub(super) fn typed(h: &mut Host, s: &str) {
    for c in s.chars() {
        assert_eq!(h.key(Key::Char(c), NONE), Outcome::None);
    }
}

/// Feed worker events to the host until `done` holds; the last non-`None` outcome.
pub(super) fn pump(h: &mut Host, rx: &Receiver<ScreenEvent>, mut done: impl FnMut(&Host) -> bool) -> Outcome {
    let mut last = Outcome::None;
    while !done(h) {
        let ev = rx.recv_timeout(Duration::from_secs(10)).expect("worker event");
        let out = h.on_event(ev);
        if out != Outcome::None {
            last = out;
        }
    }
    last
}

/// A folder `name` under `dir`, as a recent workspace opened `age_s` seconds before NOW.
fn recent_dir(dir: &Path, file: &Path, name: &str, age_s: i64) -> PathBuf {
    let p = dir.join(name);
    std::fs::create_dir_all(&p).unwrap();
    recent::touch_at(file, &p, (NOW - age_s) * 1000);
    p
}

/// A launcher over three recent folders, newest first: alpha, beta, gamma.
fn launcher() -> (Host, tempfile::TempDir, Vec<PathBuf>) {
    let d = tempfile::tempdir().unwrap();
    let (e, _rx) = env(d.path());
    let ps = ["alpha", "beta", "gamma"]
        .iter()
        .enumerate()
        .map(|(i, n)| recent_dir(d.path(), &e.recent_file, n, 60 * (i as i64 + 1)))
        .collect();
    (Host::new(e, Screen::Launcher), d, ps)
}

fn names(h: &Host) -> Vec<String> {
    h.launcher.filtered().iter().map(|r| r.name.clone()).collect()
}

#[test]
fn launcher_lists_recent_newest_first_and_filters() {
    let (mut h, _d, ps) = launcher();
    assert_eq!(names(&h), ["alpha", "beta", "gamma"]);
    typed(&mut h, "AM");
    assert_eq!(names(&h), ["gamma"], "case-insensitive contains on the name");
    assert_eq!(press(&mut h, Key::Enter), Outcome::Open(ps[2].clone()));
    press(&mut h, Key::Backspace);
    press(&mut h, Key::Backspace);
    assert_eq!(names(&h).len(), 3);
    // The path counts too.
    typed(&mut h, &ps[1].to_string_lossy());
    assert_eq!(names(&h), ["beta"]);
}

#[test]
fn launcher_arrows_pick_and_enter_opens() {
    let (mut h, _d, ps) = launcher();
    press(&mut h, Key::Down);
    press(&mut h, Key::Down);
    press(&mut h, Key::Down);
    assert_eq!(h.launcher.sel, 2, "stops at the last row");
    assert_eq!(press(&mut h, Key::Enter), Outcome::Open(ps[2].clone()));
    press(&mut h, Key::Up);
    assert_eq!(press(&mut h, Key::Enter), Outcome::Open(ps[1].clone()));
}

#[test]
fn number_keys_quick_open_only_when_the_input_is_empty() {
    let (mut h, _d, ps) = launcher();
    assert_eq!(press(&mut h, Key::Char('2')), Outcome::Open(ps[1].clone()));
    assert_eq!(press(&mut h, Key::Char('1')), Outcome::Open(ps[0].clone()));
    // No fourth row: the digit is typed into the filter instead.
    assert_eq!(press(&mut h, Key::Char('4')), Outcome::None);
    assert_eq!(h.launcher.input, "4");
    // With text in the input, a digit is text.
    press(&mut h, Key::Backspace);
    typed(&mut h, "a1");
    assert_eq!(h.launcher.input, "a1");
}

#[test]
fn del_forgets_the_selected_workspace_for_good() {
    let (mut h, d, ps) = launcher();
    press(&mut h, Key::Down);
    press(&mut h, Key::Delete);
    assert_eq!(names(&h), ["alpha", "gamma"]);
    let saved: Vec<_> = recent::load(&d.path().join("recent.json")).into_iter().map(|r| r.path).collect();
    assert_eq!(saved, [ps[0].clone(), ps[2].clone()]);
    // The folder itself is untouched.
    assert!(ps[1].is_dir());
    // Forgetting the last rows keeps the selection in range.
    press(&mut h, Key::Down);
    press(&mut h, Key::Delete);
    press(&mut h, Key::Delete);
    assert!(names(&h).is_empty() && h.launcher.sel == 0);
    assert!(recent::load(&d.path().join("recent.json")).is_empty());
}

#[test]
fn a_recent_folder_that_is_gone_is_reported_not_opened() {
    let (mut h, _d, ps) = launcher();
    std::fs::remove_dir_all(&ps[0]).unwrap();
    assert_eq!(press(&mut h, Key::Enter), Outcome::None);
    let (msg, error) = h.launcher.message.clone().unwrap();
    assert!(error && msg.contains("not a folder"), "{msg}");
}

#[test]
fn esc_clears_the_filter_first_then_leaves() {
    let (mut h, _d, _) = launcher();
    typed(&mut h, "al");
    assert_eq!(press(&mut h, Key::Esc), Outcome::None);
    assert!(h.launcher.input.is_empty());
    assert_eq!(press(&mut h, Key::Esc), Outcome::Close);
}

#[test]
fn pasting_a_folder_path_opens_it_and_other_text_lands_in_the_input() {
    let (mut h, d, _) = launcher();
    let p = d.path().join("alpha");
    assert_eq!(h.paste(&format!("  \"{}\"  \r\n", p.display())), Outcome::Open(p));
    assert_eq!(h.paste("not-a-thing"), Outcome::None);
    assert_eq!(h.launcher.input, "not-a-thing");
    assert!(h.launcher.message.as_ref().is_some_and(|m| m.1));
}

#[test]
fn enter_on_a_typed_path_without_a_recent_match_opens_it() {
    let (mut h, d, _) = launcher();
    let p = d.path().join("clones");
    std::fs::create_dir_all(&p).unwrap();
    typed(&mut h, &p.to_string_lossy());
    assert_eq!(press(&mut h, Key::Enter), Outcome::Open(p));
    h.launcher.input = "nothing here".into();
    assert_eq!(press(&mut h, Key::Enter), Outcome::None);
    assert!(h.launcher.message.as_ref().is_some_and(|m| m.1));
}

#[test]
fn esc_goes_back_to_the_launcher_from_folders_and_repos_it_opened() {
    let (mut h, _d, _) = launcher();
    for (key, screen) in [('o', Screen::Folders), ('g', Screen::Repos)] {
        ctrl(&mut h, key);
        assert_eq!(h.screen(), screen);
        assert_eq!(press(&mut h, Key::Esc), Outcome::None);
        assert_eq!(h.screen(), Screen::Launcher);
    }
    // Ctrl+N goes to the repos form; Esc leaves the form first, then the screen.
    ctrl(&mut h, 'n');
    assert_eq!((h.screen(), h.repos.focus), (Screen::Repos, crate::ui::ReposFocus::Form));
    press(&mut h, Key::Esc);
    assert_eq!(h.repos.focus, crate::ui::ReposFocus::List);
    assert_eq!(press(&mut h, Key::Esc), Outcome::None);
    assert_eq!(h.screen(), Screen::Launcher);
    assert_eq!(press(&mut h, Key::Esc), Outcome::Close);
}

#[test]
fn opened_directly_the_screens_close_on_esc() {
    for screen in [Screen::Folders, Screen::Repos, Screen::Time, Screen::Launcher] {
        let d = tempfile::tempdir().unwrap();
        let (e, _rx) = env(d.path());
        let mut h = Host::new(e, screen);
        assert_eq!(h.screen(), screen);
        assert_eq!(press(&mut h, Key::Esc), Outcome::Close, "{screen:?}");
    }
}

#[test]
fn ctrl_q_quits_from_every_screen() {
    for screen in [Screen::Folders, Screen::Repos, Screen::Time, Screen::Launcher] {
        let d = tempfile::tempdir().unwrap();
        let (e, _rx) = env(d.path());
        let mut h = Host::new(e, screen);
        assert_eq!(ctrl(&mut h, 'q'), Outcome::Quit, "{screen:?}");
    }
}

#[test]
fn folder_browser_goes_in_out_filters_and_opens() {
    let d = tempfile::tempdir().unwrap();
    let (e, _rx) = env(d.path());
    let base = e.clone_dir.clone();
    for n in ["one", "two", "three"] {
        std::fs::create_dir_all(base.join(n).join("inner")).unwrap();
    }
    let mut h = Host::new(e, Screen::Folders);
    let shown = |h: &mut Host| h.folders.view(Rect::new(0, 0, 100, 30)).entries;
    assert_eq!(shown(&mut h).iter().map(|e| e.0.as_str()).collect::<Vec<_>>(), ["one", "three", "two"]);
    // Enter opens the folder being browsed.
    assert_eq!(press(&mut h, Key::Enter), Outcome::Open(base.clone()));
    // Right goes in, Left comes back with the folder selected.
    press(&mut h, Key::Down);
    press(&mut h, Key::Right);
    assert_eq!(shown(&mut h)[0].0, "inner");
    assert_eq!(press(&mut h, Key::Enter), Outcome::Open(base.join("three")));
    press(&mut h, Key::Left);
    assert!(shown(&mut h)[1].1, "three is selected again");
    // A filter narrows the list; Enter then opens the match.
    typed(&mut h, "tw");
    assert_eq!(shown(&mut h).len(), 1);
    assert_eq!(press(&mut h, Key::Enter), Outcome::Open(base.join("two")));
    // Backspace edits the filter, and goes up once it is empty.
    press(&mut h, Key::Backspace);
    press(&mut h, Key::Backspace);
    assert_eq!(shown(&mut h).len(), 3);
    press(&mut h, Key::Backspace);
    assert!(h.folders.browser.as_ref().unwrap().dir != base);
}

fn draw(h: &mut Host, w: u16, rows: u16) -> String {
    let mut buf = Buffer::empty(Rect::new(0, 0, w, rows));
    h.draw(&mut buf, Rect::new(0, 0, w, rows));
    (0..rows).map(|y| (0..w).map(|x| buf[(x, y)].symbol()).collect::<String>()).collect::<Vec<_>>().join("\n")
}

#[test]
fn launcher_draws_rows_and_the_bars() {
    let _l = lock();
    let (mut h, _d, _) = launcher();
    for (w, rows) in [(120, 34), (80, 24)] {
        let all = draw(&mut h, w, rows);
        assert!(all.contains("no workspace open") && all.contains(" LAUNCH "), "{all}");
        for n in ["alpha", "beta", "gamma"] {
            assert!(all.contains(n), "{n} at {w}");
        }
    }
    h.env.root = Some(PathBuf::from("x"));
    assert!(draw(&mut h, 120, 34).contains("open another workspace"));
}

#[test]
fn standalone_steps_map_outcomes_to_flow() {
    let (mut h, _d, ps) = launcher();
    let key = |k| Msg::Input(InputEvent::Key { key: k, mods: NONE, raw: vec![] });
    assert_eq!(step(&mut h, key(Key::Down)), Flow::Continue);
    assert_eq!(step(&mut h, Msg::Input(InputEvent::Resize { cols: 80, rows: 24 })), Flow::Continue);
    assert_eq!(step(&mut h, key(Key::Enter)), Flow::Exit(Some(ps[1].clone())));
    assert_eq!(step(&mut h, key(Key::Esc)), Flow::Exit(None));
    let paste = Msg::Input(InputEvent::Paste { text: ps[0].to_string_lossy().into_owned(), raw: vec![] });
    assert_eq!(step(&mut h, paste), Flow::Exit(Some(ps[0].clone())));
    let quit = Msg::Input(InputEvent::Key { key: Key::Char('q'), mods: CTRL, raw: vec![] });
    assert_eq!(step(&mut h, quit), Flow::Exit(None));
}

#[test]
fn marks_arrive_from_the_worker_and_show_on_rows() {
    let _l = lock();
    let d = tempfile::tempdir().unwrap();
    let (e, rx) = env(d.path());
    let p = recent_dir(d.path(), &e.recent_file, "alpha", 5);
    let mut h = Host::new(e, Screen::Launcher);
    pump(&mut h, &rx, |h| h.launcher.marks.contains_key(&p));
    // A temp folder is not a git repo: a mark of `None`, so no branch is drawn.
    assert_eq!(h.launcher.marks[&p], None);
    let mark = crate::recent::GitMark { branch: Some("main".into()), ahead: 2, dirty: true };
    h.launcher.marks.insert(p.clone(), Some(mark));
    let v = h.launcher_view();
    assert_eq!((v.recent[0].branch.as_deref(), v.recent[0].ahead, v.recent[0].dirty), (Some("main"), 2, true));
    assert_eq!(v.recent[0].when, "now");
}

#[test]
fn same_dir_ignores_trailing_separators() {
    let d = tempfile::tempdir().unwrap();
    assert!(same_dir(d.path(), &d.path().join("")));
    assert!(same_dir(d.path(), &d.path().join(".")));
    assert!(!same_dir(d.path(), &d.path().join("nope")));
}
