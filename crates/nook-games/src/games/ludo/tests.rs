use super::rules::{HOME, dest, is_safe, ring_index};
use super::*;

fn ludo() -> Ludo {
    Ludo::fresh(Level::Normal, 1)
}

/// Put the game in the Pick phase for `p` with `die`.
fn pick(g: &mut Ludo, p: u8, die: u8) {
    g.turn = p;
    g.die = die;
    g.phase = Phase::Pick;
}

#[test]
fn needs_a_six_to_leave_the_yard() {
    assert_eq!(dest(-1, 5), None);
    assert_eq!(dest(-1, 6), Some(0));
    let mut g = ludo();
    pick(&mut g, 0, 6);
    assert!(g.choose(2));
    assert_eq!(g.tokens[0][2], 0);
    assert_eq!(g.turn, 0, "a six rolls again");
    assert_eq!(g.phase, Phase::Roll);
}

#[test]
fn exact_roll_to_finish() {
    assert_eq!(dest(54, 3), None);
    assert_eq!(dest(54, 2), Some(HOME));
    let mut g = ludo();
    g.tokens[0] = [55, -1, -1, -1];
    assert_eq!(g.legal(0, 1), vec![0]);
    assert!(g.legal(0, 2).is_empty());
}

#[test]
fn capture_sends_home_but_safe_squares_protect() {
    let mut g = ludo();
    // Player 0 pos 5 is ring 5; amber (1) pos 44 is ring (13 + 44) % 52 = 5.
    g.tokens[0][0] = 3;
    g.tokens[1][0] = 44;
    pick(&mut g, 0, 2);
    assert!(g.choose(0));
    assert_eq!(g.tokens[1][0], -1);
    assert_eq!(g.log.last().unwrap().text, "captured amber · 2");
    // Ring 8 is a star: no capture.
    let mut g = ludo();
    g.tokens[0][0] = 6;
    g.tokens[1][0] = 47; // ring 60 % 52 = 8
    pick(&mut g, 0, 2);
    assert!(g.choose(0));
    assert_eq!(g.tokens[1][0], 47);
    assert!(is_safe(8) && is_safe(13) && !is_safe(5));
}

#[test]
fn home_column_is_off_the_ring() {
    assert_eq!(ring_index(0, 50), Some(50));
    assert_eq!(ring_index(0, 51), None);
    assert_eq!(ring_index(1, 0), Some(13));
    assert_eq!(ring_index(3, 20), Some((39 + 20) % 52));
}

#[test]
fn three_sixes_lose_the_turn() {
    let mut g = ludo();
    g.sixes = 2;
    // Find a seed whose first roll is a six.
    for seed in 0..200 {
        let mut t = g.clone();
        t.rng = Rng::new(seed);
        t.roll();
        if t.log.last().is_some_and(|l| l.text.contains("three sixes")) {
            assert_eq!(t.turn, 1);
            return;
        }
    }
    panic!("no six rolled in 200 seeds");
}

#[test]
fn stuck_roll_passes_the_turn() {
    let mut g = ludo();
    for seed in 0..200 {
        let mut t = g.clone();
        t.rng = Rng::new(seed);
        t.roll();
        if t.log.last().is_some_and(|l| l.text.ends_with("stuck")) {
            assert_eq!(t.turn, 1);
            assert_eq!(t.phase, Phase::Roll);
            return;
        }
    }
    g.roll();
    panic!("never stuck");
}

#[test]
fn win_detection_and_outcome() {
    let mut g = ludo();
    g.tokens[0] = [HOME, HOME, HOME, 53];
    pick(&mut g, 0, 3);
    assert!(g.choose(3));
    assert_eq!(g.winner, Some(0));
    assert_eq!(g.outcome(), Some(Outcome::Won));
    assert_eq!(g.status(), "won");
    assert!(!g.key(GameKey::Space));
    let mut g = ludo();
    g.tokens[2] = [HOME, HOME, HOME, 52];
    pick(&mut g, 2, 4);
    assert!(g.choose(3));
    assert_eq!(g.outcome(), Some(Outcome::Lost));
}

