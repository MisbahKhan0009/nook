//! Fun tab: saves, records, the tick policy and the screen (helpers in `fun_tests`).

use std::time::{Duration, Instant};

use nook_games::{GameKey, Outcome};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::fun_model::FunUi;
use super::fun_tests::*;
use super::tabs::Tab;
use super::{headless, view};
use crate::input::Key;
use crate::music::NowPlaying;

// ---- files ----

#[test]
fn save_index_and_records_round_trip() {
    let d = tempfile::tempdir().unwrap();
    let t0 = Instant::now();
    let mut f = unit_ui(d.path());
    f.selected = f.order.iter().position(|&i| f.metas[i].id == "connect4").unwrap();
    f.enter(t0, 123_000);
    f.game_key(GameKey::Digit(4), t0);
    f.persist(t0);
    let before = f.active.as_ref().unwrap().game.save();
    let status = f.active.as_ref().unwrap().game.status();
    let moves = f.active.as_ref().unwrap().game.moves();
    f.leave(t0);
    // Files: the shapes the plan names.
    let raw: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(d.path().join("connect4.json")).unwrap()).unwrap();
    for k in ["seed", "level", "started_ms", "played_ms", "state"] {
        assert!(raw.get(k).is_some(), "{k}");
    }
    assert_eq!(raw["started_ms"], 123_000);
    let index: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(d.path().join("index.json")).unwrap()).unwrap();
    assert_eq!(index["connect4"]["status"], status.as_str());
    assert!(index["connect4"].get("started_ms").is_some() && index["connect4"].get("played_ms").is_some());
    assert!(!d.path().join("connect4.json.tmp").exists());
    // A fresh state reads them back.
    let mut g = unit_ui(d.path());
    assert_eq!(g.index.get("connect4").unwrap().status, status);
    g.selected = f.selected;
    g.open();
    let a = g.active.as_ref().unwrap();
    assert_eq!((a.started_ms, a.game.moves()), (123_000, moves));
    assert_eq!(a.game.save(), before);
}

#[test]
fn corrupt_files_are_ignored() {
    let d = tempfile::tempdir().unwrap();
    for (name, body) in [("snake.json", "{ not json"), ("index.json", "[1,2"), ("records.json", "\u{0}\u{0}")] {
        std::fs::write(d.path().join(name), body).unwrap();
    }
    let mut f = unit_ui(d.path());
    assert!(f.index.is_empty() && f.records.is_empty());
    f.selected = f.order.iter().position(|&i| f.metas[i].id == "snake").unwrap();
    f.open();
    assert!(f.active.is_none());
    // Valid JSON of the wrong shape, and a state the game rejects.
    std::fs::write(d.path().join("snake.json"), "{\"seed\":\"x\"}").unwrap();
    f.open();
    assert!(f.active.is_none());
    std::fs::write(
        d.path().join("snake.json"),
        "{\"seed\":1,\"level\":\"easy\",\"started_ms\":1,\"played_ms\":1,\"state\":\"junk\"}",
    )
    .unwrap();
    f.open();
    assert!(f.active.is_none());
    // Playing over a corrupt save works and replaces the file.
    f.enter(Instant::now(), 5);
    assert!(f.store.load_save("snake").is_some());
}

