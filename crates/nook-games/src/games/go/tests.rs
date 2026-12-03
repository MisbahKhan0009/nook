use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use super::bot::{cap_ms, think};
use super::rules::{Illegal, Position};
use super::*;

/// Nine rows of nine chars: 'X' black, 'O' white, anything else empty. Short rows are padded.
fn pos(rows: &[&str]) -> Position {
    let mut p = Position::empty();
    for (y, row) in rows.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            p.c[y * N + x] = match ch {
                'X' => 1,
                'O' => 2,
                _ => 0,
            };
        }
    }
    p
}

fn at(x: usize, y: usize) -> usize {
    y * N + x
}

/// Tick until it is the human's turn again (or the game ends).
fn wait_for_bot(g: &mut Go) {
    let start = Instant::now();
    while g.turn == 2 && !g.over() {
        g.tick(33);
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "bot never answered"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn game_with(p: &Position) -> Go {
    let mut g = Go::fresh(Level::Easy, 3);
    g.store(p);
    g
}

/// Black owns columns 0-3 (wall at x = 3), white columns 5-8 (wall at x = 5): 36 each.
fn split_board() -> Position {
    let mut p = Position::empty();
    for y in 0..N {
        p.c[at(3, y)] = 1;
        p.c[at(5, y)] = 2;
    }
    p
}

#[test]
fn single_stone_and_group_captures() {
    let mut p = pos(&["", " X", "XO", " X"]);
    assert_eq!(p.play(at(2, 2), 1), Ok(1));
    assert_eq!(p.c[at(1, 2)], 0);
    assert_eq!(p.caps, [1, 0]);
}

#[test]
fn multi_stone_group_is_captured_together() {
    // white pair at (1,1),(2,1) in atari at (3,1)
    let mut p = pos(&[" XX", "XOO", " XX"]);
    assert_eq!(p.play(at(3, 1), 1), Ok(2));
    assert_eq!((p.c[at(1, 1)], p.c[at(2, 1)]), (0, 0));
    assert_eq!(p.caps, [2, 0]);
    assert_eq!(p.ko, None, "capturing two is not a ko");
}

#[test]
fn ko_forbids_the_immediate_recapture() {
    let mut p = pos(&[" XO", "XO O", " XO"]);
    assert_eq!(p.play(at(2, 1), 1), Ok(1));
    assert_eq!(p.ko, Some(at(1, 1)));
    assert_eq!(p.play(at(1, 1), 2), Err(Illegal::Ko));
    // elsewhere first, then the ko may be retaken
    assert!(p.play(at(8, 8), 2).is_ok());
    assert!(p.play(at(7, 7), 1).is_ok());
    assert_eq!(p.ko, None);
    assert_eq!(p.play(at(1, 1), 2), Ok(1));
}

#[test]
fn suicide_is_illegal_unless_it_captures() {
    let mut p = pos(&[" O", "O"]);
    assert_eq!(p.play(at(0, 0), 1), Err(Illegal::Suicide));
    assert_eq!(p.c[at(0, 0)], 0, "board unchanged");
    // same shape, but the white stones are in atari so the move captures and is legal
    let mut p = pos(&[" O", "O", "X"]);
    p.c[at(1, 1)] = 1;
    p.c[at(2, 0)] = 1;
    assert_eq!(p.play(at(0, 0), 1), Ok(2));
}

#[test]
fn occupied_points_are_rejected() {
    let mut p = pos(&["X"]);
    assert_eq!(p.play(0, 2), Err(Illegal::Occupied));
    assert_eq!(p.play(81, 2), Err(Illegal::Occupied));
}

#[test]
fn eyes_are_recognised() {
    let p = pos(&[" X", "XX"]);
    assert!(p.is_eye(at(0, 0), 1), "corner eye");
    assert!(!p.is_eye(at(0, 0), 2));
    let p = pos(&["", " X", "XOX", " X"]);
    assert!(!p.is_eye(at(1, 2), 1), "occupied");
    let mut q = pos(&["", " X", "X X", " X"]);
    assert!(q.is_eye(at(1, 2), 1));
    q.c[at(0, 1)] = 2;
    q.c[at(2, 1)] = 2;
    assert!(!q.is_eye(at(1, 2), 1), "two enemy diagonals break the eye");
}

#[test]
fn area_scoring_counts_stones_and_territory() {
    let p = split_board();
    assert_eq!(p.area(), (36, 36));
    assert_eq!(p.margin2(), -13, "komi 6.5 gives white the win");
    let mut q = p.clone();
    q.c[at(0, 0)] = 1;
    assert_eq!(q.area(), (36, 36));
    q.c[at(4, 4)] = 1;
    assert_eq!(q.area().0, 37 + 0);
}

#[test]
fn two_passes_end_the_game() {
    let mut g = game_with(&split_board());
    assert!(g.key(GameKey::Char('x')));
    assert_eq!((g.passes, g.turn, g.over()), (1, 2, false));
    g.pass();
    assert!(g.over());
    assert_eq!(g.outcome(), Some(Outcome::Lost), "36 vs 36 + 6.5");
    assert_eq!(g.status(), "lost");
    assert!(!g.key(GameKey::Char('x')));
    assert!(g.key(GameKey::Enter), "restart");
    assert_eq!(g.outcome(), None);
}

#[test]
fn human_win_by_area() {
    let mut p = split_board();
    for y in 0..N {
        p.c[at(4, y)] = 1; // black also owns column 4: 45 vs 36
    }
    let mut g = game_with(&p);
    g.pass();
    g.pass();
    assert_eq!(g.outcome(), Some(Outcome::Won));
    assert_eq!(g.status(), "won");
}

#[test]
fn illegal_moves_leave_a_note_and_keep_the_turn() {
    let mut g = Go::fresh(Level::Easy, 1);
    assert!(g.key(GameKey::Enter));
    assert_eq!(g.turn, 2);
    g.turn = 1;
    assert!(g.key(GameKey::Enter));
    assert_eq!((g.turn, g.note.as_str()), (1, "that point is taken"));
    g.turn = 2;
    assert!(!g.key(GameKey::Enter), "bot's turn");
}

#[test]
fn bot_move_is_legal_and_inside_its_cap() {
    let p = pos(&["", "  X", "", "   O", "    X", "", "", "", ""]);
    for level in [Level::Easy, Level::Normal, Level::Hard] {
        assert!(cap_ms(level) >= 300 && cap_ms(level) <= 2000);
    }
    assert!(
        cap_ms(Level::Easy) < cap_ms(Level::Normal) && cap_ms(Level::Normal) < cap_ms(Level::Hard)
    );
    let cancel = AtomicBool::new(false);
    let start = Instant::now();
    let mv = think(&p, 2, false, 150, u32::MAX, &cancel, 7).expect("a move");
    assert!(
        start.elapsed() < Duration::from_millis(1500),
        "cap respected"
    );
    assert!(p.is_legal(mv, 2));
    let again = think(&p, 2, false, 10_000, 40, &cancel, 7).expect("a move");
    assert!(p.is_legal(again, 2), "iteration cap stops it too");
}

#[test]
fn bot_stops_when_cancelled_and_passes_when_ahead_after_a_pass() {
    let cancel = AtomicBool::new(true);
    let start = Instant::now();
    let _ = think(&Position::empty(), 2, false, 60_000, u32::MAX, &cancel, 1);
    assert!(start.elapsed() < Duration::from_secs(2));
    let cancel = AtomicBool::new(false);
    // white leads (komi) and black just passed: pass to end the game
    assert_eq!(think(&split_board(), 2, true, 100, 50, &cancel, 1), None);
    assert!(think(&split_board(), 2, false, 100, 50, &cancel, 1).is_some());
}

#[test]
fn bot_never_fills_its_only_eye() {
    // white owns a ring with one eye at (0,0) and nothing else to play but that eye
    let mut p = Position::empty();
    for i in 0..CELLS {
        p.c[i] = 2;
    }
    p.c[at(0, 0)] = 0;
    p.c[at(4, 4)] = 0;
    let cancel = AtomicBool::new(false);
    assert_eq!(
        think(&p, 2, false, 100, 50, &cancel, 5),
        None,
        "only eyes left: pass"
    );
}

#[test]
fn game_bot_answers_on_the_thinker_and_input_never_blocks() {
    let mut g = Go::fresh(Level::Easy, 2);
    g.cx = 4;
    g.cy = 4;
    assert!(g.key(GameKey::Enter));
    assert!(!g.tick(33), "first tick only starts the search");
    assert!(g.thinker.is_some());
    assert!(g.key(GameKey::Left), "cursor still moves while thinking");
    wait_for_bot(&mut g);
    assert_eq!(g.turn, 1);
    assert_eq!(
        g.cells.iter().filter(|&&v| v == 2).count() + g.passes as usize,
        1
    );
    assert_eq!(g.moves, 2);
}

#[test]
fn bot_ends_the_game_with_a_pass_when_ahead() {
    let mut g = game_with(&split_board());
    assert!(g.key(GameKey::Char('x')));
    wait_for_bot(&mut g);
    assert!(g.over());
    assert_eq!(g.outcome(), Some(Outcome::Lost));
    assert_eq!(g.note, "bot passed");
}

#[test]
fn save_load_roundtrip_restarts_thinking() {
    let mut g = Go::fresh(Level::Easy, 6);
    g.key(GameKey::Enter);
    g.tick(33);
    assert!(g.thinker.is_some());
    let v = g.save();
    let mut back = load(&v).expect("loads");
    assert_eq!(back.save(), v);
    let start = Instant::now();
    while back.moves() < 2 {
        back.tick(33);
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "bot answers after load"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut bad = v.clone();
    bad["cells"] = serde_json::json!([0, 1]);
    assert!(load(&bad).is_none());
    let mut bad = v.clone();
    bad["turn"] = serde_json::json!(0);
    assert!(load(&bad).is_none());
    assert!(load(&serde_json::json!(5)).is_none());
}

#[test]
fn facts_and_status_describe_the_game() {
    let mut g = Go::fresh(Level::Normal, 1);
    assert_eq!(g.status(), "–");
    g.key(GameKey::Enter);
    assert_eq!(g.status(), "◐ move 1");
    let f = g.facts();
    assert!(f.iter().any(|(k, v)| k == "last move" && v == "e5"));
    assert!(f.iter().any(|(k, _)| k == "captures"));
    assert_eq!(g.moves(), 1);
}

#[test]
fn draws_at_any_size() {
    let mut g = game_with(&split_board());
    g.ko = Some(at(0, 0));
    g.key(GameKey::Enter);
    for (w, h) in [
        (0, 0),
        (1, 1),
        (47, 13),
        (48, 12),
        (48, 13),
        (80, 24),
        (250, 70),
    ] {
        let area = Rect::new(0, 0, w, h);
        let mut buf = Buffer::empty(area);
        g.draw(&mut buf, area);
    }
    let area = Rect::new(0, 0, 80, 24);
    let mut buf = Buffer::empty(area);
    g.draw(&mut buf, area);
    let text: String = buf.content().iter().map(|c| c.symbol()).collect();
    assert!(text.contains("go 9×9") && text.contains("komi 6.5") && text.contains('●'));
}
