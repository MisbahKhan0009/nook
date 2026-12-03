use super::view::square_xy;
use super::*;

fn game() -> Ladders {
    Ladders::fresh(Level::Normal, 1, 4)
}

/// Roll with a seed found by search so a test can pick the die it needs.
fn roll_die(g: &mut Ladders, die: u8) {
    for seed in 0..500 {
        let mut t = g.clone();
        t.rng = Rng::new(seed);
        t.roll();
        if t.die == die {
            *g = t;
            return;
        }
    }
    panic!("no seed gives {die}");
}

#[test]
fn board_layout_is_sane() {
    let mut starts = std::collections::HashSet::new();
    for &(a, b) in LADDERS.iter() {
        assert!(a < b && b <= GOAL);
        assert!(starts.insert(a));
    }
    for &(a, b) in SNAKES.iter() {
        assert!(a > b && b >= 1 && a < GOAL);
        assert!(starts.insert(a));
    }
    // Targets never start another jump (no chains).
    for &(_, b) in LADDERS.iter().chain(SNAKES.iter()) {
        assert!(!starts.contains(&b));
    }
    assert_eq!(square_xy(1), (0, 0));
    assert_eq!(square_xy(10), (0, 9));
    assert_eq!(square_xy(11), (1, 9));
    assert_eq!(square_xy(100), (9, 0));
}

#[test]
fn ladders_climb_and_snakes_slide() {
    assert_eq!(jump(4), 14);
    assert_eq!(jump(16), 6);
    assert_eq!(jump(5), 5);
    let mut g = game();
    g.pos[0] = 1;
    roll_die(&mut g, 3); // 1 + 3 = 4, ladder to 14
    assert_eq!(g.pos[0], 14);
    assert!(g.log.last().unwrap().text.contains("climbed"));
    let mut g = game();
    g.pos[0] = 10;
    roll_die(&mut g, 6); // 16, snake to 6
    assert_eq!(g.pos[0], 6);
    assert!(g.log.last().unwrap().text.contains("slid"));
}

#[test]
fn exact_roll_needed_for_the_goal() {
    let mut g = game();
    g.pos[0] = 97;
    roll_die(&mut g, 5);
    assert_eq!(g.pos[0], 97, "overshoot stays put");
    assert_eq!(g.turn, 1);
    assert_eq!(g.winner, None);
    let mut g = game();
    g.pos[0] = 97;
    roll_die(&mut g, 3);
    assert_eq!(g.winner, Some(0));
    assert_eq!(g.outcome(), Some(Outcome::Won));
    assert_eq!(g.status(), "won");
    assert!(!g.key(GameKey::Space));
}

#[test]
fn ladder_to_the_goal_wins_and_bot_win_loses() {
    let mut g = game();
    g.pos[1] = 77;
    g.turn = 1;
    roll_die(&mut g, 3); // 80 -> 100
    assert_eq!(g.winner, Some(1));
    assert_eq!(g.outcome(), Some(Outcome::Lost));
}

#[test]
fn turns_rotate_and_bots_wait() {
    let mut g = game();
    assert!(!g.key(GameKey::Char('x')));
    assert!(g.key(GameKey::Space));
    assert_eq!(g.turn, 1);
    assert!(!g.key(GameKey::Space), "not the human's turn");
    assert!(!g.tick(499));
    assert!(g.tick(1));
    assert_eq!(g.turn, 2);
    assert_eq!(g.moves, 2);
}

#[test]
fn save_load_round_trip() {
    let mut g = game();
    g.key(GameKey::Space);
    g.tick(500);
    let v = g.save();
    let back = load(&v).expect("loads");
    assert_eq!(back.save(), v);
    let mut bad = v.clone();
    bad["pos"][0] = serde_json::json!(101);
    assert!(load(&bad).is_none());
    assert!(load(&serde_json::json!({"pos": []})).is_none());
}

#[test]
fn full_games_finish_within_the_cap() {
    for seed in 0..40u64 {
        for n in [2, 3, 4] {
            let mut g = Ladders::fresh(Level::Hard, seed, n);
            let mut rolls = 0;
            while g.winner.is_none() {
                g.roll();
                rolls += 1;
                assert!(g.pos.iter().all(|&p| p <= GOAL));
                assert!(rolls < 5000, "game too long");
            }
            assert!(g.valid());
        }
    }
}

#[test]
fn draws_at_every_size() {
    let mut g = game();
    g.pos = vec![4, 16, 100 - 1, 37];
    for (w, h) in [(0, 0), (1, 1), (30, 10), (62, 19), (200, 60)] {
        let area = Rect::new(0, 0, w, h);
        let mut buf = Buffer::empty(area);
        g.draw(&mut buf, area);
    }
    let area = Rect::new(0, 0, 80, 24);
    let mut buf = Buffer::empty(area);
    g.draw(&mut buf, area);
    let text: String = buf.content().iter().map(|c| c.symbol()).collect();
    assert!(text.contains("Your turn") && text.contains('▲') && text.contains('▼'));
}

#[test]
fn facts_list_every_player() {
    let mut g = game();
    g.pos[2] = 33;
    let f = g.facts();
    assert_eq!(f[0], ("you".to_string(), "start".to_string()));
    assert_eq!(f[2], ("red".to_string(), "33".to_string()));
}
