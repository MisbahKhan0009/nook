use super::*;
use ratatui::buffer::Buffer;

fn game() -> Asteroids {
    let mut g = Asteroids::fresh(Level::Normal, 1, 0);
    g.invuln = 0.0;
    g
}

/// An empty field with a single rock and no spawning, for precise collision tests.
fn arena() -> Asteroids {
    let mut g = game();
    g.rocks.clear();
    g.inter = 1e9; // wave logic idles
    g
}

fn rock(g: &mut Asteroids, x: f64, y: f64, size: u8) {
    let mut r = g.make_rock(x, y, size, 0.0);
    r.vx = 0.0;
    r.vy = 0.0;
    r.spin = 0.0;
    g.rocks.push(r);
}

fn rock_near(g: &mut Asteroids, dx: f64, dy: f64, size: u8) {
    let (x, y) = (g.ship.x + dx, g.ship.y + dy);
    rock(g, x, y, size);
}

#[test]
fn wave_spawns_clear_of_the_ship_and_grows() {
    let g = game();
    assert_eq!(g.rocks.len(), 4);
    for r in &g.rocks {
        assert_eq!(r.size, 3);
        let d = wrap_delta(r.x, g.ship.x, W).hypot(wrap_delta(r.y, g.ship.y, PH));
        assert!(d >= 14.0);
    }
    let mut g = game();
    g.wave = 20;
    g.spawn_wave();
    assert_eq!(g.rocks.len(), 10, "capped");
}

#[test]
fn turning_and_thrust_change_heading_and_speed() {
    let mut g = arena();
    assert_eq!(g.heading().0.abs() < 1e-9, true);
    g.key(GameKey::Right);
    assert!((g.ship.angle - TURN_STEP).abs() < 1e-9);
    g.key(GameKey::Left);
    g.key(GameKey::Left);
    assert!(g.ship.angle > 5.9, "wraps below zero");
    g.ship.angle = 0.0;
    assert!(g.key(GameKey::Up));
    g.tick(160);
    assert!(g.ship.vy < -2.0, "thrust pushes up the screen: {}", g.ship.vy);
    assert!(g.ship.vx.abs() < 1e-9);
    assert!(g.ship.vx.hypot(g.ship.vy) <= MAX_SPEED);
}

#[test]
fn ship_and_rocks_wrap_around() {
    let mut g = arena();
    g.ship.x = W - 0.1;
    g.ship.vx = 20.0;
    g.tick(100);
    assert!(g.ship.x < 5.0, "wrapped to the left edge: {}", g.ship.x);
    g.ship.y = 0.1;
    g.ship.vy = -20.0;
    g.tick(100);
    assert!(g.ship.y > PH - 5.0, "wrapped to the bottom: {}", g.ship.y);
    assert_eq!(wrap(-1.0, W), W - 1.0);
    assert!((wrap_delta(1.0, W - 1.0, W) - 2.0).abs() < 1e-9, "distance across the seam");
}

#[test]
fn bullets_fire_with_cooldown_cap_and_expire() {
    let mut g = arena();
    assert!(g.key(GameKey::Space));
    assert!(!g.key(GameKey::Space));
    for _ in 0..10 {
        g.cool = 0.0;
        g.fire();
    }
    assert_eq!(g.bullets.len(), MAX_BULLETS);
    g.tick(1200);
    assert!(g.bullets.is_empty());
}

#[test]
fn hitting_a_big_rock_splits_it_in_two_mediums() {
    let mut g = arena();
    rock(&mut g, 30.0, 10.0, 3);
    g.bullets.push(Bullet { x: 30.0, y: 10.0, vx: 0.0, vy: 0.0, life: 1.0 });
    g.collide();
    assert_eq!(g.rocks.len(), 2);
    assert!(g.rocks.iter().all(|r| r.size == 2 && r.x == 30.0 && r.y == 10.0));
    assert_eq!(g.score, 20);
    assert!(g.bullets.is_empty());
    assert_eq!(g.kills, 1);
}

#[test]
fn medium_splits_into_smalls_and_small_vanishes() {
    let mut g = arena();
    rock(&mut g, 30.0, 10.0, 2);
    g.destroy_rock(0);
    assert_eq!(g.rocks.len(), 2);
    assert!(g.rocks.iter().all(|r| r.size == 1));
    assert_eq!(g.score, 50);
    g.destroy_rock(0);
    g.destroy_rock(0);
    assert!(g.rocks.is_empty());
    assert_eq!(g.score, 50 + 100 + 100);
}

#[test]
fn split_children_move_faster_than_a_still_parent() {
    let mut g = arena();
    rock(&mut g, 30.0, 10.0, 3);
    g.destroy_rock(0);
    assert!(g.rocks.iter().all(|r| r.vx.hypot(r.vy) > 1.0));
}

