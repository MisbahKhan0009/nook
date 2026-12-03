use super::board::{self, CARDS, Kind, LOCKUP, SQUARES, ring_xy};
use super::*;
use std::collections::HashSet;

fn game() -> Tycoon {
    Tycoon::fresh(Level::Normal, 1, 4)
}

/// Index of the square called `name`.
fn sq(name: &str) -> usize {
    SQUARES.iter().position(|s| s.name == name).unwrap()
}

/// Give player `p` the whole group `g`.
fn give_set(t: &mut Tycoon, p: usize, g: u8) {
    for i in board::group_squares(g) {
        t.owner[i] = p as i8;
    }
}

#[test]
fn board_is_consistent() {
    assert_eq!(SQUARES.len(), 32);
    assert!(SQUARES.iter().all(|s| s.name.chars().count() <= 6));
    let props = SQUARES.iter().filter(|s| matches!(s.kind, Kind::Prop { .. })).count();
    assert_eq!(props, 16);
    let sizes: Vec<usize> = (0..6).map(|g| board::group_squares(g).len()).collect();
    assert_eq!(sizes, vec![2, 3, 3, 3, 3, 2]);
    assert_eq!(SQUARES.iter().filter(|s| s.kind == Kind::Depot).count(), 4);
    assert_eq!(SQUARES[LOCKUP as usize].kind, Kind::Lockup);
    let cells: HashSet<(u16, u16)> = (0..32).map(ring_xy).collect();
    assert_eq!(cells.len(), 32);
    assert!(cells.iter().all(|&(x, y)| x == 0 || y == 0 || x == 8 || y == 8));
    assert_eq!(ring_xy(0), (8, 8));
    assert_eq!(ring_xy(8), (0, 8));
    assert_eq!(ring_xy(16), (0, 0));
    assert_eq!(ring_xy(24), (8, 0));
}

#[test]
fn rent_grows_with_sets_houses_depots_and_utilities() {
    let mut t = game();
    let clay = sq("Clay");
    t.owner[clay] = 1;
    assert_eq!(t.rent(clay), 10);
    give_set(&mut t, 1, 2);
    assert_eq!(t.rent(clay), 20, "full set doubles bare rent");
    t.houses[clay] = 2;
    assert_eq!(t.rent(clay), 150);
    t.houses[clay] = 5;
    assert_eq!(t.rent(clay), 1250);
    t.owner[sq("Rail N")] = 2;
    assert_eq!(t.rent(sq("Rail N")), 25);
    t.owner[sq("Rail E")] = 2;
    t.owner[sq("Rail S")] = 2;
    assert_eq!(t.rent(sq("Rail N")), 100);
    t.dice = (3, 4);
    t.owner[sq("Power")] = 3;
    assert_eq!(t.rent(sq("Power")), 28);
    t.owner[sq("Water")] = 3;
    assert_eq!(t.rent(sq("Power")), 70);
    assert_eq!(t.rent(sq("Moss")), 0, "unowned");
}

#[test]
fn buying_and_passing() {
    let mut t = game();
    t.pos[0] = sq("Clay") as u8;
    t.land(0);
    assert_eq!(t.phase, Phase::Buy);
    assert!(t.key(GameKey::Char('b')));
    assert_eq!(t.owner[sq("Clay")], 0);
    assert_eq!(t.cash[0], 1500 - 140);
    assert_eq!(t.phase, Phase::Manage);
    // Pass on another street.
    t.phase = Phase::Roll;
    t.pos[0] = sq("Brick") as u8;
    t.land(0);
    assert!(t.key(GameKey::Char('s')));
    assert_eq!(t.owner[sq("Brick")], -1);
    assert_eq!(t.phase, Phase::Manage);
    // Cannot afford: no buy phase.
    t.cash[0] = 100;
    t.pos[0] = sq("Crest") as u8;
    t.land(0);
    assert_eq!(t.phase, Phase::Manage);
    assert_eq!(t.owner[sq("Crest")], -1);
}

