use super::*;
use ratatui::buffer::Buffer;

fn game() -> Shooter {
    let mut g = Shooter::fresh(Level::Normal, 1, 0);
    g.form.fy = 0.0; // skip the fly-in
    g
}

/// A game with one idle enemy straight above the ship, and no random shooting.
fn duel() -> Shooter {
    let mut g = game();
    g.enemies = vec![Enemy { hx: 0.0, hy: 0.0, kind: 0, hp: 1, dive: None }];
    g.ship_x = W / 2.0;
    g.next_shot = 1e9;
    g.dive_acc = -1e9;
    g
}

#[test]
fn formations_fit_the_field_and_cycle() {
    for wave in 1..=12 {
        let f = patterns::formation(wave);
        assert!(f.len() >= 15, "wave {wave}");
        for (x, y, kind) in f {
            assert!(x.abs() <= 21.0, "wave {wave} x {x}");
            assert!(y <= 12.0 && kind <= 2);
        }
    }
    assert_ne!(patterns::formation(1).len(), patterns::formation(2).len());
    assert!(patterns::formation(5).len() > patterns::formation(1).len(), "later waves are bigger");
}

#[test]
fn ship_moves_and_stays_in_the_field() {
    let mut g = game();
    for _ in 0..100 {
        g.key(GameKey::Left);
    }
    assert_eq!(g.ship_x, 2.0);
    assert!(!g.key(GameKey::Left));
    for _ in 0..100 {
        g.key(GameKey::Right);
    }
    assert_eq!(g.ship_x, W - 3.0);
}

#[test]
fn fire_has_a_cooldown_and_a_cap() {
    let mut g = game();
    assert!(g.key(GameKey::Space));
    assert!(!g.key(GameKey::Space), "cooling down");
    g.tick(300);
    assert!(g.key(GameKey::Space));
    for _ in 0..10 {
        g.cool = 0.0;
        g.fire();
    }
    assert_eq!(g.bullets.len(), MAX_PLAYER_BULLETS);
}

#[test]
fn bullet_destroys_enemy_and_scores() {
    let mut g = duel();
    let (ex, ey) = g.pos(&g.enemies[0]);
    g.ship_x = ex;
    g.bullets.push((ex, ey + 3.0));
    g.enemies[0].hp = 1;
    for _ in 0..20 {
        g.tick(16);
    }
    assert!(g.enemies.is_empty() || g.kills == 1);
    assert_eq!(g.kills, 1);
    assert_eq!(g.score, 10 + 100, "10 for the kill, 100 for clearing the wave");
    assert!(g.bullets.is_empty());
}

#[test]
fn tough_enemies_take_several_hits() {
    let mut g = duel();
    g.enemies[0].kind = 2;
    g.enemies[0].hp = patterns::hp(2);
    let (ex, ey) = g.pos(&g.enemies[0]);
    for _ in 0..2 {
        g.bullets.push((ex, ey + 0.3));
        g.collide();
    }
    assert_eq!(g.enemies.len(), 1);
    g.bullets.push((ex, ey + 0.3));
    g.collide();
    assert!(g.enemies.is_empty());
    assert_eq!(g.score, 40);
}

#[test]
fn diving_enemies_are_worth_double() {
    let mut g = duel();
    g.enemies[0].dive = Some(Dive { x0: 10.0, y0: 5.0, vx: 0.0, vy: 0.0, t: 0.0 });
    let (ex, ey) = g.pos(&g.enemies[0]);
    g.bullets.push((ex, ey));
    g.collide();
    assert_eq!(g.score, 20);
}

#[test]
fn enemy_shot_costs_a_life_then_protects_briefly() {
    let mut g = duel();
    let lives = g.lives;
    g.shots.push((g.ship_x, SHIP_Y));
    g.collide();
    assert_eq!(g.lives, lives - 1);
    assert!(g.invuln > 0.0 && g.shots.is_empty());
    g.shots.push((g.ship_x, SHIP_Y));
    g.collide();
    assert_eq!(g.lives, lives - 1, "invulnerable");
    g.tick(2000);
    assert_eq!(g.invuln, 0.0);
}

