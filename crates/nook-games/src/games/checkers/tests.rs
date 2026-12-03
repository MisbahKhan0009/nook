use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::bot::{self, Limits};
use super::rules::name;
use super::*;

fn sq(n: &str) -> u8 {
    let b = n.as_bytes();
    idx((b[0] - b'a') as i32, 8 - (b[1] - b'0') as i32) as u8
}

fn pos_of(pieces: &[(&str, i8)]) -> Pos {
    let mut b = [0i8; 64];
    for (n, p) in pieces {
        b[sq(n) as usize] = *p;
    }
    Pos { b }
}

fn game(pieces: &[(&str, i8)], turn: i8) -> Checkers {
    let mut g = Checkers::from_parts(Level::Normal, 3, pos_of(pieces), turn, 0);
    g.cap = Some((4, 100));
    g
}

fn click(g: &mut Checkers, n: &str) -> bool {
    let s = sq(n);
    g.cursor = (s % 8, s / 8);
    g.key(GameKey::Enter)
}

fn wait_bot(g: &mut Checkers) {
    let start = Instant::now();
    while g.bot_to_move() {
        g.tick(30);
        assert!(start.elapsed() < Duration::from_secs(5), "bot did not move");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn text(g: &Checkers, w: u16, h: u16) -> String {
    let area = Rect::new(0, 0, w, h);
    let mut buf = Buffer::empty(area);
    g.draw(&mut buf, area);
    buf.content().iter().map(|c| c.symbol()).collect()
}

fn texts(p: &Pos, side: i8) -> Vec<String> {
    p.moves(side).iter().map(|m| m.text()).collect()
}

#[test]
fn start_position() {
    let p = Pos::start();
    assert_eq!((p.count(YOU), p.count(BOT)), (12, 12));
    let mut t = texts(&p, YOU);
    t.sort();
    assert_eq!(t.len(), 7);
    assert!(t.contains(&"c3-b4".to_string()) && t.contains(&"g3-h4".to_string()));
    assert_eq!(texts(&p, BOT).len(), 7);
    assert_eq!(name(sq("a1")), "a1");
}

#[test]
fn men_move_forward_only_kings_both_ways() {
    let p = pos_of(&[("d4", 1), ("a1", BOT)]);
    let mut t = texts(&p, YOU);
    t.sort();
    assert_eq!(t, vec!["d4-c5", "d4-e5"]);
    let p = pos_of(&[("d4", 2), ("h8", BOT)]);
    assert_eq!(p.moves(YOU).len(), 4);
    // men do not capture backwards, kings do
    let p = pos_of(&[("d4", 1), ("c3", BOT), ("a1", -1)]);
    assert!(!p.moves(YOU).iter().any(|m| m.is_capture()));
    let p = pos_of(&[("d4", 2), ("c3", BOT)]);
    assert_eq!(texts(&p, YOU), vec!["d4xb2"]);
}

#[test]
fn captures_are_forced() {
    let p = pos_of(&[("c3", 1), ("g3", 1), ("d4", BOT)]);
    assert_eq!(texts(&p, YOU), vec!["c3xe5"]);
    let mut g = game(&[("c3", 1), ("g3", 1), ("d4", BOT), ("h8", BOT)], YOU);
    assert!(g.must_capture());
    assert!(!click(&mut g, "g3"), "g3 has no capture, so it cannot be picked");
    assert!(click(&mut g, "c3"));
}

#[test]
fn multi_jump_is_entered_hop_by_hop() {
    let mut g = game(&[("a1", 1), ("b2", BOT), ("d4", BOT), ("h8", BOT)], YOU);
    assert_eq!(texts(&g.pos, YOU), vec!["a1xc3xe5"]);
    assert!(click(&mut g, "a1") && click(&mut g, "c3"));
    assert_eq!(g.hist.len(), 0, "still mid-jump");
    assert_eq!(g.next_squares(), vec![sq("e5")]);
    assert!(!click(&mut g, "a5"), "not a hop");
    assert!(text(&g, 80, 24).contains("keep jumping"));
    assert!(click(&mut g, "e5"));
    assert_eq!(g.hist, vec!["a1xc3xe5"]);
    assert_eq!(g.pos.count(BOT), 1);
    assert_eq!(g.pos.b[sq("e5") as usize], 1);
}

#[test]
fn branching_jumps_are_all_offered() {
    let p = pos_of(&[("d4", 2), ("c5", BOT), ("e5", BOT), ("b6", 0), ("f6", 0)]);
    let mut t = texts(&p, YOU);
    t.sort();
    assert_eq!(t, vec!["d4xb6", "d4xf6"]);
}

#[test]
fn a_captured_piece_cannot_be_jumped_twice() {
    // a king circling a square of four men would cross the same piece twice
    let p = pos_of(&[("d4", 2), ("c5", BOT), ("e5", BOT), ("e7", BOT), ("c7", BOT)]);
    let longest = p.moves(YOU).iter().map(|m| m.path().len()).max().unwrap();
    assert_eq!(longest, 5, "four distinct captures: d4xb6xd8xf6xd4");
}

#[test]
fn kinging_ends_the_move() {
    let p = pos_of(&[("b6", 1), ("c7", BOT), ("e7", BOT), ("h2", BOT)]);
    let mv = p.moves(YOU).into_iter().next().unwrap();
    assert_eq!(mv.text(), "b6xd8", "a man crowned mid-jump stops there");
    let after = p.apply(&mv, YOU);
    assert_eq!(after.b[sq("d8") as usize], 2);
    assert_eq!(after.b[sq("c7") as usize], 0);
    let p = pos_of(&[("c7", 1), ("h2", BOT)]);
    let m = p.moves(YOU).into_iter().find(|m| m.to() == sq("b8")).unwrap();
    assert_eq!(p.apply(&m, YOU).b[sq("b8") as usize], 2);
    // the bot crowns on the bottom row
    let p = pos_of(&[("d2", -1), ("h8", YOU)]);
    let m = p.moves(BOT).into_iter().find(|m| m.to() == sq("e1")).unwrap();
    assert_eq!(p.apply(&m, BOT).b[sq("e1") as usize], -2);
}

#[test]
fn win_loss_and_draw_detection() {
    let g = game(&[("d4", BOT)], YOU);
    assert_eq!(g.over, Some((Outcome::Lost, "no pieces left")));
    let g = game(&[("d4", 1)], BOT);
    assert_eq!(g.over, Some((Outcome::Won, "no pieces left")));
    // blocked: a man on the edge row with nothing to do
    let g = game(&[("a1", -1), ("b2", 1), ("c3", 1)], BOT);
    assert_eq!(g.over, Some((Outcome::Won, "no moves left")));
    let g = Checkers::from_parts(Level::Easy, 1, pos_of(&[("d4", 2), ("g7", -2)]), YOU, 80);
    assert_eq!(g.over, Some((Outcome::Draw, "no progress")));
    assert_eq!(g.status(), "draw");
    let mut g = g;
    assert!(g.key(GameKey::Enter));
    assert_eq!(g.outcome(), None);
    assert_eq!(g.pos, Pos::start());
}

#[test]
fn selection_and_cursor_rules() {
    let mut g = Checkers::fresh(Level::Normal, 2);
    g.cap = Some((2, 50));
    assert!(!click(&mut g, "a5"), "empty square");
    assert!(!click(&mut g, "b6"), "bot piece");
    assert!(!click(&mut g, "b2"), "blocked piece");
    assert!(click(&mut g, "c3") && g.partial == vec![sq("c3")]);
    assert!(click(&mut g, "e3") && g.partial == vec![sq("e3")], "reselect");
    assert!(click(&mut g, "e3") && g.partial.is_empty(), "same square deselects");
    click(&mut g, "e3");
    assert!(g.key(GameKey::Backspace) && g.partial.is_empty());
    g.cursor = (0, 0);
    assert!(!g.key(GameKey::Left) && !g.key(GameKey::Up));
    assert!(g.key(GameKey::Right) && g.key(GameKey::Down));
}

#[test]
fn the_bot_answers_on_a_thread() {
    let mut g = Checkers::fresh(Level::Normal, 2);
    g.cap = Some((4, 100));
    assert!(click(&mut g, "c3") && click(&mut g, "d4"));
    assert!(g.bot_to_move());
    assert!(!click(&mut g, "e3"), "no picking while the bot thinks");
    wait_bot(&mut g);
    assert_eq!(g.moves(), 2);
    assert_eq!(g.turn, YOU);
    assert_eq!(g.status(), "◐ move 2");
}

#[test]
fn bot_takes_the_last_piece_at_normal_level() {
    let mut g = game(&[("d4", 1), ("c5", BOT), ("h8", BOT)], BOT);
    g.cap = None; // real normal-level limits
    g.tick(30);
    wait_bot(&mut g);
    assert_eq!(g.hist, vec!["c5xe3"]);
    let mut g = game(&[("d4", 1), ("c5", BOT)], BOT);
    g.cap = None;
    g.tick(30);
    wait_bot(&mut g);
    assert_eq!(g.outcome(), Some(Outcome::Lost));
}

#[test]
fn bot_returns_legal_moves_within_cap_at_every_level() {
    let p = Pos::start().apply(&Pos::start().moves(YOU)[0], YOU);
    let cancel = AtomicBool::new(false);
    for level in [Level::Easy, Level::Normal, Level::Hard] {
        let lim = Limits { ms: 80, ..bot::limits(level) };
        let start = Instant::now();
        let m = bot::best_move(&p, BOT, 0, lim, 4, &cancel).unwrap();
        assert!(start.elapsed() < Duration::from_millis(600), "{level:?}");
        assert!(p.moves(BOT).contains(&m), "{level:?}");
    }
    let stop = AtomicBool::new(true);
    let m = bot::best_move(&p, BOT, 0, bot::limits(Level::Hard), 4, &stop).unwrap();
    assert!(p.moves(BOT).contains(&m));
    assert!(bot::best_move(&pos_of(&[("d4", 1)]), BOT, 0, bot::limits(Level::Easy), 1, &cancel).is_none());
}

#[test]
fn bot_prefers_the_winning_exchange() {
    // bot man can capture one or step away; it must capture (forced) and take the longer chain
    let p = pos_of(&[("a7", -1), ("b6", 1), ("d4", 1), ("c5", 0), ("e3", 0), ("h8", 1)]);
    let m = bot::best_move(&p, BOT, 0, Limits { ms: 100, ..bot::limits(Level::Normal) }, 1, &AtomicBool::new(false)).unwrap();
    assert!(m.is_capture());
}

#[test]
fn save_load_round_trip_and_validation() {
    let mut g = Checkers::fresh(Level::Hard, 11);
    g.cap = Some((2, 50));
    click(&mut g, "c3");
    click(&mut g, "d4");
    wait_bot(&mut g);
    click(&mut g, "d4");
    let v = g.save();
    let back = load(&v).expect("loads");
    assert_eq!(back.save(), v);
    assert_eq!(back.level(), Level::Hard);
    assert_eq!(back.moves(), 2);
    assert!(load(&json!({"level": "easy"})).is_none());
    for (key, bad) in [
        ("board", json!("short")),
        ("board", json!(format!("o{}", ".".repeat(63)))), // piece on a light square
        ("turn", json!(0)),
        ("last", json!([1, 99])),
        ("since", json!(-1)),
    ] {
        let mut b = v.clone();
        b[key] = bad;
        assert!(load(&b).is_none(), "{key}");
    }
}
#[test]
fn loading_a_bots_turn_restarts_thinking() {
    let mut g = Checkers::fresh(Level::Easy, 5);
    g.cap = Some((2, 50));
    click(&mut g, "c3");
    click(&mut g, "d4");
    let mut boxed = load(&g.save()).unwrap();
    let start = Instant::now();
    while boxed.moves() < 2 {
        boxed.tick(30);
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn facts_status_hints() {
    let mut g = Checkers::fresh(Level::Normal, 1);
    assert_eq!(g.status(), "–");
    assert!(g.facts().iter().any(|(k, v)| k == "pieces" && v == "you 12 · bot 12"));
    g = game(&[("c3", 1), ("d4", BOT), ("h8", BOT)], YOU);
    assert!(g.facts().contains(&("capture".to_string(), "forced".to_string())));
    assert!(!g.hints().is_empty() && !g.realtime());
}

#[test]
fn draws_at_every_size_without_panic() {
    let g = Checkers::fresh(Level::Normal, 1);
    for (w, h) in [(0, 0), (1, 1), (10, 4), (17, 9), (18, 9), (26, 9), (40, 20), (80, 24), (200, 60)] {
        let _ = text(&g, w, h);
    }
    assert!(text(&g, 40, 5).contains("make the window"));
    let big = text(&g, 80, 24);
    assert!(big.contains('●') && big.contains("MOVES") && big.contains("your move"));
    let small = text(&g, 18, 9);
    assert!(small.contains('o') && small.contains('x') && !small.contains('●'));
    let mut g = game(&[("a1", 1), ("b2", BOT), ("d4", BOT), ("h8", BOT)], YOU);
    click(&mut g, "a1");
    click(&mut g, "c3");
    let _ = text(&g, 120, 40);
    let _ = text(&g, 18, 9);
    let k = game(&[("d4", 2), ("h8", -2)], YOU);
    assert!(text(&k, 80, 24).contains('◉'));
}