#[test]
fn landing_on_rent_tax_and_start_bonus() {
    let mut t = game();
    t.owner[sq("Fern")] = 2;
    t.pos[0] = sq("Fern") as u8;
    t.land(0);
    assert_eq!((t.cash[0], t.cash[2]), (1496, 1504));
    t.pos[0] = sq("Levy") as u8;
    t.land(0);
    assert_eq!(t.cash[0], 1396);
    // Passing Start pays 200.
    let mut t = game();
    t.pos[0] = 30;
    t.dice = (1, 2);
    t.advance(0, 3);
    assert_eq!(t.pos[0], 1);
    assert_eq!(t.cash[0], 1700);
}

#[test]
fn building_needs_a_set_and_goes_evenly() {
    let mut t = game();
    let (clay, brick, slate) = (sq("Clay"), sq("Brick"), sq("Slate"));
    t.owner[clay] = 0;
    t.owner[brick] = 0;
    assert!(!t.can_build(0, clay), "set incomplete");
    t.owner[slate] = 0;
    assert!(t.build(0, clay));
    assert!(!t.can_build(0, clay), "must build the others first");
    assert!(t.build(0, brick) && t.build(0, slate) && t.build(0, clay));
    assert_eq!(t.houses[clay], 2);
    assert_eq!(t.cash[0], 1500 - 400);
    t.houses = vec![0; 32];
    for &i in &[clay, brick, slate] {
        t.houses[i] = 5;
    }
    assert!(t.buildable(0).is_empty(), "hotels are the limit");
    t.houses[brick] = 4;
    t.cash[0] = 50;
    assert!(!t.can_build(0, brick), "needs cash for the house");
}

#[test]
fn bankruptcy_hands_assets_to_the_creditor_and_ends_the_game() {
    let mut t = Tycoon::fresh(Level::Normal, 2, 2);
    t.owner[sq("Fig")] = 0;
    t.cash[0] = 20;
    t.pos[0] = sq("Pier") as u8;
    t.owner[sq("Pier")] = 1;
    t.owner[sq("Quay")] = 1;
    t.owner[sq("Harbor")] = 1;
    t.houses[sq("Pier")] = 3;
    t.land(0);
    assert!(t.out[0]);
    assert_eq!(t.owner[sq("Fig")], 1);
    assert_eq!(t.winner, Some(1));
    assert_eq!(t.outcome(), Some(Outcome::Lost));
    assert!(!t.key(GameKey::Space));
}

#[test]
fn selling_houses_can_cover_a_debt() {
    let mut t = game();
    give_set(&mut t, 0, 4);
    t.houses[sq("Harbor")] = 2;
    t.cash[0] = 10;
    assert!(t.pay(0, 100, Some(1)));
    assert_eq!(t.houses[sq("Harbor")], 0);
    assert_eq!(t.cash[1], 1600);
}

#[test]
fn lockup_flow() {
    let mut t = game();
    t.pos[0] = sq("Arrest") as u8;
    t.land(0);
    assert_eq!((t.pos[0], t.jail[0]), (LOCKUP, 0));
    assert_eq!(t.phase, Phase::Manage);
    // Failed attempts count; the third pays the fine.
    t.jail[0] = 2;
    t.phase = Phase::Roll;
    for seed in 0..100 {
        let mut u = t.clone();
        u.rng = Rng::new(seed);
        u.roll();
        if u.dice.0 != u.dice.1 {
            assert_eq!(u.jail[0], -1);
            assert!(u.log.iter().any(|l| l.text.starts_with("paid 50")));
            return;
        }
    }
    panic!("no non-double rolled");
}

#[test]
fn jail_doubles_and_two_failures() {
    let mut t = game();
    t.go_jail(0);
    let mut seen_fail = false;
    for seed in 0..200 {
        let mut u = t.clone();
        u.rng = Rng::new(seed);
        u.roll();
        if u.turn == 1 {
            seen_fail = true;
            assert_eq!(u.jail[0], 1, "a failed attempt ends the turn");
        } else {
            assert!(u.jail[0] <= 0, "a double frees the player (a luck card may re-arrest)");
        }
    }
    assert!(seen_fail);
}

