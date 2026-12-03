//! Ludo rules: geometry of the ring, legal moves, rolling and moving.

use super::{LOG_MAX, LogEntry, Ludo, Phase};

/// Last square of a token's path: the home cell.
pub const HOME: i8 = 56;
pub const NAMES: [&str; 4] = ["you", "amber", "red", "blue"];

/// Ring square (0..52) of a token at path position `pos` for `player`, if it is on the ring.
pub fn ring_index(player: usize, pos: i8) -> Option<usize> {
    (0..=50).contains(&pos).then(|| (13 * player + pos as usize) % 52)
}

/// Start squares and the star squares eight steps after them are safe.
pub fn is_safe(ring: usize) -> bool {
    ring % 13 == 0 || ring % 13 == 8
}

/// Where a token at `pos` lands after `die`, if that is allowed.
pub fn dest(pos: i8, die: u8) -> Option<i8> {
    if pos < 0 {
        return (die == 6).then_some(0);
    }
    let to = pos + die as i8;
    (to <= HOME).then_some(to)
}

impl Ludo {
    /// Tokens of `player` that can move with `die`.
    pub(super) fn legal(&self, player: usize, die: u8) -> Vec<usize> {
        (0..4).filter(|&t| dest(self.tokens[player][t], die).is_some()).collect()
    }

    /// Opponent tokens `(player, token)` standing on ring square `ring`.
    pub(super) fn others_on(&self, player: usize, ring: usize) -> Vec<(usize, usize)> {
        let mut v = Vec::new();
        for q in (0..4).filter(|&q| q != player) {
            for k in 0..4 {
                if ring_index(q, self.tokens[q][k]) == Some(ring) {
                    v.push((q, k));
                }
            }
        }
        v
    }

    pub(super) fn say(&mut self, p: usize, text: String) {
        self.log.push(LogEntry { p: p as u8, text });
        if self.log.len() > LOG_MAX {
            self.log.remove(0);
        }
    }

    fn next_turn(&mut self) {
        self.turn = (self.turn + 1) % 4;
        self.phase = Phase::Roll;
        self.die = 0;
        self.sixes = 0;
        self.acc = 0;
    }

    /// Roll the die for the player on turn (Roll phase). A single option is played for the human.
    pub(super) fn roll(&mut self) {
        if self.phase != Phase::Roll || self.winner.is_some() {
            return;
        }
        let p = self.turn as usize;
        let d = self.rng.range(1, 7) as u8;
        self.die = d;
        if d == 6 && self.sixes == 2 {
            self.say(p, "rolled three sixes, turn lost".to_string());
            self.next_turn();
            return;
        }
        let legal = self.legal(p, d);
        if legal.is_empty() {
            self.say(p, format!("rolled {d}, stuck"));
            self.next_turn();
            return;
        }
        self.phase = Phase::Pick;
        if p == 0 && legal.len() == 1 {
            self.choose(legal[0]);
        }
    }

    /// Move token `t` of the player on turn by the rolled die. False if not allowed.
    pub(super) fn choose(&mut self, t: usize) -> bool {
        let p = self.turn as usize;
        let d = self.die;
        if self.phase != Phase::Pick || self.winner.is_some() || t > 3 {
            return false;
        }
        let from = self.tokens[p][t];
        let Some(to) = dest(from, d) else { return false };
        self.tokens[p][t] = to;
        let mut text = format!("moved {d}");
        if from < 0 {
            text = format!("left the yard · {d}");
        }
        if to == HOME {
            text = format!("got a token home · {d}");
        }
        if let Some(ring) = ring_index(p, to).filter(|&r| !is_safe(r)) {
            let hit = self.others_on(p, ring);
            for &(q, k) in &hit {
                self.tokens[q][k] = -1;
            }
            if let Some(&(q, _)) = hit.first() {
                text = format!("captured {} · {d}", NAMES[q]);
            }
        }
        self.say(p, text);
        self.moves += 1;
        if self.tokens[p].iter().all(|&x| x == HOME) {
            self.winner = Some(p as u8);
            self.phase = Phase::Roll;
            self.die = 0;
        } else if d == 6 {
            self.sixes += 1;
            self.phase = Phase::Roll;
            self.die = 0;
            self.acc = 0;
        } else {
            self.next_turn();
        }
        true
    }

    /// One bot action: roll, or move after a roll.
    pub(super) fn bot_step(&mut self) {
        match self.phase {
            Phase::Roll => self.roll(),
            Phase::Pick => {
                if let Some(t) = self.bot_choice() {
                    self.choose(t);
                }
            }
        }
    }
}
