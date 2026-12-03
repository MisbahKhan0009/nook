use std::collections::BTreeMap;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::rules::{self, Code, Feedback};
use super::*;

#[test]
fn feedback_with_repeated_colours() {
    assert_eq!(rules::score(&[0, 0, 1, 1], &[0, 1, 0, 0]), (1, 2));
    assert_eq!(rules::score(&[1, 2, 3, 4], &[1, 1, 1, 1]), (1, 0));
    assert_eq!(rules::score(&[1, 1, 2, 2], &[2, 2, 1, 1]), (0, 4));
    assert_eq!(rules::score(&[0, 1, 2, 3], &[0, 1, 2, 3]), (4, 0));
    assert_eq!(rules::score(&[0, 1, 2, 3], &[4, 5, 6, 7]), (0, 0));
    assert_eq!(rules::score(&[0, 0, 0, 1], &[1, 0, 0, 0]), (2, 2));
    // A guess peg cannot be matched twice: one red in the secret gives one point only.
    assert_eq!(rules::score(&[0, 1, 2, 3], &[0, 0, 0, 0]), (1, 0));
    assert_eq!(rules::score(&[1, 0, 2, 3], &[0, 0, 0, 0]), (1, 0));
}

#[test]
fn code_sets_have_the_right_size() {
    assert_eq!(rules::all_codes(6, true).len(), 1296);
    assert_eq!(rules::all_codes(6, false).len(), 360);
    assert_eq!(rules::all_codes(8, true).len(), 4096);
    assert_eq!(rules::all_codes(5, false).len(), 120);
}

fn walk(cands: Vec<Code>, all: &[Code], depth: usize, worst: &mut usize, leaves: &mut usize) {
    let g = rules::knuth_guess(&cands, all);
    let mut groups: BTreeMap<Feedback, Vec<Code>> = BTreeMap::new();
    for c in cands {
        groups.entry(rules::score(&c, &g)).or_default().push(c);
    }
    for (fb, group) in groups {
        if fb == (4, 0) {
            *worst = (*worst).max(depth);
            *leaves += 1;
        } else {
            assert!(depth < 10, "no progress");
            walk(group, all, depth + 1, worst, leaves);
        }
    }
}

/// Walks the whole decision tree of the bot, so every one of the 1296 secrets is covered.
#[test]
fn knuth_solves_all_1296_codes_in_five_guesses() {
    let all = rules::all_codes(6, true);
    let (mut worst, mut leaves) = (0, 0);
    walk(all.clone(), &all, 1, &mut worst, &mut leaves);
    assert_eq!(leaves, 1296);
    assert!(worst <= 5, "worst case {worst}");
}

#[test]
fn first_guess_is_1122() {
    let all = rules::all_codes(6, true);
    assert_eq!(rules::knuth_guess(&all, &all), [0, 0, 1, 1]);
}

fn game(level: Level) -> Codebreaker {
    Codebreaker::fresh(level, 5)
}

#[test]
fn level_sets_colours_and_repeats() {
    let (e, n, h) = (game(Level::Easy), game(Level::Normal), game(Level::Hard));
    assert_eq!((e.colours, e.dups, e.hints_left), (5, false, 2));
    assert_eq!((n.colours, n.dups, n.hints_left), (6, false, 0));
    assert_eq!((h.colours, h.dups, h.hints_left), (8, true, 0));
    for seed in 0..50 {
        let g = Codebreaker::fresh(Level::Normal, seed);
        assert!((0..PEGS).all(|i| !g.secret[..i].contains(&g.secret[i])));
        assert!(g.secret.iter().all(|&c| c < 6));
    }
}

fn enter(g: &mut Codebreaker, code: Code) {
    for &c in &code {
        g.key(GameKey::Digit(c + 1));
    }
    g.key(GameKey::Enter);
}

#[test]
fn you_win_by_guessing() {
    let mut g = game(Level::Normal);
    g.secret = [0, 1, 2, 3];
    enter(&mut g, [3, 2, 1, 0]);
    assert_eq!(g.guesses[0].1, (0, 4));
    assert_eq!(g.outcome(), None);
    enter(&mut g, [0, 1, 2, 3]);
    assert_eq!(g.outcome(), Some(Outcome::Won));
    assert_eq!((g.wins, g.moves()), (1, 2));
    assert_eq!(g.status(), "won in 2");
    assert!(g.key(GameKey::Enter), "enter starts a new round");
    assert_eq!(g.outcome(), None);
    assert!(g.guesses.is_empty());
}

#[test]
fn ten_wrong_guesses_lose() {
    let mut g = game(Level::Normal);
    g.secret = [0, 1, 2, 3];
    for _ in 0..10 {
        assert_eq!(g.outcome(), None);
        enter(&mut g, [4, 4, 5, 5]);
    }
    assert_eq!(g.outcome(), Some(Outcome::Lost));
    assert_eq!(g.losses, 1);
    assert!(!g.key(GameKey::Digit(1)), "no input once over");
}

