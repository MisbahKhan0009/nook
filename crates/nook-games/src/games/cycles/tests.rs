use super::*;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

fn game(level: Level) -> Cycles {
    Cycles::fresh(level, 1, 1, 0, 0)
}

#[test]
fn bot_count_follows_level() {
    assert_eq!(game(Level::Easy).cyc.len(), 2);
    assert_eq!(game(Level::Normal).cyc.len(), 3);
    assert_eq!(game(Level::Hard).cyc.len(), 4);
}

#[test]
fn wall_crash_loses_the_round() {
    let mut g = game(Level::Easy);
    g.cyc[0] = Cyc { x: 0, y: 5, dir: Dir::Left, alive: true };
    g.step();
    assert!(!g.cyc[0].alive);
    assert_eq!(g.outcome(), Some(Outcome::Lost));
    assert_eq!(g.losses, 1);
}

#[test]
fn trail_crash_loses_and_trails_stay() {
    let mut g = game(Level::Easy);
    let at = g.idx(10, 5);
    g.grid[at] = 2;
    g.cyc[0] = Cyc { x: 9, y: 5, dir: Dir::Right, alive: true };
    g.step();
    assert!(!g.cyc[0].alive);
    let start = g.idx(3, 9);
    assert_eq!(g.grid[start], 1, "the starting cell of you stays a trail");
}

#[test]
fn outlasting_the_bots_wins_and_enter_starts_the_next_round() {
    let mut g = game(Level::Easy);
    g.cyc[1].alive = false;
    g.check_end();
    assert_eq!(g.outcome(), Some(Outcome::Won));
    assert_eq!(g.wins, 1);
    assert!(g.key(GameKey::Enter));
    assert_eq!((g.round, g.wins, g.result), (2, 1, None));
}

#[test]
fn head_on_collision_kills_both() {
    let mut g = game(Level::Easy);
    g.cyc[0] = Cyc { x: 10, y: 5, dir: Dir::Right, alive: true };
    g.cyc[1] = Cyc { x: 12, y: 5, dir: Dir::Left, alive: true };
    let (a, b) = (g.idx(10, 5), g.idx(12, 5));
    g.grid[a] = 1;
    g.grid[b] = 2;
    g.step();
    // The bot may turn away on its own; if it kept going, both must be dead.
    if g.cyc[1].dir == Dir::Left {
        assert!(!g.cyc[0].alive && !g.cyc[1].alive);
        assert_eq!(g.outcome(), Some(Outcome::Draw));
    } else {
        assert!(g.cyc[0].alive);
    }
}

#[test]
fn reversing_is_ignored_and_queue_is_bounded() {
    let mut g = game(Level::Normal);
    assert!(!g.key(GameKey::Left));
    assert!(g.key(GameKey::Up));
    assert!(g.key(GameKey::Left));
    assert!(!g.key(GameKey::Down));
    assert_eq!(g.queue.len(), 2);
}

#[test]
fn tick_uses_dt() {
    let mut g = game(Level::Normal);
    assert!(!g.tick(g.step_ms() - 1));
    assert!(g.tick(1));
    assert_eq!(g.moves, 1);
}

#[test]
fn bots_never_crash_when_a_free_move_exists() {
    for level in [Level::Easy, Level::Normal, Level::Hard] {
        for seed in 0..3u64 {
            let mut g = Cycles::fresh(level, seed, 1, 0, 0);
            let mut rng = Rng::new(seed + 100);
            for _ in 0..250 {
                if g.result.is_some() {
                    break;
                }
                for i in 1..g.cyc.len() {
                    if !g.cyc[i].alive {
                        continue;
                    }
                    let c = g.cyc[i].clone();
                    let d = bot::choose(&g, i, &mut rng);
                    let any = Dir::ALL.iter().any(|&o| {
                        o != c.dir.opposite() && g.free(c.x + o.delta().0, c.y + o.delta().1)
                    });
                    if any {
                        assert!(g.free(c.x + d.delta().0, c.y + d.delta().1), "{level:?} {seed}");
                    }
                }
                // the player drives straight and turns when about to hit something
                let c = g.cyc[0].clone();
                if !g.free(c.x + c.dir.delta().0, c.y + c.dir.delta().1) {
                    g.cyc[0].dir = Dir::ALL[(seed as usize) % 4];
                }
                g.step();
            }
        }
    }
}

#[test]
fn hard_bot_avoids_a_dead_end() {
    let mut g = game(Level::Hard);
    // a closed pocket to the left of the bot; right stays open
    g.cyc[1] = Cyc { x: 20, y: 9, dir: Dir::Up, alive: true };
    for x in 16..=19 {
        for y in [8, 10] {
            let at = g.idx(x, y);
            g.grid[at] = 3;
        }
    }
    let at = g.idx(16, 9);
    g.grid[at] = 3;
    let mut rng = Rng::new(1);
    assert_ne!(bot::choose(&g, 1, &mut rng), Dir::Left);
}

#[test]
fn save_load_roundtrip_and_bad_data() {
    let mut g = game(Level::Hard);
    g.tick(900);
    let v = g.save();
    let back = load(&v).expect("loads");
    assert_eq!(back.save(), v);
    assert!(load(&serde_json::json!({"w": 1})).is_none());
    assert!(load(&serde_json::json!("garbage")).is_none());
}

#[test]
fn long_simulation_does_not_panic() {
    for level in [Level::Easy, Level::Normal, Level::Hard] {
        let mut g = Cycles::fresh(level, 5, 1, 0, 0);
        for i in 0..1500u32 {
            g.tick(33);
            if i % 7 == 0 {
                g.key(GameKey::Right);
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
    let mut g = game(Level::Normal);
    g.cyc[0].alive = false;
    g.check_end();
    for (w, h) in [(0, 0), (1, 1), (20, 5), (80, 24), (200, 60)] {
        let area = Rect::new(0, 0, w, h);
        let mut buf = Buffer::empty(area);
        g.draw(&mut buf, area);
    }
}