#[test]
fn colliding_costs_a_life_and_respawns_protected() {
    let mut g = arena();
    let lives = g.lives;
    g.ship.vx = 5.0;
    rock_near(&mut g, 2.0, 0.0, 3);
    g.collide();
    assert_eq!(g.lives, lives - 1);
    assert!(g.invuln > 0.0);
    assert_eq!((g.ship.x, g.ship.vx), (W / 2.0, 0.0));
    rock_near(&mut g, 0.0, 0.0, 3);
    let before = g.lives;
    g.collide();
    assert_eq!(g.lives, before, "protected while blinking");
}

#[test]
fn near_miss_does_not_collide() {
    let mut g = arena();
    rock_near(&mut g, 15.0, 0.0, 3);
    g.collide();
    assert_eq!(g.lives, 3);
    // hits work across the wrap seam too
    let mut g = arena();
    g.ship.x = 0.5;
    let y = g.ship.y;
    rock(&mut g, W - 1.0, y, 2);
    g.collide();
    assert_eq!(g.lives, 2);
}

#[test]
fn game_over_then_restart_keeps_best() {
    let mut g = arena();
    g.lives = 1;
    g.score = 340;
    rock_near(&mut g, 0.0, 0.0, 3);
    g.collide();
    assert!(g.over);
    assert_eq!(g.outcome(), Some(Outcome::Score(360)));
    assert!(!g.tick(100) && !g.key(GameKey::Left));
    assert!(g.key(GameKey::Enter));
    assert!(!g.over && g.score == 0 && g.best == 360 && g.wave == 1);
    assert_eq!(g.status(), "best 360");
}

#[test]
fn clearing_the_field_starts_the_next_wave() {
    let mut g = game();
    g.rocks.clear();
    g.tick(16);
    assert_eq!(g.wave, 2);
    assert_eq!(g.score, 250);
    assert!(g.rocks.is_empty());
    g.tick(1700);
    assert_eq!(g.rocks.len(), 5);
}

#[test]
fn extra_life_every_5000_points() {
    let mut g = arena();
    g.score = 4990;
    rock(&mut g, 30.0, 10.0, 3);
    let lives = g.lives;
    g.destroy_rock(0);
    assert_eq!(g.lives, lives + 1);
}

#[test]
fn frame_rate_does_not_change_the_outcome() {
    let (mut a, mut b) = (game(), game());
    a.key(GameKey::Up);
    b.key(GameKey::Up);
    for _ in 0..200 {
        a.tick(16);
    }
    for ms in [1000, 1000, 1000, 200] {
        b.tick(ms);
    }
    assert_eq!(a.save(), b.save());
}

#[test]
fn render_uses_half_blocks() {
    let g = game();
    let cv = view::render(&g);
    let (sx, sy) = (g.ship.x.round() as i32, g.ship.y.round() as i32);
    let lit = (sx - 4..=sx + 4).flat_map(|x| (sy - 5..=sy + 5).map(move |y| (x, y)));
    assert!(lit.filter(|&(x, y)| cv.get(x, y).is_some()).count() >= 6, "ship outline is drawn");
    let a = Rect::new(0, 0, 80, 24);
    let mut buf = Buffer::empty(a);
    g.draw(&mut buf, a);
    let text: String = buf.content().iter().map(|c| c.symbol()).collect();
    assert!(text.contains('▀') || text.contains('▄') || text.contains('█'));
    assert!(text.contains("wave 1"));
}

#[test]
fn save_load_roundtrip_and_rejects_bad_data() {
    let mut g = game();
    g.key(GameKey::Space);
    g.key(GameKey::Up);
    g.tick(700);
    let v = g.save();
    let back = load(&v).expect("loads");
    assert_eq!(back.save(), v);
    let mut bad = v.clone();
    bad["rocks"][0]["size"] = serde_json::json!(7);
    assert!(load(&bad).is_none());
    let mut bad = v.clone();
    bad["rocks"][0]["shape"] = serde_json::json!([1.0]);
    assert!(load(&bad).is_none());
    assert!(load(&serde_json::json!({"lives": 3})).is_none());
}

#[test]
fn random_play_never_panics() {
    let keys = [GameKey::Left, GameKey::Right, GameKey::Up, GameKey::Space, GameKey::Enter];
    let mut g = game();
    let mut r = Rng::new(4);
    for i in 0..20_000 {
        g.key(keys[r.range(0, 5) as usize]);
        g.tick(r.range(0, 80) as u32);
        if i % 1000 == 0 {
            let v = g.save();
            assert_eq!(load(&v).unwrap().save(), v);
        }
    }
}

#[test]
fn draws_at_any_size() {
    let mut g = game();
    g.key(GameKey::Space);
    g.key(GameKey::Up);
    g.tick(500);
    for over in [false, true] {
        g.over = over;
        for (w, h) in [(0, 0), (1, 1), (10, 4), (61, 22), (62, 22), (80, 24), (200, 60)] {
            let a = Rect::new(0, 0, w, h);
            let mut buf = Buffer::empty(a);
            g.draw(&mut buf, a);
        }
    }
}