#[test]
fn records_update_once_per_outcome() {
    let d = tempfile::tempdir().unwrap();
    let probe = Probe::default();
    let t0 = Instant::now();
    let mut f = playing(d.path(), &probe, false, t0);
    let id = f.meta().id;
    let rec = |f: &FunUi| f.store.load_records().get(id).copied().unwrap_or_default();
    f.game_key(GameKey::Space, t0);
    assert_eq!(rec(&f), Default::default());
    *probe.outcome.lock().unwrap() = Some(Outcome::Won);
    f.game_key(GameKey::Space, t0);
    f.game_key(GameKey::Space, t0);
    f.tick(ms(t0, 500));
    assert_eq!((rec(&f).won, rec(&f).lost, rec(&f).draw), (1, 0, 0), "counted once");
    // A new game (outcome back to None), then a loss and a draw.
    *probe.outcome.lock().unwrap() = None;
    f.game_key(GameKey::Space, t0);
    *probe.outcome.lock().unwrap() = Some(Outcome::Lost);
    f.game_key(GameKey::Space, t0);
    *probe.outcome.lock().unwrap() = None;
    f.game_key(GameKey::Space, t0);
    *probe.outcome.lock().unwrap() = Some(Outcome::Draw);
    f.game_key(GameKey::Space, t0);
    assert_eq!((rec(&f).won, rec(&f).lost, rec(&f).draw), (1, 1, 1));
    // Scores keep the best.
    for (n, best) in [(500, 500), (300, 500), (900, 900)] {
        *probe.outcome.lock().unwrap() = None;
        f.game_key(GameKey::Space, t0);
        *probe.outcome.lock().unwrap() = Some(Outcome::Score(n));
        f.game_key(GameKey::Space, t0);
        assert_eq!(rec(&f).best, best);
    }
    // The records text of the view.
    assert_eq!(f.view().record, "1 W · 1 L · 1 D · best 900");
    // A finished game that is loaded again is not counted again.
    f.leave(t0);
    let before = rec(&f);
    f.open();
    assert_eq!(rec(&f), before);
}

#[test]
fn a_real_game_over_records_its_score() {
    let d = tempfile::tempdir().unwrap();
    let mut f = unit_ui(d.path());
    f.selected = f.order.iter().position(|&i| f.metas[i].id == "snake").unwrap();
    let t0 = Instant::now();
    f.enter(t0, 1);
    // Snake runs into the wall by itself.
    let mut t = t0;
    for _ in 0..2000 {
        t += Duration::from_millis(40);
        f.tick(t);
        if f.active.as_ref().unwrap().game.outcome().is_some() {
            break;
        }
    }
    let o = f.active.as_ref().unwrap().game.outcome();
    assert!(matches!(o, Some(Outcome::Score(_))), "{o:?}");
    assert!(f.store.load_records().contains_key("snake"));
    assert!(f.next_tick().is_none(), "no timers once the game is over");
}

// ---- tick policy ----

#[test]
fn no_ticks_while_the_list_has_focus() {
    let d = tempfile::tempdir().unwrap();
    let probe = Probe::default();
    let t0 = Instant::now();
    let mut f = playing(d.path(), &probe, true, t0);
    assert!(f.next_tick().is_some());
    f.pause(t0);
    assert!(f.next_tick().is_none());
    assert!(!f.tick(ms(t0, 10_000)));
    assert!(probe.ticks.lock().unwrap().is_empty());
    // Resuming does not credit the paused time.
    f.enter(ms(t0, 20_000), 1);
    f.tick(ms(t0, 20_040));
    assert_eq!(*probe.ticks.lock().unwrap(), [40]);
}

#[test]
fn turn_based_games_tick_at_10_hz_and_redraw_on_change_only() {
    let d = tempfile::tempdir().unwrap();
    let probe = Probe::default();
    let t0 = Instant::now();
    let mut f = playing(d.path(), &probe, false, t0);
    assert_eq!(f.next_tick(), Some(ms(t0, 100)));
    assert!(!f.tick(ms(t0, 99)));
    assert!(probe.ticks.lock().unwrap().is_empty());
    assert!(f.tick(ms(t0, 100)), "tick returned true: redraw");
    assert_eq!(f.next_tick(), Some(ms(t0, 200)));
    assert!(!f.tick(ms(t0, 150)));
    f.active.as_mut().unwrap().game = Box::new(Fake { tick_returns: false, ..Fake::new(&probe, false) });
    assert!(!f.tick(ms(t0, 200)), "tick returned false: no redraw");
    assert_eq!(*probe.ticks.lock().unwrap(), [100, 100]);
}

