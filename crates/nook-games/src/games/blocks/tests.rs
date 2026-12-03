use super::*;
use ratatui::buffer::Buffer;

fn game() -> Blocks {
    Blocks::fresh(Level::Normal, 1, 0)
}

fn set(g: &mut Blocks, x: i32, y: i32, kind: u8) {
    g.board[(y * W + x) as usize] = kind + 1;
}

#[test]
fn shapes_have_four_distinct_cells_inside_the_box() {
    for kind in 0..pieces::KINDS {
        let n = if kind == 0 { 4 } else { 3 };
        for rot in 0..4 {
            let c = pieces::cells(kind, rot);
            let mut v = c.to_vec();
            v.sort();
            v.dedup();
            assert_eq!(v.len(), 4, "kind {kind} rot {rot}");
            assert!(c.iter().all(|&(x, y)| (0..4).contains(&x) && (0..n.max(3)).contains(&y)));
        }
        assert_eq!(pieces::cells(kind, 4), pieces::cells(kind, 0));
    }
    // vertical I sits in column 2 of its box
    assert!(pieces::cells(0, 1).iter().all(|c| c.0 == 2));
}

#[test]
fn seven_bag_has_every_piece_once_per_bag() {
    let mut g = game();
    g.queue.clear();
    g.bag.clear();
    let drawn: Vec<u8> = (0..35).map(|_| g.take()).collect();
    for bag in drawn.chunks(7) {
        let mut s = bag.to_vec();
        s.sort();
        assert_eq!(s, (0..7).collect::<Vec<u8>>());
    }
    // the first seven pieces of a real game (current + queue + next takes) are a bag too
    let g = game();
    let mut first = vec![g.cur.kind];
    first.extend(&g.queue);
    first.extend(g.bag.iter().rev());
    first.truncate(7);
    first.sort();
    assert_eq!(first, (0..7).collect::<Vec<u8>>());
}

#[test]
fn wall_kick_pushes_a_vertical_i_off_the_wall() {
    let mut g = game();
    g.cur = Piece { kind: 0, rot: 1, x: -2, y: 5 }; // vertical I in column 0
    assert!(g.fits(&g.cur));
    assert!(g.rotate(true));
    // rotating alone would leave x = -2..1; kick (+2, 0) is the third SRS test
    assert_eq!((g.cur.rot, g.cur.x, g.cur.y), (2, 0, 5));
    assert!(g.fits(&g.cur));
}

#[test]
fn floor_kick_lifts_a_t_piece() {
    let mut g = game();
    // T pointing left (rot 3) with its stem on the floor row; rotating clockwise to rot 0 needs
    // the box one row lower than it can go, so SRS lifts it with a (0,-2)/(-1,..) kick.
    g.cur = Piece { kind: 5, rot: 1, x: 3, y: H - 3 };
    assert!(g.fits(&g.cur));
    let before = g.cur;
    assert!(g.rotate(true));
    assert_eq!(g.cur.rot, 2);
    assert!(g.fits(&g.cur));
    assert!(g.cur.y <= before.y, "kicked up rather than into the floor");
}

#[test]
fn rotation_blocked_when_every_kick_collides() {
    let mut g = game();
    g.cur = Piece { kind: 5, rot: 0, x: 3, y: 5 };
    for x in 0..W {
        for y in 0..H {
            set(&mut g, x, y, 6);
        }
    }
    for (x, y) in g.cur.cells() {
        g.board[(y * W + x) as usize] = 0;
    }
    assert!(!g.rotate(true) && !g.rotate(false));
    assert_eq!(g.cur.rot, 0);
}

#[test]
fn square_does_not_move_when_rotated() {
    let mut g = game();
    g.cur = Piece { kind: 3, rot: 0, x: 3, y: 5 };
    let cells = g.cur.cells();
    assert!(g.rotate(true));
    assert_eq!(g.cur.cells(), cells);
}

