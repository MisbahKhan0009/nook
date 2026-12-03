//! Tycoon rules: rolling, landing, rent, cards, buying, building, trading, bankruptcy.

use super::board::{
    CARD_COUNT, CARDS, Card, JAIL_FINE, Kind, LOCKUP, MAX_HOUSES, PASS_START, RENT_STEPS,
    SQUARE_COUNT, SQUARES, buyable, group_of, group_squares, price,
};
use super::{LOG_MAX, LogEntry, MAX_ROUNDS, NAMES, Phase, Trade, Tycoon};

impl Tycoon {
    pub(super) fn say(&mut self, p: usize, text: String) {
        self.log.push(LogEntry { p: p as u8, text });
        if self.log.len() > LOG_MAX {
            self.log.remove(0);
        }
    }

    pub(super) fn owns_set(&self, p: usize, group: u8) -> bool {
        group_squares(group).iter().all(|&i| self.owner[i] == p as i8)
    }

    fn count_owned(&self, p: usize, kind: Kind) -> i32 {
        (0..SQUARE_COUNT).filter(|&i| self.owner[i] == p as i8 && SQUARES[i].kind == kind).count()
            as i32
    }

    pub(super) fn house_cost(i: usize) -> i32 {
        match SQUARES[i].kind {
            Kind::Prop { house, .. } => house,
            _ => 0,
        }
    }

    pub(super) fn net_worth(&self, p: usize) -> i32 {
        let assets: i32 = (0..SQUARE_COUNT)
            .filter(|&i| self.owner[i] == p as i8)
            .map(|i| price(i) + self.houses[i] as i32 * Self::house_cost(i))
            .sum();
        self.cash[p] + assets
    }

    /// Rent for landing on owned square `i`.
    pub(super) fn rent(&self, i: usize) -> i32 {
        let o = self.owner[i];
        if o < 0 {
            return 0;
        }
        let o = o as usize;
        match SQUARES[i].kind {
            Kind::Prop { group, base, .. } => {
                let h = self.houses[i] as usize;
                let r = base * RENT_STEPS[h];
                if h == 0 && self.owns_set(o, group) { r * 2 } else { r }
            }
            Kind::Depot => 25 << (self.count_owned(o, Kind::Depot) - 1).max(0),
            Kind::Utility => {
                let sum = (self.dice.0 + self.dice.1) as i32;
                sum * if self.count_owned(o, Kind::Utility) >= 2 { 10 } else { 4 }
            }
            _ => 0,
        }
    }

    // ---- turn flow ---------------------------------------------------------------------

    /// Roll the two dice for the player on turn.
    pub(super) fn roll(&mut self) {
        if self.phase != Phase::Roll || self.winner.is_some() {
            return;
        }
        let p = self.turn as usize;
        let (a, b) = (self.rng.range(1, 7) as u8, self.rng.range(1, 7) as u8);
        self.dice = (a, b);
        self.moves += 1;
        let sum = (a + b) as usize;
        let double = a == b;
        if self.jail[p] >= 0 {
            if double {
                self.jail[p] = -1;
                self.say(p, "rolled a double, out of the lockup".to_string());
            } else {
                self.jail[p] += 1;
                if self.jail[p] < 3 {
                    self.say(
                        p,
                        format!("rolled {a}+{b}, still in the lockup ({}/3)", self.jail[p]),
                    );
                    self.end_turn();
                    return;
                }
                self.jail[p] = -1;
                self.say(p, format!("paid {JAIL_FINE} to leave the lockup"));
                if !self.pay(p, JAIL_FINE, None) {
                    return;
                }
            }
            self.again = false;
            self.advance(p, sum);
            return;
        }
        self.doubles = if double { self.doubles + 1 } else { 0 };
        if self.doubles >= 3 {
            self.say(p, "three doubles, off to the lockup".to_string());
            self.go_jail(p);
            self.end_turn();
            return;
        }
        self.again = double;
        self.advance(p, sum);
    }

    /// Move `p` forward by `steps` (collecting at Start) and resolve the square.
    pub(super) fn advance(&mut self, p: usize, steps: usize) {
        let to = (self.pos[p] as usize + steps) % SQUARE_COUNT;
        let (a, b) = self.dice;
        self.step_to(p, to);
        self.say(p, format!("rolled {a}+{b} → {}", SQUARES[to].name));
        self.land(p);
    }

    /// Put `p` on square `to` going forward, paying the Start bonus when passing it.
    fn step_to(&mut self, p: usize, to: usize) {
        if to < self.pos[p] as usize {
            self.cash[p] += PASS_START;
            self.say(p, format!("passed Start, +{PASS_START}"));
        }
        self.pos[p] = to as u8;
    }

    pub(super) fn go_jail(&mut self, p: usize) {
        self.pos[p] = LOCKUP;
        self.jail[p] = 0;
        self.again = false;
        self.doubles = 0;
    }