#[test]
fn keys_roll_and_pick() {
    let mut g = ludo();
    assert!(!g.key(GameKey::Digit(1)));
    g.tokens[0] = [10, 20, -1, -1];
    pick(&mut g, 0, 3);
    assert!(!g.key(GameKey::Digit(3)), "token 3 is in the yard, 3 cannot leave");
    assert!(g.key(GameKey::Digit(2)));
    assert_eq!(g.tokens[0][1], 23);
    assert_eq!(g.turn, 1);
    assert!(!g.key(GameKey::Space), "not the human's turn");
}

#[test]
fn bots_wait_and_then_act() {
    let mut g = ludo();
    g.turn = 1;
    assert!(!g.tick(499));
    assert!(g.tick(1));
    assert!(g.moves > 0 || !g.log.is_empty());
}

#[test]
fn bot_priorities() {
    let mut g = Ludo::fresh(Level::Hard, 3);
    // Capture beats entering the home column.
    g.tokens[1] = [20, 30, -1, -1];
    g.tokens[0] = [-1; 4];
    g.tokens[2][0] = 9; // red pos 9 -> ring 35
    g.turn = 1;
    g.die = 2; // amber token 0: pos 22 -> ring 35 captures red
    g.phase = Phase::Pick;
    assert_eq!(g.bot_choice(), Some(0));
    // Leaving the yard on a six beats a plain advance.
    let mut g = Ludo::fresh(Level::Hard, 3);
    g.tokens[1] = [-1, 10, -1, -1];
    g.turn = 1;
    g.die = 6;
    g.phase = Phase::Pick;
    assert_eq!(g.bot_choice(), Some(0));
    // Finishing beats everything else.
    g.tokens[1] = [-1, 54, 10, -1];
    g.die = 2;
    assert_eq!(g.bot_choice(), Some(1));
}

#[test]
fn save_load_round_trip() {
    let mut g = ludo();
    g.tokens[0][0] = 7;
    g.turn = 2;
    g.tick(0);
    for _ in 0..30 {
        g.tick(500);
    }
    let v = g.save();
    let back = load(&v).expect("loads");
    assert_eq!(back.save(), v);
    assert!(load(&serde_json::json!({"turn": 9})).is_none());
    let mut bad = v.clone();
    bad["tokens"][0][0] = serde_json::json!(99);
    assert!(load(&bad).is_none());
}

/// Every seed and level: bots (also standing in for the human) only play legal moves and the
/// game ends within the move cap.
#[test]
fn bots_play_whole_games_legally() {
    let mut finished = 0;
    for seed in 0..24u64 {
        for level in [Level::Easy, Level::Normal, Level::Hard] {
            let mut g = Ludo::fresh(level, seed);
            for _ in 0..20_000 {
                if g.winner.is_some() {
                    break;
                }
                if g.phase == Phase::Pick {
                    let p = g.turn as usize;
                    let legal = g.legal(p, g.die);
                    let t = g.bot_choice().expect("a legal move exists in Pick");
                    assert!(legal.contains(&t));
                    assert!(g.choose(t));
                } else {
                    g.roll();
                }
                assert!(g.tokens.iter().flatten().all(|t| (-1..=HOME).contains(t)));
            }
            if g.winner.is_some() {
                finished += 1;
                assert!(g.valid());
            }
        }
    }
    assert_eq!(finished, 72, "every game finishes inside the cap");
}

#[test]
fn draws_at_every_size() {
    let g = ludo();
    for (w, h) in [(0, 0), (1, 1), (30, 10), (62, 17), (200, 60)] {
        let area = Rect::new(0, 0, w, h);
        let mut buf = Buffer::empty(area);
        g.draw(&mut buf, area);
    }
    let area = Rect::new(0, 0, 80, 24);
    let mut buf = Buffer::empty(area);
    g.draw(&mut buf, area);
    let text: String = buf.content().iter().map(|c| c.symbol()).collect();
    for k in ["Your turn", "░", "✦", "⌂"] {
        assert!(text.contains(k), "missing {k}: {text}");
    }
}

#[test]
fn facts_show_home_counts() {
    let mut g = ludo();
    g.tokens[0][0] = HOME;
    g.tokens[2][1] = HOME;
    g.tokens[2][2] = HOME;
    let f = g.facts();
    assert_eq!(f[0], ("home".to_string(), "1 · 0 · 2 · 0".to_string()));
}
