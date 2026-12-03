use super::bot::{best_move, depth_for};
use super::rules::{Board, pit, store};
use super::*;

/// A board with exactly these pit contents (stores start empty); the rest of the 48 seeds go
/// into the bot's store so the total stays valid.
fn board(mine: [u8; 6], theirs: [u8; 6]) -> Board {
    let mut b = Board { p: [0; 14] };
    for i in 0..6 {
        b.p[pit(0, i)] = mine[i];
        b.p[pit(1, i)] = theirs[i];
    }
    b
}

fn game() -> Mancala {
    Mancala::fresh(Level::Normal, 1)
}

#[test]
fn start_position_and_first_sow() {
    let mut b = Board::new();
    assert_eq!(b.p.iter().map(|&x| x as u32).sum::<u32>(), 48);
    let m = b.play(0, 2).unwrap();
    // 4 seeds from pit 2 land in pits 3, 4, 5 and the store: extra turn
    assert!(m.extra && m.captured == 0 && !m.over);
    assert_eq!(b.p[store(0)], 1);
    assert_eq!(b.p[pit(0, 2)], 0);
    assert!(b.play(0, 2).is_none(), "empty pit");
    assert!(b.play(0, 6).is_none(), "out of range");
}

#[test]
fn sowing_skips_the_opponents_store() {
    let mut b = board([1, 1, 1, 0, 0, 10], [1, 1, 1, 1, 1, 1]);
    b.play(0, 5);
    // 10 seeds: store, 6 bot pits, then wraps past the bot store into pits 0, 1, 2
    assert_eq!(b.p[store(1)], 0);
    assert_eq!(b.p[store(0)], 1);
    assert_eq!(b.p[pit(0, 0)], 2);
    assert_eq!(b.p[pit(0, 2)], 2);
    assert_eq!(b.p[pit(1, 5)], 2);
}

#[test]
fn capture_takes_the_opposite_pit() {
    // pit 0 has 1 seed, pit 1 is empty: the seed lands there; opposite is bot pit 4 (12 - 1 - 7)
    let mut b = board([1, 0, 0, 0, 0, 3], [0, 0, 0, 0, 5, 1]);
    let m = b.play(0, 0).unwrap();
    assert_eq!(m.captured, 6);
    assert_eq!(b.p[store(0)], 6);
    assert_eq!(b.p[pit(0, 1)], 0);
    assert_eq!(b.p[pit(1, 4)], 0);
    assert!(!m.extra);
}

#[test]
fn no_capture_when_opposite_is_empty_or_pit_was_not_empty() {
    let mut b = board([1, 0, 0, 0, 2, 3], [0, 0, 0, 0, 0, 4]);
    let m = b.play(0, 0).unwrap();
    assert_eq!(m.captured, 0);
    assert_eq!(b.p[pit(0, 1)], 1);
    let mut c = board([1, 2, 0, 0, 0, 3], [0, 0, 0, 0, 5, 0]);
    assert_eq!(c.play(0, 0).unwrap().captured, 0);
}

#[test]
fn bot_capture_mirrors_yours() {
    // bot pit 7 (index 0) has 1 seed into empty bot pit 8; opposite is your pit 12 - 8 = 4
    let mut b = board([0, 0, 0, 0, 6, 1], [1, 0, 0, 0, 0, 2]);
    let m = b.play(1, 0).unwrap();
    assert_eq!(m.captured, 7);
    assert_eq!(b.p[store(1)], 7);
    assert_eq!(b.p[pit(0, 4)], 0);
}

#[test]
fn extra_turn_when_landing_in_own_store() {
    let mut b = board([0, 0, 0, 0, 0, 1], [1, 1, 1, 1, 1, 1]);
    let m = b.play(0, 5).unwrap();
    assert!(m.extra || m.over);
    let mut b = board([0, 0, 1, 0, 0, 3], [1, 1, 1, 1, 1, 1]);
    assert!(!b.play(0, 2).unwrap().extra);
    let mut b = board([0, 0, 0, 0, 3, 5], [2, 0, 0, 0, 0, 0]);
    assert!(b.play(0, 3).is_none());
    assert!(
        !b.play(0, 4).unwrap().extra,
        "3 seeds from pit 4 overshoot the store"
    );
}

#[test]
fn game_ends_when_a_side_is_empty_and_the_rest_is_swept() {
    let mut b = board([0, 0, 0, 0, 0, 1], [3, 0, 0, 0, 0, 0]);
    b.p[store(0)] = 20;
    b.p[store(1)] = 24;
    let m = b.play(0, 5).unwrap();
    assert!(m.over && !m.extra);
    assert_eq!(b.p[store(0)], 21);
    assert_eq!(b.p[store(1)], 27);
    assert!(b.is_over());
    assert_eq!(b.seeds_on(0) + b.seeds_on(1), 0);
}