#[test]
fn incomplete_guess_is_not_submitted() {
    let mut g = game(Level::Normal);
    g.key(GameKey::Digit(1));
    assert!(!g.key(GameKey::Enter));
    assert!(g.guesses.is_empty());
    assert!(
        !g.key(GameKey::Digit(7)),
        "colour 7 does not exist at 6 colours"
    );
}

#[test]
fn editing_keys() {
    let mut g = game(Level::Normal);
    g.key(GameKey::Up);
    assert_eq!(g.cur[0], Some(0));
    g.key(GameKey::Down);
    assert_eq!(g.cur[0], Some(5));
    g.key(GameKey::Right);
    g.key(GameKey::Digit(2));
    assert_eq!((g.cur[1], g.pos), (Some(1), 2));
    g.key(GameKey::Backspace);
    assert_eq!((g.cur[1], g.pos), (None, 1));
}

#[test]
fn hints_only_on_easy_and_limited() {
    let mut g = game(Level::Easy);
    assert!(g.key(GameKey::Char('h')) && g.key(GameKey::Char('h')));
    assert!(!g.key(GameKey::Char('h')));
    assert_eq!(g.revealed.iter().filter(|r| **r).count(), 2);
    let mut n = game(Level::Normal);
    assert!(!n.key(GameKey::Char('h')));
}

#[test]
fn bot_cracks_a_code_through_ticks() {
    let mut g = game(Level::Hard);
    g.key(GameKey::Tab);
    assert_eq!((g.mode, g.phase, g.colours), (Mode::Bot, Phase::Setup, 6));
    assert!(!g.tick(5000), "bot waits for your code");
    enter(&mut g, [5, 0, 3, 3]);
    assert_eq!(g.phase, Phase::Play);
    assert!(!g.tick(100), "bot pauses between guesses");
    let mut n = 0;
    while g.outcome().is_none() && n < 12 {
        g.tick(BOT_PAUSE_MS);
        n += 1;
    }
    assert!(
        matches!(g.outcome(), Some(Outcome::Score(k)) if k <= 5),
        "{:?}",
        g.outcome()
    );
    assert_eq!(g.guesses.last().map(|x| x.0), Some([5, 0, 3, 3]));
    assert_eq!(g.bot_games, 1);
}

#[test]
fn tab_toggles_modes_both_ways() {
    let mut g = game(Level::Normal);
    g.key(GameKey::Tab);
    assert_eq!(g.mode, Mode::Bot);
    g.key(GameKey::Tab);
    assert_eq!((g.mode, g.phase), (Mode::You, Phase::Play));
}

#[test]
fn save_load_round_trip_in_both_modes() {
    let mut g = game(Level::Hard);
    enter(&mut g, [0, 1, 2, 3]);
    g.key(GameKey::Char('h'));
    let saved = g.save();
    assert_eq!(load(&saved).unwrap().save(), saved);
    g.key(GameKey::Tab);
    enter(&mut g, [1, 1, 2, 3]);
    g.tick(BOT_PAUSE_MS);
    g.tick(BOT_PAUSE_MS);
    let saved = g.save();
    let back = load(&saved).unwrap();
    assert_eq!(back.save(), saved);
    assert_eq!(back.facts(), g.facts(), "bot candidates are rebuilt");
}

#[test]
fn load_rejects_bad_data() {
    let mut v = game(Level::Normal).save();
    v["colours"] = serde_json::json!(12);
    assert!(load(&v).is_none());
    let mut v = game(Level::Normal).save();
    v["guesses"] = serde_json::json!([[[0, 1, 2, 3], [4, 0]]]);
    assert!(load(&v).is_none(), "feedback must match the secret");
    assert!(load(&serde_json::json!({"mode": "you"})).is_none());
}

#[test]
fn draws_at_every_size_and_phase() {
    let mut g = game(Level::Hard);
    for step in 0..3 {
        for (w, h) in [(0, 0), (1, 1), (10, 4), (80, 24), (200, 60)] {
            let area = Rect::new(0, 0, w, h);
            let mut buf = Buffer::empty(area);
            g.draw(&mut buf, area);
        }
        match step {
            0 => enter(&mut g, [0, 1, 2, 3]),
            _ => {
                g.key(GameKey::Tab);
            }
        }
    }
    let area = Rect::new(0, 0, 80, 24);
    let mut buf = Buffer::empty(area);
    game(Level::Normal).draw(&mut buf, area);
    let text: String = buf.content().iter().map(|c| c.symbol()).collect();
    assert!(text.contains("codebreaker") && text.contains("right place"));
}
