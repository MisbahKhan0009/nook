//! Tycoon bot: buy when the cash left after the purchase stays above a reserve (always when it
//! completes a colour set), build evenly on full sets, sell a street to the human by value.

use super::board::{Kind, SQUARES, group_of, group_squares, price};
use super::{Level, Phase, Tycoon};

impl Tycoon {
    /// Cash a bot of this level keeps back. Hard spends harder, easy is timid.
    fn reserve(&self) -> i32 {
        match self.level {
            Level::Easy => 300,
            Level::Normal => 200,
            Level::Hard => 100,
        }
    }

    /// Chance that an easy or normal bot does the opposite of what its heuristic says.
    fn mistake_chance(&self) -> f64 {
        match self.level {
            Level::Easy => 0.25,
            Level::Normal => 0.05,
            Level::Hard => 0.0,
        }
    }

    /// Would owning `i` give `p` every other street of its group?
    fn completes_set(&self, p: usize, i: usize) -> bool {
        group_of(i)
            .is_some_and(|g| group_squares(g).iter().all(|&s| s == i || self.owner[s] == p as i8))
    }

    /// The buy decision (before random mistakes).
    pub(super) fn bot_wants(&self, p: usize, i: usize) -> bool {
        self.completes_set(p, i) || self.cash[p] - price(i) > self.reserve()
    }

    /// The street a bot would build on next: evenly, cheapest level first, best rent first.
    pub(super) fn bot_build_choice(&self, p: usize) -> Option<usize> {
        self.buildable(p)
            .into_iter()
            .filter(|&i| self.cash[p] - Self::house_cost(i) > self.reserve())
            .max_by_key(|&i| {
                let base = if let Kind::Prop { base, .. } = SQUARES[i].kind { base } else { 0 };
                (-(self.houses[i] as i32), base, -(i as i32))
            })
    }

    /// The least cash bot `o` takes for square `i` from `buyer`; `None` if it will not sell.
    pub(super) fn bot_ask(&self, o: usize, i: usize, buyer: usize) -> Option<i32> {
        if let Some(g) = group_of(i) {
            let others_mine =
                group_squares(g).iter().filter(|&&s| s != i).all(|&s| self.owner[s] == o as i8);
            if others_mine {
                return None; // would break its own full set
            }
        }
        let (base, premium) = match self.level {
            Level::Easy => (100, 0),
            Level::Normal => (125, 75),
            Level::Hard => (150, 100),
        };
        let pct = base + if self.completes_set(buyer, i) { premium } else { 0 };
        Some(price(i) * pct / 100)
    }

    /// One bot action: roll, decide a purchase, build one house, or end the turn.
    pub(super) fn bot_step(&mut self) {
        let p = self.turn as usize;
        match self.phase {
            Phase::Roll => self.roll(),
            Phase::Buy => {
                let i = self.pos[p] as usize;
                let want = self.bot_wants(p, i) != self.rng.chance(self.mistake_chance());
                if want {
                    self.buy();
                } else {
                    self.pass_buy();
                }
            }
            Phase::Manage => {
                let skip = self.rng.chance(self.mistake_chance());
                match self.bot_build_choice(p).filter(|_| !skip) {
                    Some(i) => {
                        self.build(p, i);
                    }
                    None => self.end_turn(),
                }
            }
        }
    }
}
