use super::bot::{best_move, depth_for};
use super::rules::{Board, H, W, idx};
use super::*;

/// Rows top to bottom, '.' empty, 'X' = you (1), 'O' = bot (2). Short rows are padded.
fn board_from(rows: &[&str]) -> Board {
    let mut b = Board::empty();
    let skip = H - rows.len();
    for (r, line) in rows.iter().enumerate() {
        for (c, ch) in line.chars().enumerate() {
            b.c[idx(r + skip, c)] = match ch {
                'X' => 1,
                'O' => 2,
                _ => 0,
            };
        }
    }
    b
}

fn game() -> Connect4 {
    Connect4::fresh(Level::Normal, 1)
}

#[test]
fn discs_fall_and_columns_fill() {
    let mut b = Board::empty();
    for i in 0..H {
        assert_eq!(b.put(2, 1), Some(H - 1 - i));
    }
    assert_eq!(b.put(2, 1), None);
    assert_eq!(b.drop_row(W), None);
}

#[test]
fn horizontal_vertical_and_both_diagonals_win() {
    let h = board_from(&[".XXXX.."]);
    assert!(h.wins_at(5, 2));
    let v = board_from(&["O", "O", "O", "O"]);
    assert!(v.wins_at(2, 0));
    let up = board_from(&["...X...", "..XO...", ".XOO...", "XOOO..."]);
    assert!(up.wins_at(5, 0) && up.wins_at(2, 3));
    assert_eq!(up.win_line(3, 2).len(), 4);
    let down = board_from(&["X......", "OX.....", "OOX....", "OOOX..."]);
    assert!(down.wins_at(2, 0) && down.wins_at(5, 3));
    let none = board_from(&["XXX.XXX"]);
    assert!(!none.wins_at(5, 0));
}

#[test]
fn playing_a_win_ends_the_game() {
    let mut g = game();
    for r in 3..6 {
        g.cells[idx(r, 4)] = 1;
    }
    g.cursor = 4;
    assert!(g.key(GameKey::Space));
    assert_eq!(g.outcome(), Some(Outcome::Won));
    assert_eq!(g.line.len(), 4);
    assert_eq!(g.status(), "won");
    assert!(!g.tick(5000));
    assert!(g.key(GameKey::Enter), "enter restarts");
    assert_eq!(g.outcome(), None);
    assert_eq!(g.moves, 0);
}

#[test]
fn full_board_is_a_draw() {
    let mut g = game();
    let pat = [
        "XXOOXXO", "OOXXOOX", "XXOOXXO", "OOXXOOX", "XXOOXXO", "OOXXOOX",
    ];
    g.cells = board_from(&pat).c.to_vec();
    g.cells[idx(0, 0)] = 0;
    g.turn = 1;
    assert!(g.play(0));
    assert_eq!(g.result, Some(3));
    assert_eq!(g.outcome(), Some(Outcome::Draw));
}

#[test]
fn bot_takes_an_immediate_win() {
    let b = board_from(&["O", "OX", "OXX"]);
    let mut rng = Rng::new(1);
    assert_eq!(best_move(&b, 2, 3, 0.0, &mut rng), Some(0));
}

#[test]
fn bot_blocks_an_immediate_loss() {
    let b = board_from(&["O.....", "XXX.O.."]);
    let mut rng = Rng::new(1);
    for depth in 2..=4 {
        assert_eq!(
            best_move(&b, 2, depth, 0.0, &mut rng),
            Some(3),
            "depth {depth}"
        );
    }
}

#[test]
fn bot_move_is_legal_and_levels_differ_in_depth() {
    assert!(depth_for(Level::Easy) < depth_for(Level::Normal));
    assert_eq!(depth_for(Level::Hard), 7);
    let mut b = Board::empty();
    for _ in 0..H {
        b.put(3, 1);
    }
    let mut rng = Rng::new(4);
    for level in [Level::Easy, Level::Normal] {
        let d = depth_for(level).min(3);
        let col = best_move(&b, 2, d, 0.5, &mut rng).unwrap();
        assert!(b.drop_row(col).is_some());
    }
    let full = Board::from_slice(&[1; 42]).unwrap();
    assert_eq!(best_move(&full, 2, 2, 0.0, &mut rng), None);
}

#[test]
fn game_bot_replies_after_the_delay() {
    let mut g = Connect4::fresh(Level::Easy, 3);
    assert!(g.key(GameKey::Enter));
    assert_eq!(g.turn, 2);
    assert!(!g.tick(BOT_DELAY_MS - 1));
    assert!(g.tick(1));
    assert_eq!(g.turn, 1);
    assert_eq!(g.moves, 2);
    assert_eq!(g.status(), "◐ move 2");
}

#[test]
fn cursor_keys_and_digits() {
    let mut g = game();
    assert!(g.key(GameKey::Left) && g.cursor == 2);
    assert!(g.key(GameKey::Digit(7)) && g.cursor == 6);
    assert!(!g.key(GameKey::Right));
    assert!(!g.key(GameKey::Digit(7)));
    assert!(!g.key(GameKey::Digit(9)));
    g.turn = 2;
    assert!(!g.key(GameKey::Enter), "not your turn");
}

#[test]
fn save_load_roundtrip_and_bad_data() {
    let mut g = Connect4::fresh(Level::Easy, 9);
    g.key(GameKey::Enter);
    g.tick(1000);
    let v = g.save();
    let back = load(&v).expect("loads");
    assert_eq!(back.save(), v);
    assert_eq!(back.level(), Level::Easy);
    assert!(load(&serde_json::json!({"cells": [1]})).is_none());
    let mut bad = v.clone();
    bad["cursor"] = serde_json::json!(99);
    assert!(load(&bad).is_none());
}

#[test]
fn draws_at_any_size() {
    let mut g = game();
    g.key(GameKey::Enter);
    for (w, h) in [
        (0, 0),
        (1, 1),
        (22, 9),
        (31, 10),
        (32, 10),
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
    assert!(text.contains("connect four") && text.contains('●'));
}
