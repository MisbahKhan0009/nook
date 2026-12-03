use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::puzzles::{self, BUNDLED};
use super::solver::{self, E, F, Solutions, U};
use super::*;

fn line(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| match c {
            '#' => F,
            'x' => E,
            _ => U,
        })
        .collect()
}

fn narrowed(clue: &[u8], s: &str) -> Option<String> {
    let mut l = line(s);
    solver::solve_line(clue, &mut l)?;
    Some(
        l.iter()
            .map(|&c| match c {
                F => '#',
                E => 'x',
                _ => '?',
            })
            .collect(),
    )
}

#[test]
fn clues_from_a_picture() {
    let p = puzzles::from_art("heart", BUNDLED[0].1);
    let c = solver::clues(&p.sol, p.w, p.h);
    assert_eq!(c.rows, vec![vec![1, 1], vec![5], vec![5], vec![3], vec![1]]);
    assert_eq!(c.cols, vec![vec![2], vec![4], vec![4], vec![4], vec![2]]);
    assert_eq!(
        solver::runs([true, true, false, true].into_iter()),
        vec![2, 1]
    );
    assert!(solver::runs([false, false].into_iter()).is_empty());
}

#[test]
fn line_solver_deduces_what_is_certain() {
    assert_eq!(narrowed(&[3], "?????").as_deref(), Some("??#??"));
    assert_eq!(narrowed(&[5], "?????").as_deref(), Some("#####"));
    assert_eq!(narrowed(&[1, 1], "???").as_deref(), Some("#x#"));
    assert_eq!(narrowed(&[], "???").as_deref(), Some("xxx"));
    assert_eq!(narrowed(&[2, 1], "?????").as_deref(), Some("?#???"));
    assert_eq!(narrowed(&[2], "#????").as_deref(), Some("##xxx"));
    assert_eq!(narrowed(&[2], "?x???").as_deref(), Some("xx?#?"));
    assert_eq!(narrowed(&[4], "x????").as_deref(), Some("x####"));
    assert_eq!(
        narrowed(&[3], "#x???"),
        None,
        "a filled cell cut off from the rest"
    );
    assert_eq!(narrowed(&[6], "?????"), None, "does not fit");
}

#[test]
fn ambiguous_picture_is_not_unique() {
    // The classic 2x2 swap: two pictures share these clues.
    let c = solver::Clues {
        rows: vec![vec![1], vec![1]],
        cols: vec![vec![1], vec![1]],
    };
    assert_eq!(solver::solve(&c, 2, 2, 1000), Solutions::NotUnique);
}

#[test]
fn unique_picture_is_found_exactly() {
    let p = puzzles::from_art("cup", BUNDLED[4].1);
    let c = solver::clues(&p.sol, p.w, p.h);
    assert_eq!(solver::solve(&c, p.w, p.h, 1000), Solutions::One(p.sol));
}

#[test]
fn every_bundled_puzzle_has_one_solution() {
    let mut sizes = [0usize; 3];
    let mut bad = 0;
    for (name, art) in BUNDLED {
        let p = puzzles::from_art(name, art);
        assert!(
            p.sol.len() == p.w * p.h && art.iter().all(|r| r.len() == p.w),
            "{name}"
        );
        let c = solver::clues(&p.sol, p.w, p.h);
        let r = solver::solve(&c, p.w, p.h, 5000);
        if r != Solutions::One(p.sol.clone()) {
            eprintln!("NOT UNIQUE: {name}");
            bad += 1;
        }
        sizes[(p.w / 5) - 1] += 1;
    }
    assert_eq!(bad, 0);
    assert!(sizes[0] >= 5 && sizes[1] >= 3 && sizes[2] >= 2, "{sizes:?}");
}

#[test]
fn generated_puzzles_have_one_solution_for_every_level() {
    for level in [Level::Easy, Level::Normal, Level::Hard] {
        for seed in 0..6 {
            let g = Nonograms::fresh(level, seed, 0);
            let p = puzzles::Puzzle {
                w: g.w,
                h: g.h,
                sol: g.sol.clone(),
                name: g.name.clone(),
            };
            assert_eq!(p.w, puzzles::spec(level).0);
            assert!(puzzles::is_unique(&p), "{level:?} seed {seed} {}", g.name);
        }
    }
}