    /// Resolve the square `p` stands on.
    pub(super) fn land(&mut self, p: usize) {
        let i = self.pos[p] as usize;
        match SQUARES[i].kind {
            Kind::Prop { .. } | Kind::Depot | Kind::Utility => match self.owner[i] {
                -1 => {
                    if self.cash[p] >= price(i) {
                        self.phase = Phase::Buy;
                        return;
                    }
                    self.say(p, format!("cannot afford {}", SQUARES[i].name));
                }
                o if o as usize != p => {
                    let rent = self.rent(i);
                    self.say(p, format!("pays {rent} rent to {}", NAMES[o as usize]));
                    if !self.pay(p, rent, Some(o as usize)) {
                        return;
                    }
                }
                _ => {}
            },
            Kind::Tax(t) => {
                self.say(p, format!("pays {t} tax"));
                if !self.pay(p, t, None) {
                    return;
                }
            }
            Kind::Luck => {
                self.draw_card(p);
                return;
            }
            Kind::Arrest => {
                self.say(p, "arrested, to the lockup".to_string());
                self.go_jail(p);
            }
            Kind::Start | Kind::Lockup | Kind::Rest => {}
        }
        self.after_land(p);
    }

    fn after_land(&mut self, p: usize) {
        if self.winner.is_none() && self.turn as usize == p && !self.out[p] {
            self.phase = Phase::Manage;
        }
    }

    pub(super) fn draw_card(&mut self, p: usize) {
        let idx = self.deck[self.deck_pos as usize] as usize;
        self.deck_pos = (self.deck_pos + 1) % CARD_COUNT as u8;
        let (card, text) = CARDS[idx];
        self.say(p, format!("luck: {text}"));
        let here = self.pos[p] as usize;
        match card {
            Card::Gain(a) => self.cash[p] += a,
            Card::Pay(a) => {
                if !self.pay(p, a, None) {
                    return;
                }
            }
            Card::EachOther(a) => {
                let others: Vec<usize> =
                    (0..self.n()).filter(|&q| q != p && !self.out[q]).collect();
                for q in others {
                    let ok = if a > 0 { self.pay(q, a, Some(p)) } else { self.pay(p, -a, Some(q)) };
                    if !ok && a < 0 {
                        return;
                    }
                }
            }
            Card::GoStart => {
                self.step_to(p, 0);
            }
            Card::Forward(n) => {
                self.step_to(p, (here + n as usize) % SQUARE_COUNT);
                self.land(p);
                return;
            }
            Card::Back(n) => {
                self.pos[p] = ((here + SQUARE_COUNT - n as usize) % SQUARE_COUNT) as u8;
                self.land(p);
                return;
            }
            Card::NearestDepot => {
                let to = (1..=SQUARE_COUNT)
                    .map(|d| (here + d) % SQUARE_COUNT)
                    .find(|&i| SQUARES[i].kind == Kind::Depot)
                    .unwrap_or(here);
                self.step_to(p, to);
                self.land(p);
                return;
            }
            Card::Arrest => self.go_jail(p),
        }
        self.after_land(p);
    }

    /// `p` pays `amount` to player `to` (or the bank). Sells houses if short and goes bankrupt
    /// if that is not enough. Returns false if `p` went bankrupt.
    pub(super) fn pay(&mut self, p: usize, amount: i32, to: Option<usize>) -> bool {
        while self.cash[p] < amount {
            let best = (0..SQUARE_COUNT)
                .filter(|&i| self.owner[i] == p as i8 && self.houses[i] > 0)
                .max_by_key(|&i| self.houses[i]);
            let Some(i) = best else { break };
            self.houses[i] -= 1;
            self.cash[p] += Self::house_cost(i) / 2;
            self.say(p, format!("sold a house on {}", SQUARES[i].name));
        }
        if self.cash[p] >= amount {
            self.cash[p] -= amount;
            if let Some(q) = to {
                self.cash[q] += amount;
            }
            return true;
        }
        self.bankrupt(p, to);
        false
    }

    pub(super) fn bankrupt(&mut self, p: usize, creditor: Option<usize>) {
        if let Some(q) = creditor {
            self.cash[q] += self.cash[p];
        }
        self.cash[p] = 0;
        for i in 0..SQUARE_COUNT {
            if self.owner[i] == p as i8 {
                self.owner[i] = creditor.map_or(-1, |q| q as i8);
                self.houses[i] = 0;
            }
        }
        self.out[p] = true;
        self.say(p, "is bankrupt".to_string());
        let alive: Vec<usize> = (0..self.n()).filter(|&q| !self.out[q]).collect();
        if let [w] = alive[..] {
            self.winner = Some(w as u8);
        }
        if self.turn as usize == p {
            self.end_turn();
        }
    }

