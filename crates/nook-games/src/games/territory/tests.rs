use super::*;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

/// A game with every cell unowned and only you at (5, 8) on a strip of land at x = 5.
fn lab() -> Territory {
    let mut g = Territory::fresh(Level::Normal, 1, 0, 0);
    g.owner.iter_mut().for_each(|o| *o = 0);
    for y in 5..=11 {
        let at = g.idx(5, y);
        g.owner[at] = 1;
    }
    g.pl[0].x = 5;
    g.pl[0].y = 8;
    // park the bots away from the lab
    for (i, p) in g.pl.iter_mut().enumerate().skip(1) {
        p.x = 20 + i as i32 * 3;
        p.y = 15;
    }
    g
}

fn go(g: &mut Territory, dirs: &[Dir]) {
    for &d in dirs {
        g.pl[0].dir = d;
        g.advance(0);
    }
}

#[test]
fn closing_a_loop_captures_the_enclosed_area() {
    let mut g = lab();
    go(&mut g, &[Dir::Right, Dir::Right, Dir::Up, Dir::Up, Dir::Up, Dir::Left]);
    assert!(g.pl[0].out, "still outside");
    go(&mut g, &[Dir::Left]); // back onto x = 5
    assert!(!g.pl[0].out);
    assert!(g.trail.iter().all(|&t| t == 0), "trail is consumed");
    let owned = |x, y| g.owner[g.idx(x, y)] == 1;
    assert!(owned(6, 6) && owned(6, 7), "enclosed cells are captured");
    assert!(owned(7, 8) && owned(7, 5), "the trail itself becomes land");
    assert!(!owned(8, 6) && !owned(6, 9), "outside cells are not");
}

#[test]
fn capture_takes_enemy_land_inside_the_loop() {
    let mut g = lab();
    let at = g.idx(6, 6);
    g.owner[at] = 2;
    go(&mut g, &[Dir::Right, Dir::Right, Dir::Up, Dir::Up, Dir::Up, Dir::Left, Dir::Left]);
    assert_eq!(g.owner[at], 1);
}

#[test]
fn hitting_your_own_trail_kills_you() {
    let mut g = lab();
    go(&mut g, &[Dir::Right, Dir::Right, Dir::Up, Dir::Left, Dir::Down]);
    assert!(!g.pl[0].alive, "walked back onto its own trail");
    assert_eq!(g.owner.iter().filter(|&&o| o == 1).count(), 0, "land is lost too");
    assert!(g.trail.iter().all(|&t| t != 1));
}

#[test]
fn hitting_an_enemy_trail_kills_its_owner() {
    let mut g = lab();
    let at = g.idx(7, 8);
    g.trail[at] = 2;
    g.pl[1].out = true;
    let theirs = g.idx(25, 15);
    g.trail[theirs] = 2;
    go(&mut g, &[Dir::Right, Dir::Right]);
    assert!(g.pl[0].alive);
    assert!(!g.pl[1].alive);
    assert_eq!(g.kills, 1);
    assert!(g.trail.iter().filter(|&&t| t == 2).count() == 0, "its trail is gone");
}

#[test]
fn walls_kill_and_lost_is_reported() {
    let mut g = lab();
    g.pl[0].x = 0;
    g.pl[0].dir = Dir::Left;
    g.step();
    assert_eq!(g.outcome(), Some(Outcome::Lost));
}

#[test]
fn win_by_share_or_when_all_bots_are_out() {
    let mut g = lab();
    for o in g.owner.iter_mut().take(g.w as usize * 8) {
        *o = 1;
    }
    g.check_end();
    assert_eq!(g.outcome(), Some(Outcome::Won));
    assert_eq!(g.wins, 1);
    let mut g = lab();
    for i in 1..4 {
        g.kill(i);
    }
    g.check_end();
    assert_eq!(g.outcome(), Some(Outcome::Won));
    assert!(g.key(GameKey::Enter));
    assert_eq!(g.result, None);
}

#[test]
fn share_and_status() {
    let g = Territory::fresh(Level::Easy, 1, 0, 0);
    let expect = 9 * 100 / (W * H) as u32;
    assert_eq!(g.share(0), expect);
    assert_eq!(g.status(), format!("◐ {expect}%"));
}

#[test]
fn bots_never_steer_into_a_wall_or_own_trail_when_safe() {
    for level in [Level::Easy, Level::Normal, Level::Hard] {
        for seed in 0..3u64 {
            let mut g = Territory::fresh(level, seed, 0, 0);
            let mut rng = Rng::new(seed + 7);
            for _ in 0..300 {
                if g.result.is_some() {
                    break;
                }
                for i in 1..4 {
                    if !g.pl[i].alive {
                        continue;
                    }
                    let before = g.pl[i].clone();
                    bot::steer(&mut g, i, &mut rng);
                    let after = g.pl[i].dir;
                    let ok = |d: Dir| {
                        let (nx, ny) = (before.x + d.delta().0, before.y + d.delta().1);
                        g.inside(nx, ny) && g.trail[g.idx(nx, ny)] != i as u8 + 1
                    };
                    if Dir::ALL.iter().any(|&d| d != before.dir.opposite() && ok(d)) {
                        assert!(ok(after) && after != before.dir.opposite(), "{level:?} {seed} {i}");
                    }
                }
                // keep the player alive and busy
                if g.pl[0].alive && !g.inside(g.pl[0].x + g.pl[0].dir.delta().0, g.pl[0].y + g.pl[0].dir.delta().1) {
                    g.pl[0].dir = g.pl[0].dir.opposite();
                }
                g.step();
            }
        }
    }
}

#[test]
fn bots_expand_their_territory_over_time() {
    let mut g = Territory::fresh(Level::Normal, 11, 0, 0);
    g.pl[0].alive = true;
    let mut grew = false;
    for _ in 0..2500 {
        if g.result.is_some() {
            break;
        }
        // you stay home: walk back and forth on your own block
        let p = &g.pl[0];
        let d = if p.x <= 3 { Dir::Right } else if p.x >= 5 { Dir::Left } else { p.dir };
        g.pl[0].dir = d;
        g.step();
        grew |= (1..4).any(|i| g.pl[i].alive && g.share(i) > 2);
    }
    assert!(grew, "a bot should capture something");
}

#[test]
fn save_load_roundtrip_and_bad_data() {
    let mut g = Territory::fresh(Level::Hard, 3, 0, 0);
    g.tick(2000);
    let v = g.save();
    let back = load(&v).expect("loads");
    assert_eq!(back.save(), v);
    assert!(load(&serde_json::json!("garbage")).is_none());
    assert!(load(&serde_json::json!({"w": 1})).is_none());
}

#[test]
fn long_simulation_does_not_panic() {
    for level in [Level::Easy, Level::Normal, Level::Hard] {
        let mut g = Territory::fresh(level, 5, 0, 0);
        for i in 0..2500u32 {
            g.tick(33);
            if i % 5 == 0 {
                g.key(GameKey::Right);
                g.key(GameKey::Up);
                g.key(GameKey::Left);
                g.key(GameKey::Down);
            }
            if g.result.is_some() {
                g.key(GameKey::Enter);
            }
        }
        let _ = (g.status(), g.facts(), g.hints());
    }
}

#[test]
fn draws_at_any_size() {
    let mut g = Territory::fresh(Level::Normal, 1, 0, 0);
    g.kill(0);
    g.check_end();
    for (w, h) in [(0, 0), (1, 1), (20, 5), (80, 24), (200, 60)] {
        let area = Rect::new(0, 0, w, h);
        let mut buf = Buffer::empty(area);
        g.draw(&mut buf, area);
    }
}
