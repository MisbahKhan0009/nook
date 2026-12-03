//! Ludo bot. Priority: capture > enter home > leave yard on 6 > safe square > advance the token
//! furthest at risk > advance the furthest token. Easy and normal mix in random moves.

use super::Ludo;
use super::rules::{HOME, dest, is_safe, ring_index};
use crate::game::Level;

impl Ludo {
    /// Could an opponent hit a token of `player` standing on ring square `ring` next roll?
    fn threatened(&self, player: usize, ring: usize) -> bool {
        if is_safe(ring) {
            return false;
        }
        (0..4).filter(|&q| q != player).any(|q| {
            self.tokens[q].iter().any(|&pos| {
                let Some(r) = ring_index(q, pos) else { return false };
                let gap = (ring + 52 - r) % 52;
                (1..=6).contains(&gap) && pos as usize + gap <= 50
            })
        })
    }

    /// Heuristic value of moving token `t` of `p` by `die`; higher is better.
    pub(super) fn move_score(&self, p: usize, t: usize, die: u8) -> i32 {
        let from = self.tokens[p][t];
        let Some(to) = dest(from, die) else { return i32::MIN };
        let dest_ring = ring_index(p, to);
        if let Some(r) = dest_ring.filter(|&r| !is_safe(r)) {
            let hit = self.others_on(p, r);
            if !hit.is_empty() {
                let worth: i32 = hit.iter().map(|&(q, k)| self.tokens[q][k] as i32).sum();
                return 1000 + worth;
            }
        }
        if to == HOME {
            return 900;
        }
        if to >= 51 && from < 51 {
            return 800;
        }
        if from < 0 {
            return 700;
        }
        if dest_ring.is_some_and(is_safe) {
            return 600 + to as i32;
        }
        let here = ring_index(p, from).is_some_and(|r| self.threatened(p, r));
        let there = dest_ring.is_some_and(|r| self.threatened(p, r));
        let base = if here { 400 + from as i32 } else { 100 + to as i32 };
        base - if there { 30 } else { 0 }
    }

    /// The token the bot on turn moves (always one of the legal moves).
    pub(super) fn bot_choice(&mut self) -> Option<usize> {
        let p = self.turn as usize;
        let legal = self.legal(p, self.die);
        if legal.is_empty() {
            return None;
        }
        let random = match self.level {
            Level::Easy => 0.5,
            Level::Normal => 0.12,
            Level::Hard => 0.0,
        };
        if self.rng.chance(random) {
            return Some(legal[self.rng.range(0, legal.len() as i64) as usize]);
        }
        legal.iter().copied().max_by_key(|&t| (self.move_score(p, t, self.die), -(t as i32)))
    }
}