#[test]
fn movement_stops_at_walls_and_stack() {
    let mut g = game();
    g.cur = Piece { kind: 3, rot: 0, x: 3, y: 5 };
    for _ in 0..20 {
        g.try_move(-1, 0);
    }
    assert_eq!(g.cur.cells().iter().map(|c| c.0).min(), Some(0));
    for _ in 0..30 {
        g.try_move(1, 0);
    }
    assert_eq!(g.cur.cells().iter().map(|c| c.0).max(), Some(W - 1));
    set(&mut g, 8, 10, 0);
    g.cur = Piece { kind: 3, rot: 0, x: 7, y: 5 };
    while g.try_move(0, 1) {}
    assert!(g.cur.cells().iter().all(|c| c.1 < 10) || g.cur.cells().iter().all(|c| c.0 != 8));
}

#[test]
fn line_clear_scores_and_collapses() {
    let mut g = game();
    for y in [H - 2, H - 1] {
        for x in 0..W {
            if x < 6 || x > 9 {
                set(&mut g, x, y, 1);
            }
        }
    }
    set(&mut g, 0, H - 3, 2); // a block above that must fall two rows
    // vertical-less approach: an I lying flat fills x 6..9 of the bottom row only
    g.cur = Piece { kind: 0, rot: 0, x: 6, y: H - 3 }; // cells on row H-2
    g.lock();
    assert_eq!(g.lines, 1);
    assert_eq!(g.score, 100 * g.speed_level() as u64);
    assert_eq!(g.cell(0, H - 2), 3, "block above dropped one row");
    assert_eq!(g.cell(0, H - 3), 0);
}

#[test]
fn four_lines_score_800_times_level() {
    let mut g = game();
    for y in H - 4..H {
        for x in 1..W {
            set(&mut g, x, y, 4);
        }
    }
    g.cur = Piece { kind: 0, rot: 1, x: -2, y: H - 5 }; // vertical I in column 0
    g.hard_drop();
    assert_eq!(g.lines, 4);
    assert_eq!(g.score, 800 * g.speed_level() as u64 + 2 * 1);
    assert!(g.board.iter().all(|&c| c == 0));
}

#[test]
fn hard_drop_locks_and_scores_distance() {
    let mut g = game();
    let kind = g.cur.kind;
    let rows = g.ghost().y - g.cur.y;
    g.hard_drop();
    assert_eq!(g.moves, 1);
    assert_eq!(g.score, 2 * rows as u64);
    assert!(g.board.iter().filter(|&&c| c == kind + 1).count() == 4);
}

#[test]
fn ghost_lands_on_the_stack() {
    let mut g = game();
    g.cur = Piece { kind: 3, rot: 0, x: 3, y: 0 };
    assert_eq!(g.ghost().y, H - 2);
    set(&mut g, 4, 10, 0);
    assert!(g.ghost().cells().iter().all(|&(x, y)| g.cell(x, y) == 0));
    assert_eq!(g.ghost().cells().iter().map(|c| c.1).max(), Some(9));
}

#[test]
fn hold_swaps_once_per_piece() {
    let mut g = game();
    let first = g.cur.kind;
    let next = g.queue[0];
    assert!(g.hold());
    assert_eq!(g.hold, Some(first));
    assert_eq!(g.cur.kind, next);
    assert!(!g.hold(), "only once per piece");
    g.hard_drop();
    let cur = g.cur.kind;
    assert!(g.hold());
    assert_eq!(g.cur.kind, first);
    assert_eq!(g.hold, Some(cur));
}

#[test]
fn gravity_uses_dt_and_levels_speed_up() {
    let mut g = game();
    let y = g.cur.y;
    let ms = g.gravity_ms();
    assert!(!g.tick(ms - 1));
    assert!(g.tick(1));
    assert_eq!(g.cur.y, y + 1);
    let slow = g.gravity_ms();
    g.lines = 40;
    assert!(g.gravity_ms() < slow);
    g.lines = 100_000;
    assert_eq!(g.gravity_ms(), *GRAVITY.last().unwrap());
    assert!(Blocks::fresh(Level::Hard, 1, 0).gravity_ms() < Blocks::fresh(Level::Easy, 1, 0).gravity_ms());
}

#[test]
fn grounded_piece_locks_after_the_delay() {
    let mut g = game();
    while g.try_move(0, 1) {}
    assert!(g.grounded());
    g.tick(LOCK_MS - 100);
    assert_eq!(g.moves, 0);
    g.tick(150);
    assert_eq!(g.moves, 1);
}

