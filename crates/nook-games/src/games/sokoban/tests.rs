use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::levels::{self, TOTAL};
use super::rules::{self, Board};
use super::solver::solve;
use super::*;

fn board(rows: &[&str]) -> Board {
    Board::parse(rows).unwrap()
}

#[test]
fn every_level_is_solvable() {
    for idx in 0..TOTAL {
        let b = levels::board(idx);
        assert!(
            !rules::solved(&b, &b.boxes),
            "level {} starts solved",
            idx + 1
        );
        let pushes = solve(&b, 400_000);
        assert!(
            pushes.is_some(),
            "level {} not solved (or too big): {:?}",
            idx + 1,
            b
        );
    }
}

#[test]
fn levels_are_deterministic_and_distinct() {
    assert_eq!(levels::board(30), levels::board(30));
    assert_ne!(levels::board(30), levels::board(31));
    assert_eq!(levels::board(999), levels::board(TOTAL - 1));
}

#[test]
fn generator_is_solvable_for_many_seeds() {
    for seed in 0..30 {
        let b = levels::generate(seed, 7, 6, 3, 15, 3);
        assert!(solve(&b, 200_000).is_some(), "seed {seed}");
    }
}

#[test]
fn moves_pushes_and_blocking() {
    let b = board(&["#######", "#@ $ .#", "#######"]);
    let (mut boxes, mut p) = (b.boxes.clone(), b.player);
    assert_eq!(rules::step(&b, &mut boxes, &mut p, 0), None); // wall above
    assert_eq!(rules::step(&b, &mut boxes, &mut p, 3), Some(false));
    assert_eq!(rules::step(&b, &mut boxes, &mut p, 3), Some(true)); // pushes the box
    assert_eq!(boxes, vec![11]);
    assert_eq!(rules::step(&b, &mut boxes, &mut p, 3), Some(true));
    assert_eq!(boxes, vec![12]);
    assert!(rules::solved(&b, &boxes));
    assert_eq!(rules::step(&b, &mut boxes, &mut p, 3), None); // box against the wall
}

#[test]
fn two_boxes_in_a_row_do_not_move() {
    let b = board(&["######", "#@$$.#", "#  . #", "######"]);
    let (mut boxes, mut p) = (b.boxes.clone(), b.player);
    assert_eq!(rules::step(&b, &mut boxes, &mut p, 3), None);
    assert_eq!(p, b.player);
}

#[test]
fn undo_restores_everything() {
    let mut g = Sokoban::fresh(Level::Easy, 1);
    g.enter(3);
    let before = g.save();
    for k in [
        GameKey::Up,
        GameKey::Right,
        GameKey::Left,
        GameKey::Down,
        GameKey::Down,
    ] {
        g.key(k);
    }
    while g.undo() {}
    assert_eq!(g.hist.len(), 0);
    assert_eq!(g.boxes, g.board.boxes);
    assert_eq!(g.player, g.board.player);
    // total_moves is a lifetime counter and stays; everything else matches.
    let mut after = g.save();
    after["total_moves"] = before["total_moves"].clone();
    assert_eq!(after, before);
}

#[test]
fn playing_level_one_counts_and_records_best() {
    let mut g = Sokoban::fresh(Level::Easy, 1);
    g.enter(0);
    assert!(g.key(GameKey::Right));
    assert!(g.solved);
    assert_eq!((g.hist.len(), g.pushes()), (1, 1));
    assert_eq!(g.best[0], Some(1));
    assert!(!g.key(GameKey::Left), "no moves while solved");
    assert!(g.key(GameKey::Enter));
    assert_eq!(g.idx, 1);
    assert!(g.key(GameKey::Char('r')) && g.hist.is_empty());
    assert_eq!(g.status(), "◐ level 2");
}

#[test]
fn last_level_solved_is_a_win() {
    let mut g = Sokoban::fresh(Level::Hard, 1);
    g.enter(TOTAL - 1);
    assert_eq!(g.outcome(), None);
    g.boxes = g.board.boxes.clone();
    for (k, b) in g.boxes.iter_mut().enumerate() {
        *b = g
            .board
            .goal
            .iter()
            .enumerate()
            .filter(|(_, g)| **g)
            .nth(k)
            .unwrap()
            .0;
    }
    g.solved = true;
    assert_eq!(g.outcome(), Some(Outcome::Won));
}

#[test]
fn bands_by_level() {
    for (l, lo) in [(Level::Easy, 0), (Level::Normal, 15), (Level::Hard, 30)] {
        for seed in 0..20 {
            let g = Sokoban::fresh(l, seed);
            assert!((lo..lo + 5).contains(&g.idx));
        }
    }
}

#[test]
fn save_load_round_trip_mid_game() {
    let mut g = Sokoban::fresh(Level::Normal, 9);
    for k in [
        GameKey::Up,
        GameKey::Left,
        GameKey::Down,
        GameKey::Right,
        GameKey::Right,
    ] {
        g.key(k);
    }
    let saved = g.save();
    let back = load(&saved).expect("loads");
    assert_eq!(back.save(), saved);
    assert_eq!(back.moves(), g.moves());
}

#[test]
fn load_rejects_bad_data() {
    let g = Sokoban::fresh(Level::Easy, 1);
    let mut v = g.save();
    v["idx"] = serde_json::json!(500);
    assert!(load(&v).is_none());
    let mut v = g.save();
    v["hist"] = serde_json::json!([[0, true]]);
    assert!(load(&v).is_none());
    let mut v = g.save();
    v["player"] = serde_json::json!(0);
    assert!(load(&v).is_none());
    assert!(load(&serde_json::json!({})).is_none());
}

#[test]
fn draws_at_every_size() {
    let g = Sokoban::fresh(Level::Hard, 3);
    for (w, h) in [(0, 0), (1, 1), (10, 4), (80, 24), (200, 60)] {
        let area = Rect::new(0, 0, w, h);
        let mut buf = Buffer::empty(area);
        g.draw(&mut buf, area);
    }
    let area = Rect::new(0, 0, 80, 24);
    let mut buf = Buffer::empty(area);
    g.draw(&mut buf, area);
    let text: String = buf.content().iter().map(|c| c.symbol()).collect();
    assert!(text.contains("level") && text.contains("◖◗"));
}
