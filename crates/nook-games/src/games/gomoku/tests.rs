use super::bot::{best_move, candidates, gain};
use super::rules::{Board, N, idx};
use super::*;

fn put(b: &mut Board, stones: &[(usize, usize)], p: u8) {
    for &(x, y) in stones {
        b.c[idx(x, y)] = p;
    }
}

fn game() -> Gomoku {
    Gomoku::fresh(Level::Normal, 1)
}

#[test]
fn five_in_every_direction_wins() {
    let dirs = [(1i32, 0i32), (0, 1), (1, 1), (1, -1)];
    for (dx, dy) in dirs {
        let mut b = Board::empty();
        let cells: Vec<(usize, usize)> = (0..5)
            .map(|k| ((5 + dx * k) as usize, (5 + dy * k) as usize))
            .collect();
        put(&mut b, &cells, 1);
        for &(x, y) in &cells {
            assert!(b.wins_at(x, y), "dir {dx},{dy}");
        }
        assert_eq!(b.five_line(5, 5).len(), 5);
    }
}

#[test]
fn four_and_broken_five_do_not_win_but_six_does() {
    let mut b = Board::empty();
    put(&mut b, &[(2, 2), (3, 2), (4, 2), (5, 2)], 1);
    assert!(!b.wins_at(2, 2));
    put(&mut b, &[(7, 2)], 1);
    assert!(!b.wins_at(7, 2), "gap at (6, 2)");
    put(&mut b, &[(6, 2)], 1);
    assert_eq!(b.five_line(4, 2).len(), 6, "six in a row also wins");
    let mut mixed = Board::empty();
    put(&mut mixed, &[(0, 0), (1, 0), (3, 0), (4, 0)], 1);
    put(&mut mixed, &[(2, 0)], 2);
    assert!(!mixed.wins_at(0, 0));
}

#[test]
fn edges_are_walls() {
    let mut b = Board::empty();
    put(&mut b, &[(N - 1, 0), (N - 2, 0), (N - 3, 0), (N - 4, 0)], 1);
    assert!(!b.wins_at(N - 1, 0));
    assert_eq!(b.get(-1, 0), 3);
    assert_eq!(b.get(0, N as i32), 3);
}

#[test]
fn playing_five_ends_the_game_and_blocks_further_moves() {
    let mut g = game();
    for x in 3..7 {
        g.cells[idx(x, 7)] = 1;
    }
    g.cx = 7;
    g.cy = 7;
    assert!(g.key(GameKey::Enter));
    assert_eq!(g.outcome(), Some(Outcome::Won));
    assert_eq!(g.line.len(), 5);
    assert_eq!(g.status(), "won");
    assert!(!g.play(0, 0));
    assert!(g.key(GameKey::Space), "restart");
    assert_eq!(g.outcome(), None);
}

#[test]
fn occupied_cells_and_wrong_turn_are_rejected() {
    let mut g = game();
    assert!(g.key(GameKey::Enter));
    g.turn = 1;
    assert!(!g.key(GameKey::Enter), "cell taken");
    g.turn = 2;
    g.key(GameKey::Left);
    assert!(!g.key(GameKey::Enter), "bot's turn");
}

#[test]
fn cursor_stops_at_the_edges() {
    let mut g = game();
    for _ in 0..30 {
        g.key(GameKey::Left);
        g.key(GameKey::Up);
    }
    assert_eq!((g.cx, g.cy), (0, 0));
    assert!(!g.key(GameKey::Left) && !g.key(GameKey::Up));
    for _ in 0..30 {
        g.key(GameKey::Right);
        g.key(GameKey::Down);
    }
    assert_eq!((g.cx, g.cy), (N - 1, N - 1));
}

#[test]
fn full_board_is_a_draw() {
    let mut g = game();
    // columns of two colours in a pattern that never makes five
    for y in 0..N {
        for x in 0..N {
            g.cells[idx(x, y)] = if (x / 2 + y) % 2 == 0 { 1 } else { 2 };
        }
    }
    g.cells[idx(0, 0)] = 0;
    g.turn = 1;
    assert!(g.play(0, 0));
    assert_eq!(g.result, Some(3));
    assert_eq!(g.outcome(), Some(Outcome::Draw));
}

