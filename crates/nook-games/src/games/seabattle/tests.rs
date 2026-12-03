use super::*;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use rules::Shot;

fn ship(len: usize, x: usize, y: usize, horiz: bool) -> Ship {
    Ship { len, x, y, horiz }
}

fn playing(level: Level, seed: u64) -> SeaBattle {
    let mut g = SeaBattle::fresh(level, seed, 0, 0);
    assert!(g.key(GameKey::Char('a')));
    assert_eq!(g.phase, Phase::Play);
    g
}

#[test]
fn placement_validity() {
    let mut f = Fleet::empty();
    assert!(f.can_place(&ship(5, 5, 0, true)));
    assert!(!f.can_place(&ship(5, 6, 0, true)), "runs off the right edge");
    assert!(!f.can_place(&ship(4, 0, 7, false)), "runs off the bottom");
    f.ships.push(ship(5, 0, 0, true));
    assert!(!f.can_place(&ship(3, 2, 0, false)), "overlaps");
    assert!(f.can_place(&ship(3, 0, 1, true)), "touching is allowed");
}

#[test]
fn random_fleets_are_legal() {
    for seed in 0..50 {
        let f = Fleet::random(&mut Rng::new(seed));
        assert_eq!(f.ships.len(), 5);
        assert!(f.valid());
        let total: usize = f.ships.iter().map(|s| s.cells().len()).sum();
        assert_eq!(total, 17);
    }
}

#[test]
fn hit_miss_sink_and_win() {
    let mut f = Fleet::empty();
    for (i, s) in [ship(5, 0, 0, true), ship(4, 0, 1, true), ship(3, 0, 2, true), ship(3, 0, 3, true), ship(2, 0, 4, true)]
        .into_iter()
        .enumerate()
    {
        assert_eq!(FLEET[i].0, s.len);
        f.ships.push(s);
    }
    assert_eq!(f.fire(9, 9), Some(Shot::Miss));
    assert_eq!(f.fire(9, 9), None, "no repeat shots");
    assert_eq!(f.fire(0, 4), Some(Shot::Hit));
    assert_eq!(f.fire(1, 4), Some(Shot::Sunk(4)));
    assert_eq!(f.afloat(), 4);
    assert!(!f.all_sunk());
    for (x, y) in [(0, 0), (1, 0), (2, 0), (3, 0), (4, 0), (0, 1), (1, 1), (2, 1), (3, 1)] {
        f.fire(x, y);
    }
    for (x, y) in [(0, 2), (1, 2), (2, 2), (0, 3), (1, 3), (2, 3)] {
        f.fire(x, y);
    }
    assert!(f.all_sunk());
}

#[test]
fn manual_placement_flow() {
    let mut g = SeaBattle::fresh(Level::Normal, 3, 0, 0);
    assert_eq!(g.phase, Phase::Place);
    // a ship cannot be pushed off the board
    for _ in 0..12 {
        g.key(GameKey::Right);
    }
    assert_eq!(g.cx, N - 5);
    g.key(GameKey::Space); // vertical: clamps the other axis
    assert!(!g.horiz);
    g.key(GameKey::Enter);
    assert_eq!(g.mine.ships.len(), 1);
    // overlap is refused
    g.cx = N - 5;
    g.cy = 0;
    g.horiz = false;
    g.key(GameKey::Enter);
    assert_eq!(g.mine.ships.len(), 1);
    assert!(g.key(GameKey::Backspace));
    assert_eq!(g.mine.ships.len(), 0);
    for i in 0..5 {
        g.cx = 0;
        g.cy = i * 2;
        g.horiz = true;
        g.key(GameKey::Enter);
    }
    assert_eq!(g.phase, Phase::Play);
    assert_eq!(g.mine.ships.len(), 5);
}

#[test]
fn shots_alternate_and_bot_waits() {
    let mut g = playing(Level::Normal, 4);
    g.cx = 0;
    g.cy = 0;
    assert!(g.key(GameKey::Enter));
    assert_eq!(g.turn, Turn::Bot);
    assert!(!g.key(GameKey::Enter), "not your turn");
    assert!(!g.tick(100));
    assert!(g.tick(BOT_WAIT_MS));
    assert_eq!((g.my_shots, g.bot_shots), (1, 1));
    if g.phase == Phase::Play {
        assert_eq!(g.turn, Turn::You);
    }
    g.cx = 0;
    g.cy = 0;
    let before = g.my_shots;
    g.key(GameKey::Enter);
    assert!(g.my_shots == before || g.theirs.shot_at(0, 0) != 0);
}

#[test]
fn bot_finishes_in_under_100_shots_on_normal() {
    let mut total = 0;
    for seed in 0..20 {
        let mut rng = Rng::new(seed);
        let mut board = Fleet::random(&mut rng);
        let mut shots = 0;
        while !board.all_sunk() {
            let (x, y) = bot::pick(&board, Level::Normal, &mut rng);
            assert!(board.fire(x, y).is_some(), "bot repeated a shot");
            shots += 1;
            assert!(shots < 100, "seed {seed}");
        }
        total += shots;
    }
    assert!(total / 20 < 70, "average {} shots", total / 20);
}

#[test]
fn harder_bots_shoot_better_than_easy() {
    let avg = |level| {
        let mut total = 0;
        for seed in 0..15 {
            let mut rng = Rng::new(seed + 500);
            let mut board = Fleet::random(&mut rng);
            while !board.all_sunk() {
                let (x, y) = bot::pick(&board, level, &mut rng);
                board.fire(x, y);
                total += 1;
            }
        }
        total / 15
    };
    let (easy, hard) = (avg(Level::Easy), avg(Level::Hard));
    assert!(hard < easy, "hard {hard} vs easy {easy}");
}

#[test]
fn full_game_ends_with_an_outcome() {
    let mut g = playing(Level::Hard, 8);
    let mut guard = 0;
    while g.result.is_none() && guard < 500 {
        guard += 1;
        g.key(GameKey::Right);
        g.cx = (guard % N as u32) as usize;
        g.cy = ((guard / N as u32) % N as u32) as usize;
        g.key(GameKey::Enter);
        g.tick(BOT_WAIT_MS);
    }
    assert!(g.outcome().is_some());
    assert!(g.key(GameKey::Enter));
    assert_eq!(g.phase, Phase::Place);
}

#[test]
fn save_load_roundtrip_and_bad_data() {
    let mut g = playing(Level::Normal, 2);
    g.key(GameKey::Enter);
    g.tick(BOT_WAIT_MS);
    let v = g.save();
    let back = load(&v).expect("loads");
    assert_eq!(back.save(), v);
    assert!(load(&serde_json::json!("garbage")).is_none());
    let mut bad = v.clone();
    bad["theirs"]["ships"] = serde_json::json!([]);
    assert!(load(&bad).is_none());
    assert!(!g.realtime());
}

#[test]
fn draws_at_any_size_in_every_phase() {
    let place = SeaBattle::fresh(Level::Easy, 1, 0, 0);
    let play = playing(Level::Easy, 1);
    for g in [&place, &play] {
        for (w, h) in [(0, 0), (1, 1), (20, 5), (80, 24), (200, 60)] {
            let area = Rect::new(0, 0, w, h);
            let mut buf = Buffer::empty(area);
            g.draw(&mut buf, area);
        }
    }
}