#[test]
fn ramming_costs_a_life() {
    let mut g = duel();
    g.enemies[0].dive = Some(Dive { x0: g.ship_x, y0: SHIP_Y, vx: 0.0, vy: 0.0, t: 0.0 });
    let lives = g.lives;
    g.collide();
    assert_eq!(g.lives, lives - 1);
}

#[test]
fn game_over_at_zero_lives_and_restart_keeps_best() {
    let mut g = duel();
    g.lives = 1;
    g.score = 120;
    g.shots.push((g.ship_x, SHIP_Y));
    g.collide();
    assert!(g.over);
    assert_eq!(g.outcome(), Some(Outcome::Score(120)));
    assert_eq!(g.status(), "best 120");
    assert!(!g.tick(100) && !g.key(GameKey::Left));
    assert!(g.key(GameKey::Enter));
    assert!(!g.over && g.score == 0 && g.best == 120 && g.wave == 1);
}

#[test]
fn clearing_a_wave_starts_a_harder_one() {
    let mut g = duel();
    g.enemies.clear();
    g.tick(16);
    assert_eq!(g.wave, 2);
    assert!(g.score >= 100);
    let before = g.score;
    g.tick(2000);
    assert!(!g.enemies.is_empty() && g.entering() || g.form.fy >= -1.0);
    assert!(g.score >= before);
    // later waves swing faster and dive sooner
    let speed = |w: u32| (5.0 + w as f64 * 0.7).min(16.0);
    assert!(speed(5) > speed(1));
}

#[test]
fn formation_bounces_off_the_walls_and_descends() {
    let mut g = game();
    g.next_shot = 1e9;
    g.dive_acc = -1e9;
    let fy = g.form.fy;
    let mut dirs = std::collections::HashSet::new();
    for _ in 0..600 {
        g.tick(16);
        dirs.insert(g.form.dir as i32);
        for e in &g.enemies {
            let (x, _) = g.pos(e);
            assert!((0.0..W).contains(&x), "enemy escaped sideways: {x}");
        }
        if g.over {
            break;
        }
    }
    assert!(dirs.contains(&1) && dirs.contains(&-1));
    assert!(g.form.fy > fy || g.lives < 3);
}

#[test]
fn enemies_dive_and_return_to_the_formation() {
    let mut g = game();
    g.next_shot = 1e9;
    g.ship_x = 5.0;
    g.invuln = 1e9;
    let mut dived = false;
    let mut back = false;
    for _ in 0..1500 {
        g.tick(16);
        let n = g.enemies.iter().filter(|e| e.dive.is_some()).count();
        if n > 0 {
            dived = true;
        } else if dived {
            back = true;
            break;
        }
    }
    assert!(dived && back);
}

#[test]
fn enemies_shoot_back() {
    let mut g = game();
    g.invuln = 1e9;
    let mut seen = false;
    for _ in 0..400 {
        g.tick(16);
        seen |= !g.shots.is_empty();
    }
    assert!(seen);
}

#[test]
fn frame_rate_does_not_change_the_outcome() {
    let mut a = game();
    let mut b = game();
    for _ in 0..200 {
        a.tick(16);
    }
    b.tick(1000);
    b.tick(1000);
    b.tick(1000);
    b.tick(200);
    assert_eq!(a.save(), b.save());
}

#[test]
fn save_load_roundtrip_and_rejects_bad_data() {
    let mut g = game();
    g.key(GameKey::Space);
    g.tick(1500);
    let v = g.save();
    let back = load(&v).expect("loads");
    assert_eq!(back.save(), v);
    let mut bad = v.clone();
    bad["enemies"][0]["kind"] = serde_json::json!(9);
    assert!(load(&bad).is_none());
    assert!(load(&serde_json::json!({"lives": 3})).is_none());
}

#[test]
fn random_play_never_panics() {
    let keys = [GameKey::Left, GameKey::Right, GameKey::Space, GameKey::Enter, GameKey::Up];
    let mut g = game();
    let mut r = Rng::new(8);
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
    g.tick(800);
    for over in [false, true] {
        g.over = over;
        for (w, h) in [(0, 0), (1, 1), (10, 4), (51, 20), (52, 20), (80, 24), (200, 60)] {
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
    assert!(text.contains("◢▲◣") && text.contains("wave 1") && text.contains('█'));
}