#[test]
fn moving_a_grounded_piece_delays_the_lock() {
    let mut g = game();
    g.cur = Piece { kind: 3, rot: 0, x: 3, y: 0 };
    while g.try_move(0, 1) {}
    g.tick(400);
    assert!(g.try_move(-1, 0));
    g.tick(400);
    assert_eq!(g.moves, 0, "lock timer was reset by the move");
}

#[test]
fn game_over_when_the_stack_reaches_the_spawn() {
    let mut g = game();
    for y in 0..3 {
        for x in 3..7 {
            set(&mut g, x, y, 0);
        }
    }
    g.hard_drop();
    assert!(g.over);
    assert_eq!(g.outcome(), Some(Outcome::Score(g.score)));
    assert!(!g.tick(1000) && !g.key(GameKey::Left));
    g.best = 77;
    assert!(g.key(GameKey::Enter));
    assert!(!g.over && g.best >= 77 && g.score == 0 && g.board.iter().all(|&c| c == 0));
}

#[test]
fn keys_drive_the_piece() {
    let mut g = game();
    g.cur = Piece { kind: 5, rot: 0, x: 3, y: 4 };
    assert!(g.key(GameKey::Left));
    assert_eq!(g.cur.x, 2);
    assert!(g.key(GameKey::Right));
    assert!(g.key(GameKey::Down));
    assert_eq!((g.cur.y, g.score), (5, 1));
    assert!(g.key(GameKey::Up));
    assert_eq!(g.cur.rot, 1);
    assert!(g.key(GameKey::Char('z')));
    assert_eq!(g.cur.rot, 0);
    assert!(!g.key(GameKey::Char('q')));
}

#[test]
fn save_load_roundtrip_and_rejects_bad_data() {
    let mut g = game();
    g.key(GameKey::Left);
    g.tick(700);
    g.hold();
    let v = g.save();
    let back = load(&v).expect("loads");
    assert_eq!(back.save(), v);
    let mut bad = v.clone();
    bad["board"] = serde_json::json!([1, 2, 3]);
    assert!(load(&bad).is_none());
    let mut bad = v.clone();
    bad["cur"]["kind"] = serde_json::json!(9);
    assert!(load(&bad).is_none());
    assert!(load(&serde_json::json!({"level": "easy"})).is_none());
}

#[test]
fn loaded_game_continues_identically() {
    let mut a = game();
    for _ in 0..30 {
        a.hard_drop();
        if a.over {
            break;
        }
    }
    let mut b = Blocks::fresh(Level::Normal, 1, 0);
    for _ in 0..10 {
        b.hard_drop();
    }
    let mut c: Blocks = serde_json::from_value(b.save()).unwrap();
    for _ in 0..10 {
        b.hard_drop();
        c.hard_drop();
    }
    assert_eq!(b.save(), c.save());
}

#[test]
fn random_play_never_panics() {
    let keys = [
        GameKey::Left,
        GameKey::Right,
        GameKey::Down,
        GameKey::Up,
        GameKey::Space,
        GameKey::Char('z'),
        GameKey::Char('c'),
        GameKey::Enter,
    ];
    let mut g = game();
    let mut r = Rng::new(5);
    for i in 0..20_000 {
        g.key(keys[r.range(0, keys.len() as i64) as usize]);
        g.tick(r.range(0, 120) as u32);
        if i % 500 == 0 {
            let v = g.save();
            assert_eq!(load(&v).unwrap().save(), v);
        }
    }
    assert!(g.moves > 0);
}

#[test]
fn draws_at_any_size() {
    let mut g = game();
    for _ in 0..5 {
        g.hard_drop();
    }
    for over in [false, true] {
        g.over = over;
        for (w, h) in [(0, 0), (1, 1), (10, 4), (45, 21), (46, 21), (80, 24), (200, 60)] {
            let a = Rect::new(0, 0, w, h);
            let mut buf = Buffer::empty(a);
            g.draw(&mut buf, a);
        }
    }
    g.over = false;
    let a = Rect::new(0, 0, 80, 24);
    let mut buf = Buffer::empty(a);
    g.draw(&mut buf, a);
    let text: String = buf.content().iter().map(|c| c.symbol()).collect();
    assert!(text.contains("hold") && text.contains("next") && text.contains('█') && text.contains('░'));
}
