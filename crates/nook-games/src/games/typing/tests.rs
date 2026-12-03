use super::*;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

fn game() -> Typing {
    let mut g = Typing::fresh(Level::Normal, 1, 0, 0);
    g.text = "the cat sat".to_string();
    g
}

fn type_all(g: &mut Typing, s: &str) {
    for c in s.chars() {
        g.key(if c == ' ' { GameKey::Space } else { GameKey::Char(c) });
    }
}

#[test]
fn wpm_and_accuracy_maths() {
    assert_eq!(wpm(250, 60_000), 50);
    assert_eq!(wpm(50, 12_000), 50);
    assert_eq!(wpm(10, 0), 0);
    assert_eq!(accuracy(0, 0), 100);
    assert_eq!(accuracy(100, 4), 96);
    assert_eq!(accuracy(3, 1), 67);
}

#[test]
fn typing_counts_errors_and_backspace_fixes() {
    let mut g = game();
    type_all(&mut g, "thx");
    assert_eq!((g.keys, g.errors), (3, 1));
    assert_eq!(g.correct(), 2);
    assert!(g.key(GameKey::Backspace));
    type_all(&mut g, "e cat sat");
    assert_eq!(g.result, Some(Outcome::Won));
    assert_eq!(g.keys, 3 + 9);
    assert_eq!(accuracy(g.keys, g.errors), 92);
}

#[test]
fn finishing_needs_every_error_fixed() {
    let mut g = game();
    type_all(&mut g, "the cat sax");
    assert_eq!(g.typed.len(), g.len());
    assert!(g.result.is_none(), "a wrong last letter does not finish");
    assert!(!g.key(GameKey::Char('z')), "no typing past the end");
    g.key(GameKey::Backspace);
    type_all(&mut g, "t");
    assert_eq!(g.result, Some(Outcome::Won));
    assert_eq!(g.wins, 1);
}

#[test]
fn clock_starts_with_the_first_key() {
    let mut g = game();
    assert!(!g.tick(1000));
    assert_eq!(g.elapsed, 0);
    g.key(GameKey::Char('t'));
    assert!(g.tick(1000));
    assert_eq!(g.elapsed, 1000);
    assert_eq!(g.live_wpm(), wpm(1, 1000));
}

#[test]
fn bot_speed_is_near_its_target_with_variance() {
    for (level, target) in [(Level::Easy, 28.0), (Level::Normal, 48.0), (Level::Hard, 78.0)] {
        let mut g = Typing::fresh(level, 3, 0, 0);
        g.text = "a".repeat(400);
        g.key(GameKey::Char('a'));
        let mut t = 0;
        while g.result.is_none() && t < 600_000 {
            g.tick(20);
            t += 20;
        }
        assert_eq!(g.result, Some(Outcome::Lost), "{level:?}");
        let got = g.bot_wpm as f64;
        assert!(got > target * 0.6 && got < target * 1.2, "{level:?}: {got} vs {target}");
    }
}

#[test]
fn bot_makes_and_fixes_typos() {
    let mut b = bot::Bot::new();
    let mut rng = Rng::new(9);
    let mut saw_wrong = false;
    for _ in 0..4000 {
        bot::advance(&mut b, Level::Easy, 300, 20, &mut rng);
        saw_wrong |= b.wrong > 0;
        assert!(b.wrong <= 3 && b.pos <= 300);
    }
    assert!(saw_wrong, "easy bot should typo");
    assert!(b.pos > 0);
}

#[test]
fn human_win_beats_a_slow_bot() {
    let mut g = Typing::fresh(Level::Easy, 5, 0, 0);
    let text = g.text.clone();
    for c in text.chars() {
        g.key(if c == ' ' { GameKey::Space } else { GameKey::Char(c) });
        g.tick(60);
    }
    assert_eq!(g.outcome(), Some(Outcome::Won));
    assert!(g.key(GameKey::Enter));
    assert!(g.result.is_none() && g.typed.is_empty());
    assert_eq!(g.wins, 1);
}

#[test]
fn texts_wrap_without_losing_characters() {
    for level in [Level::Easy, Level::Normal, Level::Hard] {
        let t: Vec<char> = text::pick(level, &mut Rng::new(2)).chars().collect();
        for w in [1, 10, 30, 70] {
            let lines = text::wrap(&t, w);
            assert_eq!(lines.first().map(|l| l.0), Some(0));
            assert_eq!(lines.last().map(|l| l.1), Some(t.len()));
            assert!(lines.windows(2).all(|p| p[0].1 == p[1].0));
        }
    }
}

#[test]
fn save_load_roundtrip_and_bad_data() {
    let mut g = Typing::fresh(Level::Hard, 4, 0, 0);
    let first = g.text.chars().next().unwrap();
    g.key(GameKey::Char(first));
    g.tick(777);
    let v = g.save();
    let back = load(&v).expect("loads");
    assert_eq!(back.save(), v);
    assert!(load(&serde_json::json!("garbage")).is_none());
    assert!(load(&serde_json::json!({"text": ""})).is_none());
}

#[test]
fn many_ticks_and_odd_keys_do_not_panic() {
    let mut g = Typing::fresh(Level::Normal, 6, 0, 0);
    g.key(GameKey::Char('é'));
    for i in 0..5000u32 {
        g.tick(33);
        g.key(GameKey::Digit((i % 10) as u8));
        g.key(GameKey::Backspace);
        g.key(GameKey::Up);
        if g.result.is_some() {
            g.key(GameKey::Enter);
        }
    }
}

#[test]
fn draws_at_any_size() {
    let mut g = Typing::fresh(Level::Hard, 1, 0, 0);
    g.key(GameKey::Char('x'));
    for (w, h) in [(0, 0), (1, 1), (30, 8), (44, 12), (80, 24), (200, 60)] {
        let area = Rect::new(0, 0, w, h);
        let mut buf = Buffer::empty(area);
        g.draw(&mut buf, area);
    }
}