#[test]
fn bot_wins_when_it_can_and_blocks_when_it_must() {
    let mut rng = Rng::new(1);
    let mut b = Board::empty();
    put(&mut b, &[(3, 3), (4, 3), (5, 3), (6, 3)], 2);
    put(&mut b, &[(3, 4), (4, 4), (5, 4), (6, 4)], 1);
    for level in [Level::Normal, Level::Hard] {
        let (x, y) = best_move(&b, 2, level, &mut rng).unwrap();
        assert!(
            b.c[idx(x, y)] == 0 && y == 3 && (x == 2 || x == 7),
            "win at {x},{y}"
        );
    }
    let mut b = Board::empty();
    put(&mut b, &[(3, 3), (4, 3), (5, 3), (6, 3)], 1);
    put(&mut b, &[(3, 4), (4, 5)], 2);
    for level in [Level::Easy, Level::Normal, Level::Hard] {
        let (x, y) = best_move(&b, 2, level, &mut rng).unwrap();
        assert!(y == 3 && (x == 2 || x == 7), "{level:?} blocked at {x},{y}");
    }
}

#[test]
fn bot_blocks_an_open_three_and_prefers_fours() {
    let mut rng = Rng::new(2);
    let mut b = Board::empty();
    put(&mut b, &[(6, 7), (7, 7), (8, 7)], 1);
    put(&mut b, &[(7, 6)], 2);
    let (x, y) = best_move(&b, 2, Level::Hard, &mut rng).unwrap();
    assert!(
        y == 7 && (x == 5 || x == 9),
        "blocked an open three at {x},{y}"
    );
    assert!(gain(&b, 5, 7, 1) > gain(&b, 0, 0, 1));
    // an open four beats an open three
    let mut c = Board::empty();
    put(&mut c, &[(3, 3), (4, 3), (5, 3), (3, 8), (3, 9)], 1);
    assert!(gain(&c, 6, 3, 1) > gain(&c, 3, 10, 1));
}

#[test]
fn candidates_stay_near_stones() {
    let b = Board::empty();
    assert_eq!(candidates(&b), vec![(7, 7)]);
    let mut b = Board::empty();
    put(&mut b, &[(0, 0)], 1);
    let c = candidates(&b);
    assert_eq!(c.len(), 8);
    assert!(c.iter().all(|&(x, y)| x <= 2 && y <= 2 && b.get(x, y) == 0));
}

#[test]
fn bot_replies_legally_after_the_delay() {
    let mut g = Gomoku::fresh(Level::Easy, 5);
    assert!(g.key(GameKey::Enter));
    assert!(!g.tick(BOT_DELAY_MS - 1));
    assert!(g.tick(1));
    assert_eq!((g.turn, g.moves), (1, 2));
    assert_eq!(g.cells.iter().filter(|&&v| v == 2).count(), 1);
}

#[test]
fn save_load_roundtrip_and_bad_data() {
    let mut g = Gomoku::fresh(Level::Hard, 8);
    g.key(GameKey::Enter);
    g.tick(1000);
    let v = g.save();
    let back = load(&v).expect("loads");
    assert_eq!(back.save(), v);
    assert_eq!(back.level(), Level::Hard);
    let mut bad = v.clone();
    bad["cells"] = serde_json::json!([0, 1]);
    assert!(load(&bad).is_none());
    let mut bad = v.clone();
    bad["cx"] = serde_json::json!(40);
    assert!(load(&bad).is_none());
}

#[test]
fn draws_at_any_size() {
    let mut g = game();
    g.key(GameKey::Enter);
    for (w, h) in [
        (0, 0),
        (1, 1),
        (31, 18),
        (32, 17),
        (32, 18),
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
    assert!(text.contains("gomoku") && text.contains('●'));
}