#[test]
fn doubles_roll_again_and_three_go_to_jail() {
    let mut t = game();
    for seed in 0..300 {
        let mut u = t.clone();
        u.rng = Rng::new(seed);
        u.roll();
        if u.dice.0 == u.dice.1 && u.phase == Phase::Manage {
            assert!(u.again);
            u.end_turn();
            assert_eq!((u.turn, u.phase), (0, Phase::Roll), "same player rolls again");
            break;
        }
    }
    t.doubles = 2;
    for seed in 0..300 {
        let mut u = t.clone();
        u.rng = Rng::new(seed);
        u.roll();
        if u.dice.0 == u.dice.1 {
            assert_eq!(u.pos[0], LOCKUP);
            assert_eq!(u.turn, 1);
            return;
        }
    }
    panic!("no double found");
}

#[test]
fn cards_apply_and_the_deck_cycles() {
    for (idx, &(card, _)) in CARDS.iter().enumerate() {
        let mut t = game();
        t.deck = vec![idx as u8].into_iter().chain((0..12u8).filter(|&c| c != idx as u8)).collect();
        t.pos[0] = 2;
        t.draw_card(0);
        assert!(t.valid(), "card {idx} leaves a valid game");
        match card {
            board::Card::Gain(a) => assert_eq!(t.cash[0], 1500 + a),
            board::Card::Pay(a) => assert_eq!(t.cash[0], 1500 - a),
            board::Card::EachOther(a) => assert_eq!(t.cash[0], 1500 + 3 * a),
            board::Card::GoStart => assert_eq!((t.pos[0], t.cash[0]), (0, 1700)),
            board::Card::Arrest => assert_eq!(t.pos[0], LOCKUP),
            board::Card::NearestDepot => assert_eq!(t.pos[0], sq("Rail N") as u8),
            board::Card::Forward(3) => assert_eq!(t.pos[0], 5 - 0),
            board::Card::Back(3) => assert_eq!(t.pos[0], 31),
            _ => unreachable!(),
        }
    }
    let mut t = game();
    for _ in 0..13 {
        t.draw_card(0);
        t.pos[0] = 2;
        t.phase = Phase::Roll;
    }
    assert_eq!(t.deck_pos, 1);
}

#[test]
fn trade_by_value() {
    let mut t = game();
    t.owner[sq("Moss")] = 1;
    t.phase = Phase::Manage;
    assert!(t.key(GameKey::Char('t')));
    assert_eq!(t.trade, Some(Trade { sq: sq("Moss") as u8, offer: 60 }));
    assert!(t.key(GameKey::Char('y')), "a low offer is declined");
    assert_eq!(t.owner[sq("Moss")], 1);
    assert!(t.log.last().unwrap().text.starts_with("turned down"));
    // Normal bots ask 125 percent: 75.
    assert!(t.key(GameKey::Up) && t.key(GameKey::Up));
    assert!(t.key(GameKey::Char('y')));
    assert_eq!(t.owner[sq("Moss")], 0, "80 clears the 75 ask");
    assert_eq!(t.cash[0], 1420);
    // A bot will not sell out of its own full set.
    let mut t = game();
    give_set(&mut t, 1, 0);
    assert_eq!(t.bot_ask(1, sq("Moss"), 0), None);
    // Completing the buyer's set costs more.
    let mut t = game();
    t.owner[sq("Fern")] = 0;
    t.owner[sq("Moss")] = 1;
    assert_eq!(t.bot_ask(1, sq("Moss"), 0), Some(60 * 200 / 100));
}

