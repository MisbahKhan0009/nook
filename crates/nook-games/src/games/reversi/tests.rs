use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::bot::{self, Limits};
use super::rules::{flips, legal};
use super::*;
use crate::rng::Rng;

fn sq(n: &str) -> u8 {
    parse_square(n).unwrap()
}

fn mask(names: &[&str]) -> u64 {
    names.iter().fold(0, |m, n| m | 1u64 << sq(n))
}

fn game(you: &[&str], bot: &[&str], turn: i8) -> Reversi {
    let mut g = Reversi::from_parts(Level::Normal, 3, mask(you), mask(bot), turn);
    g.cap = Some((3, 100));
    g
}

fn click(g: &mut Reversi, n: &str) -> bool {
    let s = sq(n);
    g.cursor = (s % 8, s / 8);
    g.key(GameKey::Enter)
}

fn wait_bot(g: &mut Reversi) {
    let start = Instant::now();
    while g.bot_to_move() {
        g.tick(30);
        assert!(start.elapsed() < Duration::from_secs(5), "bot did not move");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn text(g: &Reversi, w: u16, h: u16) -> String {
    let area = Rect::new(0, 0, w, h);
    let mut buf = Buffer::empty(area);
    g.draw(&mut buf, area);
    buf.content().iter().map(|c| c.symbol()).collect()
}

fn squares(m: u64) -> Vec<String> {
    (0..64u8).filter(|s| m & (1 << s) != 0).map(name).collect()
}

#[test]
fn opening_moves_and_flips() {
    let (you, bot) = rules::start();
    assert_eq!(squares(legal(you, bot)), vec!["d3", "c4", "f5", "e6"]);
    assert_eq!(squares(legal(bot, you)), vec!["e3", "f4", "c5", "d6"]);
    let mut g = Reversi::fresh(Level::Normal, 1);
    g.cap = Some((2, 50));
    assert!(click(&mut g, "d3"));
    assert_eq!((count(g.you), count(g.bot)), (4, 1));
    assert_eq!(g.hist, vec![(YOU, sq("d3"))]);
    assert_eq!(g.status(), "◐ move 2");
}

#[test]
fn flips_in_several_directions_and_never_wraps() {
    let (me, opp) = (mask(&["c3", "d5"]), mask(&["d3", "e3", "e4"]));
    assert_eq!(squares(flips(me, opp, sq("f3"))), vec!["d3", "e3", "e4"]);
    let (m2, o2) = play(me, opp, sq("f3"));
    assert_eq!(count(m2), 6);
    assert_eq!(o2, 0);
    // a line may not wrap from the last file to the first
    assert_eq!(legal(mask(&["h1"]), mask(&["a2"])), 0);
    assert_eq!(legal(mask(&["a1"]), mask(&["h8", "h1"])), 0);
    assert_eq!(legal(mask(&["h3"]), mask(&["a3", "a4"])), 0);
    // an edge of the board ends a line without a flip
    assert_eq!(flips(mask(&["a1"]), mask(&["b1", "c1"]), sq("e1")), 0);
}

#[test]
fn illegal_squares_do_nothing() {
    let mut g = Reversi::fresh(Level::Normal, 1);
    assert!(!click(&mut g, "a1"));
    assert!(!click(&mut g, "d4"), "occupied");
    assert!(g.hist.is_empty());
}

#[test]
fn a_side_without_a_move_passes() {
    // find a position, by search, where your move leaves the bot with nothing but you with a move
    let mut rng = Rng::new(77);
    let mut found = None;
    'search: for _ in 0..200_000 {
        let (mut you, mut bot) = (0u64, 0u64);
        for s in 0..64 {
            match rng.range(0, 5) {
                0 | 1 => you |= 1 << s,
                2 => bot |= 1 << s,
                _ => {}
            }
        }
        for s in squares(legal(you, bot)).iter().map(|n| sq(n)) {
            let (y2, b2) = play(you, bot, s);
            if b2 != 0 && legal(b2, y2) == 0 && legal(y2, b2) != 0 {
                found = Some((you, bot, s));
                break 'search;
            }
        }
    }
    let (you, bot, s) = found.expect("a pass position exists");
    let mut g = Reversi::from_parts(Level::Normal, 1, you, bot, YOU);
    g.apply(s);
    assert_eq!(g.turn, YOU, "the bot passed");
    assert_eq!(g.hist.last(), Some(&(BOT, PASS)));
    assert!(g.over.is_none());
    assert!(text(&g, 80, 24).contains("bot passed"));
    let saved = g.save();
    assert!(saved["moves"].as_array().unwrap().contains(&json!("bpass")));
    assert_eq!(load(&saved).unwrap().save(), saved);
}

#[test]
fn game_over_counts_and_restart() {
    let g = game(&["a1", "b1"], &[], YOU);
    assert_eq!(g.over, Some((Outcome::Won, "2–0".to_string())));
    assert_eq!(g.status(), "won");
    let g = game(&["a1"], &["h8", "g8"], YOU);
    assert_eq!(g.outcome(), Some(Outcome::Lost));
    let mut g = game(&["a1"], &["h8"], YOU);
    assert_eq!(g.outcome(), Some(Outcome::Draw));
    assert_eq!(g.status(), "draw");
    assert!(!g.key(GameKey::Left));
    assert!(g.key(GameKey::Enter));
    assert_eq!(g.outcome(), None);
    assert_eq!((count(g.you), count(g.bot)), (2, 2));
}

#[test]
fn random_games_stay_consistent() {
    for seed in 0..20 {
        let mut rng = Rng::new(seed);
        let mut g = Reversi::fresh(Level::Easy, seed);
        let mut guard = 0;
        while g.over.is_none() {
            let (me, opp) = g.mine(g.turn);
            let moves: Vec<u8> = (0..64u8).filter(|s| legal(me, opp) & (1 << s) != 0).collect();
            assert!(!moves.is_empty(), "side to move always has a move after auto-pass");
            g.apply(moves[rng.range(0, moves.len() as i64) as usize]);
            assert_eq!(g.you & g.bot, 0);
            guard += 1;
            assert!(guard <= 60, "at most 60 discs can be placed");
        }
        assert_eq!(g.over.as_ref().map(|(o, _)| *o), {
            let (y, b) = (count(g.you), count(g.bot));
            Some(if y > b { Outcome::Won } else if y < b { Outcome::Lost } else { Outcome::Draw })
        });
        assert!(g.hist.len() <= MAX_PLIES);
        assert_eq!(load(&g.save()).unwrap().save(), g.save());
    }
}

/// Exact disc difference for `me` with perfect play (test-side reference).
fn solve(me: u64, opp: u64, passed: bool) -> i32 {
    let m = legal(me, opp);
    if m == 0 {
        if passed || legal(opp, me) == 0 {
            return count(me) - count(opp);
        }
        return -solve(opp, me, true);
    }
    (0..64u8)
        .filter(|s| m & (1 << s) != 0)
        .map(|s| {
            let (m2, o2) = play(me, opp, s);
            -solve(o2, m2, false)
        })
        .max()
        .unwrap()
}

#[test]
fn bot_plays_the_endgame_exactly() {
    let mut rng = Rng::new(5);
    let cancel = AtomicBool::new(false);
    for _ in 0..4 {
        let mut g = Reversi::fresh(Level::Normal, 1);
        while count(g.you | g.bot) < 57 && g.over.is_none() {
            let (me, opp) = g.mine(g.turn);
            let moves: Vec<u8> = (0..64u8).filter(|s| legal(me, opp) & (1 << s) != 0).collect();
            g.apply(moves[rng.range(0, moves.len() as i64) as usize]);
        }
        if g.over.is_some() {
            continue;
        }
        let (me, opp) = g.mine(g.turn);
        let lim = Limits { ms: 3000, ..bot::limits(Level::Normal) };
        let mv = bot::best_move(me, opp, lim, 1, &cancel).unwrap();
        let (m2, o2) = play(me, opp, mv);
        let chosen = -solve(o2, m2, false);
        assert_eq!(chosen, solve(me, opp, false), "exact solve at 7 empties");
    }
}

#[test]
fn bot_takes_a_free_corner() {
    // white (bot) can take a1 flipping b1, or play a weak move elsewhere
    let g = game(&["b1", "e5"], &["c1", "e3", "g7"], BOT);
    let m = bot::best_move(g.bot, g.you, bot::limits(Level::Normal), 1, &AtomicBool::new(false));
    assert_eq!(m, Some(sq("a1")));
}

#[test]
fn bot_returns_legal_moves_within_cap_at_every_level() {
    let (you, bot_discs) = rules::start();
    let (y2, b2) = play(you, bot_discs, sq("d3"));
    let cancel = AtomicBool::new(false);
    for level in [Level::Easy, Level::Normal, Level::Hard] {
        let lim = Limits { ms: 80, ..bot::limits(level) };
        let start = Instant::now();
        let m = bot::best_move(b2, y2, lim, 9, &cancel).unwrap();
        assert!(start.elapsed() < Duration::from_millis(600), "{level:?}");
        assert!(legal(b2, y2) & (1 << m) != 0, "{level:?}");
    }
    let stop = AtomicBool::new(true);
    let m = bot::best_move(b2, y2, bot::limits(Level::Hard), 9, &stop).unwrap();
    assert!(legal(b2, y2) & (1 << m) != 0);
    assert!(bot::best_move(mask(&["a1"]), mask(&["h8"]), bot::limits(Level::Easy), 1, &cancel).is_none());
}

#[test]
fn the_bot_answers_on_a_thread_and_input_never_blocks() {
    let mut g = Reversi::fresh(Level::Normal, 2);
    g.cap = Some((3, 100));
    assert!(click(&mut g, "d3"));
    assert!(g.bot_to_move());
    assert!(!click(&mut g, "c4"), "not your turn");
    assert!(g.key(GameKey::Left), "the cursor still moves");
    wait_bot(&mut g);
    assert_eq!(g.hist.len(), 2);
    assert_eq!(g.turn, YOU);
}

#[test]
fn save_load_round_trip_and_validation() {
    let mut g = Reversi::fresh(Level::Hard, 8);
    g.cap = Some((2, 50));
    click(&mut g, "d3");
    wait_bot(&mut g);
    let v = g.save();
    let back = load(&v).expect("loads");
    assert_eq!(back.save(), v);
    assert_eq!((back.level(), back.moves()), (Level::Hard, 2));
    assert!(load(&json!({"level": "easy"})).is_none());
    for (key, bad) in [
        ("you", json!("zz")),
        ("bot", v["you"].clone()), // overlapping discs
        ("turn", json!(5)),
        ("moves", json!(["zz9"])),
        ("moves", json!(["xd3"])),
    ] {
        let mut b = v.clone();
        b[key] = bad;
        assert!(load(&b).is_none(), "{key}");
    }
}

#[test]
fn loading_a_bots_turn_restarts_thinking() {
    let mut g = Reversi::fresh(Level::Easy, 5);
    g.cap = Some((2, 50));
    click(&mut g, "d3");
    let mut boxed = load(&g.save()).unwrap();
    let start = Instant::now();
    while boxed.moves() < 2 {
        boxed.tick(30);
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn facts_and_hints() {
    let g = Reversi::fresh(Level::Normal, 1);
    assert_eq!(g.status(), "–");
    let f = g.facts();
    assert!(f.contains(&("discs".to_string(), "you 2 · bot 2".to_string())));
    assert!(f.contains(&("your moves".to_string(), "4".to_string())));
    assert!(!g.hints().is_empty() && !g.realtime());
}

#[test]
fn draws_at_every_size_without_panic() {
    let g = Reversi::fresh(Level::Normal, 1);
    for (w, h) in [(0, 0), (1, 1), (10, 4), (17, 9), (18, 9), (26, 9), (40, 20), (80, 24), (200, 60)] {
        let _ = text(&g, w, h);
    }
    assert!(text(&g, 40, 5).contains("make the window"));
    let big = text(&g, 80, 24);
    assert!(big.contains('●') && big.contains('○') && big.contains('·') && big.contains("your move"));
    let small = text(&g, 18, 9);
    assert!(small.contains('#') && small.contains('o') && !small.contains('●'));
    let over = game(&["a1"], &["h8"], YOU);
    assert!(text(&over, 80, 24).contains("1–1"));
}
