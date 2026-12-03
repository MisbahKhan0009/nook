use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use shakmaty::fen::Fen;
use shakmaty::san::San;
use shakmaty::{CastlingMode, Chess, Position, Role, Square};

use super::bot::{self, Limits};
use super::*;

fn from_fen(fen: &str) -> ChessGame {
    let f: Fen = fen.parse().unwrap();
    let pos: Chess = f.into_position(CastlingMode::Standard).unwrap();
    let mut g = ChessGame::from_position(Level::Normal, 5, pos);
    g.cap = Some((2, 100));
    g
}

fn fresh() -> ChessGame {
    let mut g = ChessGame::fresh(Level::Normal, 5);
    g.cap = Some((2, 100));
    g
}

fn sq(name: &str) -> Square {
    name.parse().unwrap()
}

fn san(g: &mut ChessGame, s: &str) {
    let m = s.parse::<San>().unwrap().to_move(&g.pos).unwrap();
    g.apply(m);
}

/// Move the cursor to `name` and press Enter.
fn click(g: &mut ChessGame, name: &str) -> bool {
    let s = sq(name);
    g.cursor = (s.file().to_u32() as u8, s.rank().to_u32() as u8);
    g.key(GameKey::Enter)
}

fn wait_bot(g: &mut ChessGame) {
    let start = Instant::now();
    while g.bot_to_move() {
        g.tick(30);
        assert!(start.elapsed() < Duration::from_secs(5), "bot did not move");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn text(g: &ChessGame, w: u16, h: u16) -> String {
    let area = Rect::new(0, 0, w, h);
    let mut buf = Buffer::empty(area);
    g.draw(&mut buf, area);
    buf.content().iter().map(|c| c.symbol()).collect()
}

#[test]
fn castling_both_sides() {
    let mut g = from_fen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1");
    assert!(click(&mut g, "e1"));
    let targets: Vec<Square> = g.moves_from(sq("e1")).iter().map(|m| endpoints(m).1).collect();
    assert!(targets.contains(&sq("g1")) && targets.contains(&sq("c1")));
    assert!(click(&mut g, "g1"));
    assert_eq!(g.pos.board().piece_at(sq("g1")).map(|p| p.role), Some(Role::King));
    assert_eq!(g.pos.board().piece_at(sq("f1")).map(|p| p.role), Some(Role::Rook));
    assert_eq!(g.ucis, vec!["e1g1"]);
    assert_eq!(g.sans, vec!["O-O"]);
    assert_eq!(g.last, Some((sq("e1"), sq("g1"))));
}

#[test]
fn cannot_castle_through_check() {
    let g = from_fen("4k3/8/8/8/8/5r2/8/R3K2R w KQ - 0 1");
    let targets: Vec<Square> = g.moves_from(sq("e1")).iter().map(|m| endpoints(m).1).collect();
    assert!(!targets.contains(&sq("g1")), "f1 is attacked");
    assert!(targets.contains(&sq("c1")));
}

#[test]
fn en_passant_captures_the_pawn() {
    let mut g = from_fen("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 3");
    assert!(click(&mut g, "e5") && click(&mut g, "d6"));
    assert!(g.pos.board().piece_at(sq("d5")).is_none());
    assert_eq!(g.cap_you, vec![Role::Pawn]);
    assert_eq!(g.sans[0], "exd6");
}

#[test]
fn promotion_asks_for_the_piece() {
    let mut g = from_fen("8/P6k/8/8/8/8/8/K7 w - - 0 1");
    assert!(click(&mut g, "a7") && click(&mut g, "a8"));
    assert!(g.promo.is_some() && g.ucis.is_empty());
    assert!(!g.key(GameKey::Char('x')));
    assert!(g.key(GameKey::Right) && g.key(GameKey::Left));
    assert!(g.key(GameKey::Char('n')));
    assert_eq!(g.pos.board().piece_at(sq("a8")).map(|p| p.role), Some(Role::Knight));
    assert_eq!(g.ucis, vec!["a7a8n"]);

    // Left/Right + Enter picks too, Backspace cancels.
    let mut g = from_fen("8/P6k/8/8/8/8/8/K7 w - - 0 1");
    click(&mut g, "a7");
    click(&mut g, "a8");
    assert!(g.key(GameKey::Backspace) && g.promo.is_none());
    click(&mut g, "a8");
    g.key(GameKey::Right); // rook
    g.key(GameKey::Enter);
    assert_eq!(g.pos.board().piece_at(sq("a8")).map(|p| p.role), Some(Role::Rook));
}

#[test]
fn checkmate_stalemate_and_insufficient_material() {
    let mut g = fresh();
    for s in ["f3", "e5", "g4", "Qh4#"] {
        san(&mut g, s);
    }
    assert_eq!(g.outcome(), Some(Outcome::Lost));
    assert_eq!(g.status(), "lost");
    assert!(g.key(GameKey::Enter), "enter starts a new game");
    assert_eq!(g.outcome(), None);
    assert!(g.ucis.is_empty());

    let g = from_fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1");
    assert_eq!(g.over, Some((Outcome::Draw, "stalemate")));
    let g = from_fen("8/8/4k3/8/8/4K3/8/8 w - - 0 1");
    assert_eq!(g.over, Some((Outcome::Draw, "insufficient material")));
    let g = from_fen("7k/6Q1/6K1/8/8/8/8/8 b - - 0 1");
    assert_eq!(g.over, Some((Outcome::Won, "checkmate")));
    assert_eq!(g.status(), "won");
}

#[test]
fn threefold_repetition_and_fifty_move_rule() {
    let mut g = fresh();
    for _ in 0..2 {
        for s in ["Nf3", "Nf6", "Ng1", "Ng8"] {
            assert!(g.over.is_none());
            san(&mut g, s);
        }
    }
    assert_eq!(g.over, Some((Outcome::Draw, "threefold repetition")));

    let mut g = from_fen("4k3/8/8/8/8/8/8/R3K3 w - - 99 80");
    assert!(g.over.is_none());
    san(&mut g, "Ra2");
    assert_eq!(g.over, Some((Outcome::Draw, "fifty-move rule")));
}

#[test]
fn selection_rules() {
    let mut g = fresh();
    assert!(!click(&mut g, "e4"), "empty square");
    assert!(!click(&mut g, "e7"), "bot's piece");
    assert!(!click(&mut g, "a1"), "rook has no moves");
    assert!(click(&mut g, "e2") && g.sel == Some(sq("e2")));
    assert!(!click(&mut g, "e5"), "illegal target");
    assert!(click(&mut g, "d2") && g.sel == Some(sq("d2")), "reselect own piece");
    assert!(click(&mut g, "d2") && g.sel.is_none(), "same square deselects");
    click(&mut g, "d2");
    assert!(g.key(GameKey::Backspace) && g.sel.is_none());
    g.cursor = (0, 0);
    assert!(!g.key(GameKey::Left) && !g.key(GameKey::Down));
    assert!(g.key(GameKey::Up) && g.key(GameKey::Right));
}

#[test]
fn bot_replies_on_a_thread_and_input_does_not_block() {
    let mut g = fresh();
    assert!(click(&mut g, "e2") && click(&mut g, "e4"));
    assert!(g.bot_to_move());
    assert!(!click(&mut g, "d2"), "no moves while the bot thinks");
    assert!(g.key(GameKey::Left), "cursor still moves");
    wait_bot(&mut g);
    assert_eq!(g.moves(), 2);
    assert_eq!(g.pos.turn(), Color::White);
    assert_eq!(g.status(), "◐ move 2");
}

#[test]
fn bot_finds_mate_in_one_in_a_game() {
    let mut g = from_fen("r5k1/8/8/8/8/8/5PPP/6K1 b - - 0 1");
    g.tick(30);
    wait_bot(&mut g);
    assert_eq!(g.outcome(), Some(Outcome::Lost));
    assert_eq!(g.sans, vec!["Ra1#"]);
}

#[test]
fn bot_mate_in_one_at_normal_level() {
    let pos: Chess = "r1bqkbnr/pppp1ppp/2n5/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 4 4"
        .parse::<Fen>()
        .unwrap()
        .into_position(CastlingMode::Standard)
        .unwrap();
    let cancel = AtomicBool::new(false);
    let start = Instant::now();
    let m = bot::best_move(&pos, &[bot::hash(&pos)], bot::limits(Level::Normal), 1, &cancel)
        .unwrap();
    assert!(start.elapsed() < Duration::from_millis(900));
    assert!(pos.clone().play(m).unwrap().is_checkmate(), "Qxf7#");
}

#[test]
fn bot_returns_legal_moves_within_cap_at_every_level() {
    let mut g = fresh();
    san(&mut g, "e4");
    let cancel = AtomicBool::new(false);
    for level in [Level::Easy, Level::Normal, Level::Hard] {
        let lim = Limits { ms: 80, ..bot::limits(level) };
        let start = Instant::now();
        let m = bot::best_move(&g.pos, &g.hashes, lim, 3, &cancel).unwrap();
        assert!(start.elapsed() < Duration::from_millis(600), "{level:?}");
        assert!(g.pos.is_legal(m), "{level:?}");
    }
    // a cancelled search still hands back a legal move
    let stop = AtomicBool::new(true);
    let lim = Limits { ms: 5000, ..bot::limits(Level::Hard) };
    let m = bot::best_move(&g.pos, &g.hashes, lim, 3, &stop).unwrap();
    assert!(g.pos.is_legal(m));
    let over = from_fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1");
    assert!(bot::best_move(&over.pos, &over.hashes, lim, 1, &cancel).is_none());
}

#[test]
fn bot_takes_a_free_queen() {
    let pos: Chess = "4k3/8/8/3q4/8/8/8/3RK3 w - - 0 1"
        .parse::<Fen>()
        .unwrap()
        .into_position(CastlingMode::Standard)
        .unwrap();
    let cancel = AtomicBool::new(false);
    let lim = Limits { ms: 200, ..bot::limits(Level::Normal) };
    let m = bot::best_move(&pos, &[bot::hash(&pos)], lim, 1, &cancel).unwrap();
    assert_eq!(endpoints(&m).1, sq("d5"));
}

#[test]
fn save_load_round_trip_and_validation() {
    let mut g = fresh();
    for s in ["e4", "e5", "Nf3", "Nc6", "Bb5"] {
        san(&mut g, s);
    }
    let v = g.save();
    assert_eq!(v["moves"].as_array().unwrap().len(), 5);
    let back = load(&v).expect("loads");
    assert_eq!(back.save(), v);
    assert_eq!(back.moves(), 5);
    assert_eq!(back.level(), Level::Normal);
    assert!(load(&serde_json::json!({"level": "easy"})).is_none());
    let mut bad = v.clone();
    bad["moves"][1] = serde_json::json!("e2e4"); // illegal for black
    assert!(load(&bad).is_none());
    let mut bad = v.clone();
    bad["fen"] = serde_json::json!("8/8/8/8/8/8/8/8 w - - 0 1");
    assert!(load(&bad).is_none());
    let mut bad = v;
    bad["moves"] = serde_json::json!(["zz"]);
    assert!(load(&bad).is_none());
}

#[test]
fn loading_a_bots_turn_restarts_thinking() {
    let mut g = ChessGame::fresh(Level::Easy, 9);
    san(&mut g, "e4");
    let mut back = ChessGame::from_save(&g.save()).unwrap();
    assert!(back.thinker.is_none());
    back.cap = Some((2, 100));
    back.start_thinking();
    assert!(back.thinker.is_some());
    wait_bot(&mut back);
    assert_eq!(back.moves(), 2);
    // the real `load` path spawns the thinker itself
    let mut boxed = load(&g.save()).unwrap();
    let start = Instant::now();
    while boxed.moves() < 2 {
        boxed.tick(30);
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn facts_status_and_hints() {
    let mut g = fresh();
    assert_eq!(g.status(), "–");
    for s in ["e4", "d5", "exd5"] {
        san(&mut g, s);
    }
    let facts = g.facts();
    assert!(facts.contains(&("material".to_string(), "you +1".to_string())));
    assert!(facts.contains(&("you took".to_string(), "♟".to_string())));
    assert!(facts.iter().any(|(k, v)| k == "move" && v == "2"));
    assert_eq!(g.status(), "◐ move 2");
    assert!(!g.hints().is_empty());
    assert!(!g.realtime());
}

#[test]
fn draws_at_every_size_without_panic() {
    let g = fresh();
    for (w, h) in [(0, 0), (1, 1), (10, 4), (17, 9), (18, 9), (26, 9), (40, 20), (80, 24), (200, 60)] {
        let _ = text(&g, w, h);
    }
    assert!(text(&g, 40, 5).contains("make the window"));
    let big = text(&g, 80, 24);
    assert!(big.contains('♔') && big.contains('♟') && big.contains("MOVES"));
    assert!(big.contains("your move"));
    let small = text(&g, 18, 9);
    assert!(small.contains('K') && small.contains('P') && !small.contains('♔'));
    let mut g = fresh();
    for s in ["e4", "e5", "Nf3", "Nc6", "Bb5"] {
        san(&mut g, s);
    }
    g.sel = Some(sq("g1"));
    assert!(text(&g, 120, 40).contains("Bb5"));
    let _ = text(&from_fen("8/P6k/8/8/8/8/8/K7 w - - 0 1"), 80, 24);
}

#[test]
fn draws_promotion_check_and_game_over() {
    let mut g = from_fen("8/P6k/8/8/8/8/8/K7 w - - 0 1");
    click(&mut g, "a7");
    click(&mut g, "a8");
    assert!(text(&g, 80, 24).contains("promote"));
    let g = from_fen("7k/6Q1/6K1/8/8/8/8/8 b - - 0 1");
    assert!(text(&g, 80, 24).contains("checkmate"));
    let g = from_fen("4k3/8/8/8/8/8/4r3/4K3 w - - 0 1");
    assert!(text(&g, 80, 24).contains("check"));
}