#[test]
fn bot_buy_and_build_rules() {
    let mut t = Tycoon::fresh(Level::Hard, 3, 4);
    t.cash[1] = 250;
    assert!(t.bot_wants(1, sq("Clay")), "250 - 140 > 100");
    assert!(!t.bot_wants(1, sq("Harbor")), "250 - 220 is under the reserve");
    t.owner[sq("Moss")] = 1;
    t.cash[1] = 70;
    assert!(t.bot_wants(1, sq("Fern")), "completes a set, always buy");
    // Even building: the street with fewer houses first.
    let mut t = Tycoon::fresh(Level::Hard, 3, 4);
    give_set(&mut t, 1, 0);
    t.houses[sq("Moss")] = 1;
    assert_eq!(t.bot_build_choice(1), Some(sq("Fern")));
}

#[test]
fn bot_waits_between_steps() {
    let mut t = game();
    t.turn = 1;
    assert!(!t.tick(449));
    assert!(t.tick(1));
    assert!(!t.key(GameKey::Space), "not the human's turn");
}

#[test]
fn round_limit_picks_the_richest() {
    let mut t = game();
    t.round = MAX_ROUNDS;
    t.turn = 3;
    t.cash[2] = 5000;
    t.end_turn();
    assert_eq!(t.winner, Some(2));
}

#[test]
fn save_load_round_trip() {
    let mut t = game();
    for _ in 0..40 {
        t.key(GameKey::Space);
        t.key(GameKey::Char('b'));
        t.key(GameKey::Enter);
        t.tick(450);
    }
    let v = t.save();
    let back = load(&v).expect("loads");
    assert_eq!(back.save(), v);
    assert!(load(&serde_json::json!({"cash": []})).is_none());
    let mut bad = v.clone();
    bad["pos"][0] = serde_json::json!(40);
    assert!(load(&bad).is_none());
    let mut bad = v.clone();
    bad["owner"][0] = serde_json::json!(1);
    assert!(load(&bad).is_none(), "Start cannot be owned");
}

/// Bots drive all four seats; every step must keep the game valid and games end within the cap.
#[test]
fn bots_play_whole_games_legally() {
    let mut finished = 0;
    let mut games = 0;
    for seed in 0..18u64 {
        for level in [Level::Easy, Level::Normal, Level::Hard] {
            games += 1;
            let mut t = Tycoon::fresh(level, seed, 4);
            for step in 0..30_000 {
                if t.winner.is_some() {
                    break;
                }
                t.bot_step();
                if step % 97 == 0 {
                    assert!(t.valid(), "seed {seed} step {step}");
                }
                // Houses only stand on full sets of their owner.
                for i in 0..32 {
                    if t.houses[i] > 0 {
                        let g = board::group_of(i).unwrap();
                        assert!(t.owner[i] >= 0 && t.owns_set(t.owner[i] as usize, g));
                    }
                }
            }
            if t.winner.is_some() {
                finished += 1;
                assert!(t.valid());
            }
        }
    }
    assert_eq!(finished, games, "every bot game ends within the step cap");
}

#[test]
fn draws_at_every_size_and_shows_the_ring() {
    let mut t = game();
    t.owner[sq("Clay")] = 0;
    t.houses[sq("Clay")] = 2;
    for (w, h) in [(0, 0), (1, 1), (40, 12), (65, 20), (200, 60)] {
        let area = Rect::new(0, 0, w, h);
        let mut buf = Buffer::empty(area);
        t.draw(&mut buf, area);
    }
    let area = Rect::new(0, 0, 80, 24);
    let mut buf = Buffer::empty(area);
    t.draw(&mut buf, area);
    let text: String = buf.content().iter().map(|c| c.symbol()).collect();
    for k in ["Your turn", "Start", "Lockup", "Crest", "$1500", "▪▪"] {
        assert!(text.contains(k), "missing {k}");
    }
}

#[test]
fn facts_and_status() {
    let mut t = game();
    assert_eq!(t.status(), "–");
    t.owner[sq("Moss")] = 0;
    t.moves = 5;
    t.round = 14;
    assert_eq!(t.status(), "◐ round 14");
    let f = t.facts();
    assert_eq!(f[1], ("cash".to_string(), "$1500".to_string()));
    assert_eq!(f[3], ("owned".to_string(), "Moss".to_string()));
    assert!(!t.hints().is_empty());
}