#[test]
fn generator_density_follows_the_level() {
    let mut rng = Rng::new(11);
    let p = puzzles::generate(&mut rng, 10, 0.6, 500).expect("a puzzle");
    let d = p.sol.iter().filter(|&&s| s).count() as f64 / 100.0;
    assert!((0.4..0.8).contains(&d), "density {d}");
}

fn solve_by_keys(g: &mut Nonograms) {
    for y in 0..g.h {
        for x in 0..g.w {
            while g.cx < x {
                g.key(GameKey::Right);
            }
            while g.cx > x {
                g.key(GameKey::Left);
            }
            while g.cy < y {
                g.key(GameKey::Down);
            }
            if g.sol[y * g.w + x] {
                g.key(GameKey::Space);
            }
        }
    }
}

#[test]
fn win_detection_and_next_puzzle() {
    let mut g = Nonograms::fresh(Level::Easy, 3, 0);
    assert_eq!(g.outcome(), None);
    solve_by_keys(&mut g);
    assert!(
        g.solved && g.outcome() == Some(Outcome::Won),
        "{:?}",
        g.save()
    );
    assert_eq!((g.puzzles_solved, g.status()), (1, "solved".to_string()));
    assert!(!g.key(GameKey::Char('x')), "no edits once solved");
    assert!(g.key(GameKey::Enter));
    assert!(!g.solved && g.puzzles_solved == 1 && g.moves == 0);
}

#[test]
fn wrong_fill_is_not_a_win_and_marks_do_not_count() {
    let mut g = Nonograms::fresh(Level::Easy, 3, 0);
    solve_by_keys(&mut g);
    g.next_puzzle();
    for _ in 0..2 {
        g.key(GameKey::Space);
    }
    assert_eq!(g.cells[0], U, "space twice toggles back");
    g.key(GameKey::Char('x'));
    assert_eq!(g.cells[0], E);
    g.key(GameKey::Backspace);
    assert_eq!(g.cells[0], U);
    assert!(!g.solved);
}

#[test]
fn completed_lines_are_detected() {
    let mut g = Nonograms::fresh(Level::Easy, 3, 0);
    g.sol = puzzles::from_art("heart", BUNDLED[0].1).sol;
    g.clues = solver::clues(&g.sol, 5, 5);
    g.cells = vec![U; 25];
    assert!(!g.row_done(1));
    for x in 0..5 {
        g.cells[5 + x] = F;
    }
    assert!(g.row_done(1) && !g.row_done(2) && g.lines_done() == 1);
}

#[test]
fn cursor_stays_inside() {
    let mut g = Nonograms::fresh(Level::Easy, 3, 0);
    assert!(!g.key(GameKey::Left) && !g.key(GameKey::Up));
    for _ in 0..9 {
        g.key(GameKey::Right);
        g.key(GameKey::Down);
    }
    assert_eq!((g.cx, g.cy), (g.w - 1, g.h - 1));
}

#[test]
fn save_load_round_trip() {
    let mut g = Nonograms::fresh(Level::Normal, 8, 2);
    for k in [
        GameKey::Space,
        GameKey::Right,
        GameKey::Char('x'),
        GameKey::Down,
        GameKey::Space,
    ] {
        g.key(k);
    }
    let saved = g.save();
    let back = load(&saved).expect("loads");
    assert_eq!(back.save(), saved);
    assert_eq!(back.facts(), g.facts());
    let mut bad = saved.clone();
    bad["cells"] = serde_json::json!([1, 2]);
    assert!(load(&bad).is_none());
    let mut bad = saved;
    bad["solved"] = serde_json::json!(true);
    assert!(load(&bad).is_none());
}

#[test]
fn draws_at_every_size_and_shows_clues() {
    for level in [Level::Easy, Level::Normal, Level::Hard] {
        let g = Nonograms::fresh(level, 4, 0);
        for (w, h) in [(0, 0), (1, 1), (10, 4), (80, 24), (200, 60)] {
            let area = Rect::new(0, 0, w, h);
            let mut buf = Buffer::empty(area);
            g.draw(&mut buf, area);
        }
    }
    let g = Nonograms::fresh(Level::Easy, 4, 0);
    let area = Rect::new(0, 0, 80, 24);
    let mut buf = Buffer::empty(area);
    g.draw(&mut buf, area);
    let text: String = buf.content().iter().map(|c| c.symbol()).collect();
    assert!(text.contains("space fill") && text.contains('·'));
}