#[test]
fn real_time_games_tick_at_most_30_fps_and_dt_is_capped() {
    let d = tempfile::tempdir().unwrap();
    let probe = Probe::default();
    let t0 = Instant::now();
    let mut f = playing(d.path(), &probe, true, t0);
    assert_eq!(f.next_tick(), Some(ms(t0, 33)));
    // Polling every millisecond still gives about 30 ticks a second.
    let mut n = 0;
    for t in 1..=1000 {
        if f.tick(ms(t0, t)) {
            n += 1;
        }
    }
    assert!((29..=31).contains(&n), "{n} ticks in a second");
    assert!(probe.ticks.lock().unwrap().iter().all(|&dt| (33..=100).contains(&dt)));
    // A long stall advances the game by 100 ms at most.
    probe.ticks.lock().unwrap().clear();
    f.tick(ms(t0, 9000));
    assert_eq!(*probe.ticks.lock().unwrap(), [100]);
    assert!(f.active.as_ref().unwrap().played_ms < 1500 + 100);
}

#[test]
fn the_app_has_no_timers_unless_the_visible_tab_has_a_running_board() {
    let (mut a, _d) = app();
    open_fun(&mut a);
    select(&mut a, "snake");
    // List focus: nothing runs.
    assert!(a.fun_next_timer().is_none());
    press(&mut a, Key::Enter, NONE);
    assert!(a.fun_next_timer().is_some(), "board focus and visible");
    // Covered by the palette: no timer.
    press(&mut a, Key::Char('p'), CTRL);
    assert!(a.fun_next_timer().is_none());
    press(&mut a, Key::Char('p'), CTRL);
    assert!(a.fun_next_timer().is_some());
    // Hidden: the game is dropped and nothing is scheduled (the headless music never polls).
    press(&mut a, Key::Char('1'), ALT);
    assert!(a.fun_next_timer().is_none());
    // A timer run while hidden changes nothing.
    assert!(!a.fun_timers(Instant::now() + Duration::from_secs(5)));
}

#[test]
fn real_time_autosave_every_5_seconds_turn_based_on_moves() {
    let d = tempfile::tempdir().unwrap();
    let probe = Probe::default();
    let t0 = Instant::now();
    let mut f = playing(d.path(), &probe, true, t0);
    let ticks_in_file = |d: &std::path::Path| {
        let s = std::fs::read_to_string(d.join(format!("{}.json", unit_ui(d).meta().id))).ok()?;
        serde_json::from_str::<serde_json::Value>(&s).ok()?["state"]["ticks"].as_u64()
    };
    f.persist(t0);
    let base = ticks_in_file(d.path()).unwrap();
    for t in (33..4900).step_by(33) {
        f.tick(ms(t0, t));
    }
    assert_eq!(ticks_in_file(d.path()), Some(base), "nothing written before 5 s");
    for t in (4900..5200).step_by(33) {
        f.tick(ms(t0, t));
    }
    assert!(ticks_in_file(d.path()).unwrap() > base, "written after 5 s");

    // Turn-based: written when moves() changes, not by ticks.
    let d = tempfile::tempdir().unwrap();
    let probe = Probe::default();
    let mut f = playing(d.path(), &probe, false, t0);
    f.persist(t0);
    f.tick(ms(t0, 100));
    f.tick(ms(t0, 200));
    assert_eq!(ticks_in_file(d.path()), Some(0));
    f.game_key(GameKey::Space, ms(t0, 250));
    assert_eq!(ticks_in_file(d.path()), Some(2), "a move writes the save");
    assert_eq!(f.index.get(f.meta().id).unwrap().status, "◐ move 1");
}