#[test]
fn full_game_result_and_draw() {
    let mut g = game();
    g.pits = vec![0; 14];
    g.pits[pit(0, 5)] = 1;
    g.pits[pit(1, 0)] = 1;
    g.pits[store(0)] = 23;
    g.pits[store(1)] = 23;
    g.cursor = 5;
    assert!(g.key(GameKey::Enter));
    assert_eq!(g.outcome(), Some(Outcome::Draw));
    assert_eq!(g.status(), "draw");
    assert!(g.key(GameKey::Space), "restarts");
    assert_eq!(g.outcome(), None);
}

#[test]
fn win_and_loss_outcomes() {
    let mut g = game();
    g.pits = vec![0; 14];
    g.pits[pit(0, 5)] = 1;
    g.pits[store(0)] = 30;
    g.pits[store(1)] = 17;
    g.cursor = 5;
    g.key(GameKey::Enter);
    assert_eq!(g.outcome(), Some(Outcome::Won));
}

#[test]
fn bot_takes_the_extra_turn_chain_and_captures() {
    // bot pit 5 (index 12) holds 1: lands in its store. Depth 1 sees the +1.
    let b = board([4, 4, 4, 4, 4, 4], [2, 3, 3, 0, 0, 1]);
    let mut rng = Rng::new(1);
    assert_eq!(best_move(&b, 2, 0.0, &mut rng), Some(5));
    // a capture available: bot pit 0 -> empty pit 1, your opposite pit (index 4) is big
    let b = board([0, 0, 0, 0, 9, 1], [1, 0, 0, 0, 0, 3]);
    assert_eq!(best_move(&b, 1, 0.0, &mut rng), Some(0));
}

#[test]
fn bot_moves_are_legal_for_every_level() {
    let b = Board::new();
    let mut rng = Rng::new(5);
    for level in [Level::Easy, Level::Normal, Level::Hard] {
        let d = depth_for(level).min(4);
        let i = best_move(&b, d, 0.3, &mut rng).unwrap();
        assert!(b.can_play(1, i));
    }
    assert!(depth_for(Level::Easy) < depth_for(Level::Hard));
    assert_eq!(depth_for(Level::Hard), 8);
    let none = board([1, 0, 0, 0, 0, 0], [0; 6]);
    assert_eq!(best_move(&none, 3, 0.0, &mut rng), None);
}

#[test]
fn bot_plays_a_whole_game_with_the_tick() {
    let mut g = Mancala::fresh(Level::Easy, 11);
    for _ in 0..400 {
        if g.result.is_some() {
            break;
        }
        if g.turn == 0 {
            let i = (0..6).find(|&i| g.board().can_play(0, i)).unwrap();
            g.cursor = i;
            assert!(g.key(GameKey::Enter));
        } else {
            assert!(!g.tick(BOT_DELAY_MS - 1));
            assert!(g.tick(1));
        }
        assert_eq!(g.board().p.iter().map(|&x| x as u32).sum::<u32>(), 48);
    }
    assert!(g.result.is_some(), "game finishes");
}

#[test]
fn keys_and_turn_gating() {
    let mut g = game();
    assert!(g.key(GameKey::Left) && g.cursor == 1);
    assert!(g.key(GameKey::Digit(6)) && g.cursor == 5);
    assert!(!g.key(GameKey::Right));
    g.turn = 1;
    assert!(!g.key(GameKey::Enter));
    g.turn = 0;
    g.pits[pit(0, 5)] = 0;
    g.pits[store(0)] += 4;
    assert!(!g.key(GameKey::Enter), "empty pit is ignored");
}

#[test]
fn save_load_roundtrip_and_bad_data() {
    let mut g = Mancala::fresh(Level::Hard, 4);
    g.key(GameKey::Enter);
    g.tick(5000);
    let v = g.save();
    let back = load(&v).expect("loads");
    assert_eq!(back.save(), v);
    assert_eq!(back.level(), Level::Hard);
    let mut bad = v.clone();
    bad["pits"] = serde_json::json!([1, 2, 3]);
    assert!(load(&bad).is_none());
    let mut bad = v.clone();
    bad["turn"] = serde_json::json!(5);
    assert!(load(&bad).is_none());
}

#[test]
fn draws_at_any_size_and_shows_stores() {
    let mut g = game();
    g.key(GameKey::Enter);
    for (w, h) in [
        (0, 0),
        (1, 1),
        (49, 8),
        (50, 7),
        (50, 8),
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
    assert!(text.contains("mancala") && text.contains("you") && text.contains("bot"));
}