    /// Finish the turn: same player again after a double, else the next player still in.
    pub(super) fn end_turn(&mut self) {
        if self.winner.is_some() {
            return;
        }
        let p = self.turn as usize;
        self.trade = None;
        self.acc = 0;
        self.dice = if self.again { self.dice } else { (0, 0) };
        if self.again && !self.out[p] && self.jail[p] < 0 {
            self.again = false;
            self.phase = Phase::Roll;
            return;
        }
        self.again = false;
        self.doubles = 0;
        let mut t = p;
        loop {
            t = (t + 1) % self.n();
            if t == 0 {
                self.round += 1;
            }
            if !self.out[t] {
                break;
            }
        }
        self.turn = t as u8;
        self.phase = Phase::Roll;
        self.dice = (0, 0);
        if self.round > MAX_ROUNDS {
            let best = (0..self.n()).filter(|&q| !self.out[q]).max_by_key(|&q| self.net_worth(q));
            self.winner = best.map(|q| q as u8);
        }
    }

    // ---- buying, building, trading -------------------------------------------------------

    /// Buy the square the player on turn stands on.
    pub(super) fn buy(&mut self) -> bool {
        let p = self.turn as usize;
        let i = self.pos[p] as usize;
        if self.phase != Phase::Buy || !buyable(i) || self.owner[i] != -1 || self.cash[p] < price(i)
        {
            return false;
        }
        self.cash[p] -= price(i);
        self.owner[i] = p as i8;
        self.say(p, format!("bought {} for {}", SQUARES[i].name, price(i)));
        self.after_land(p);
        true
    }

    pub(super) fn pass_buy(&mut self) {
        if self.phase != Phase::Buy {
            return;
        }
        let p = self.turn as usize;
        self.say(p, format!("passed on {}", SQUARES[self.pos[p] as usize].name));
        self.after_land(p);
    }

    /// Can `p` put a house on `i` now? Full colour set, built evenly, cash for the house.
    pub(super) fn can_build(&self, p: usize, i: usize) -> bool {
        let Kind::Prop { group, house, .. } = SQUARES[i].kind else { return false };
        let low = group_squares(group).iter().map(|&s| self.houses[s]).min().unwrap_or(0);
        !self.out[p]
            && self.owns_set(p, group)
            && self.houses[i] < MAX_HOUSES
            && self.houses[i] == low
            && self.cash[p] >= house
    }

    pub(super) fn buildable(&self, p: usize) -> Vec<usize> {
        (0..SQUARE_COUNT).filter(|&i| self.can_build(p, i)).collect()
    }

    pub(super) fn build(&mut self, p: usize, i: usize) -> bool {
        if !self.can_build(p, i) {
            return false;
        }
        self.cash[p] -= Self::house_cost(i);
        self.houses[i] += 1;
        let what = if self.houses[i] == MAX_HOUSES {
            "a hotel".to_string()
        } else {
            format!("house {}", self.houses[i])
        };
        self.say(p, format!("built {what} on {}", SQUARES[i].name));
        true
    }

    pub(super) fn human_build(&mut self) -> bool {
        let list = self.buildable(0);
        if list.is_empty() {
            return false;
        }
        let i = list[self.pick as usize % list.len()];
        self.build(0, i)
    }

    /// Squares owned by bots that the human may try to buy (no houses on the colour group).
    pub(super) fn trade_targets(&self) -> Vec<usize> {
        (0..SQUARE_COUNT)
            .filter(|&i| self.owner[i] > 0)
            .filter(|&i| {
                group_of(i).is_none_or(|g| group_squares(g).iter().all(|&s| self.houses[s] == 0))
            })
            .collect()
    }

    /// Open an offer on the next target (or move on to the next one).
    pub(super) fn cycle_trade(&mut self) -> bool {
        let targets = self.trade_targets();
        if targets.is_empty() {
            return false;
        }
        let next = match self.trade {
            Some(t) => targets.iter().copied().find(|&i| i > t.sq as usize).unwrap_or(targets[0]),
            None => targets[0],
        };
        self.trade = Some(Trade { sq: next as u8, offer: price(next) });
        true
    }

    pub(super) fn nudge_offer(&mut self, delta: i32) -> bool {
        let cap = self.cash[0];
        match &mut self.trade {
            Some(t) => {
                t.offer = (t.offer + delta).clamp(10, cap.max(10));
                true
            }
            None => false,
        }
    }

    /// Send the open offer: the owner bot accepts if the money is at least its asking value.
    pub(super) fn propose(&mut self) -> bool {
        let Some(t) = self.trade else { return false };
        let i = t.sq as usize;
        let o = self.owner[i];
        if o <= 0 || !self.trade_targets().contains(&i) {
            self.trade = None;
            return false;
        }
        let o = o as usize;
        if self.cash[0] < t.offer {
            self.say(0, "cannot cover that offer".to_string());
            return true;
        }
        match self.bot_ask(o, i, 0) {
            Some(ask) if t.offer >= ask => {
                self.cash[0] -= t.offer;
                self.cash[o] += t.offer;
                self.owner[i] = 0;
                self.say(
                    0,
                    format!("bought {} from {} for {}", SQUARES[i].name, NAMES[o], t.offer),
                );
                self.trade = None;
            }
            _ => self.say(o, format!("turned down {} for {}", SQUARES[i].name, t.offer)),
        }
        true
    }
}