#[test]
fn quitting_writes_the_game() {
    let (mut a, d) = app();
    open_fun(&mut a);
    select(&mut a, "snake");
    press(&mut a, Key::Enter, NONE);
    std::fs::remove_file(d.path().join("games").join("snake.json")).unwrap();
    fun(&mut a).active.as_mut().unwrap().dirty = true;
    a.fun_leave();
    assert!(d.path().join("games").join("snake.json").exists());
    assert!(fun(&mut a).active.is_none());
}

// ---- the screen ----

#[test]
fn the_bottom_bar_shows_the_playing_title_on_every_tab() {
    let _l = crate::ui::ASCII_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut a, _d) = app();
    open_fun(&mut a);
    fun(&mut a).np = NowPlaying { title: "Night Drive".into(), playing: true, ..NowPlaying::default() };
    for tab in [Tab::Fun, Tab::Claude, Tab::Agents] {
        a.tab = tab;
        let mut buf = Buffer::empty(Rect::new(0, 0, 184, 45));
        view::draw(&mut a, &mut buf);
        let last: String = (0..184).map(|x| buf[(x, 44)].symbol()).collect();
        assert!(last.contains("♪ Night Drive"), "{tab:?}: {last}");
    }
    fun(&mut a).np.playing = false;
    assert!(a.bar_music().is_none());
}

#[test]
fn the_fun_tab_draws_the_board_of_the_game() {
    let _l = crate::ui::ASCII_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::glyphs::set_ascii(false);
    let (mut a, _d) = app();
    open_fun(&mut a);
    select(&mut a, "snake");
    let mut buf = Buffer::empty(Rect::new(0, 0, 184, 45));
    view::draw(&mut a, &mut buf);
    assert!(text(&buf).contains("enter to play"), "empty board text before the first game");
    press(&mut a, Key::Enter, NONE);
    view::draw(&mut a, &mut buf);
    let t = text(&buf);
    assert!(t.contains("SNAKE · SOLO") && t.contains("score"), "{t}");
    assert!(t.contains("steer") && t.contains("esc list"));
}

#[test]
fn headless_fun_snapshot_renders_the_design_texts_deterministically() {
    let _l = crate::ui::ASCII_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::glyphs::set_ascii(false);
    let d = tempfile::tempdir().unwrap();
    for (cols, rows) in [(184, 45), (120, 34)] {
        let first = text(&headless::render(headless::Screen::Fun, cols, rows, d.path(), None).unwrap());
        let again = text(&headless::render(headless::Screen::Fun, cols, rows, d.path(), None).unwrap());
        assert_eq!(first, again, "deterministic at {cols}x{rows}");
        // At 120 columns the header has no room for the status text (a ui/fun layout limit).
        let header = if cols >= 160 { vec!["bots: normal", "autosaved move"] } else { vec![] };
        for want in ["GAMES", "LUDO · YOU VS 3 BOTS", "FUN", "esc list", "saves in ~/.nook/games/"].into_iter().chain(header) {
            assert!(first.contains(want), "{cols}x{rows}: {want}\n{first}");
        }
        assert!(!first.contains("EXPLORER") && !first.contains("USAGE"));
        if cols >= 160 {
            for want in ["THIS GAME", "started", "played", "38 min", "Night Drive", "spotify", "switch to local folder", "1:24", "3:52"] {
                assert!(first.contains(want), "{cols}x{rows}: {want}\n{first}");
            }
        }
    }
    // Nothing was read from or written to the real games folder.
    assert!(std::fs::read_dir(d.path()).unwrap().next().is_none());
}

#[test]
fn colours_come_from_the_theme() {
    let _l = crate::ui::ASCII_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tempfile::tempdir().unwrap();
    let buf = headless::render(headless::Screen::Fun, 184, 45, d.path(), None).unwrap();
    // The mode badge is on the accent background.
    let row: Vec<_> = (0..184).map(|x| buf[(x, 44)].clone()).collect();
    assert!(row.iter().any(|c| c.bg == crate::theme::ACCENT));
}
