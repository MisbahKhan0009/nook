//! Kalah rules. Indices 0..=5 are your pits (left to right), 6 your store, 7..=12 the bot's
//! pits, 13 the bot's store. Sowing runs 0 -> 13 and wraps, skipping the opponent's store.
//! Side 0 is you, side 1 is the bot.

pub const PITS: usize = 6;
pub const SEEDS: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Board {
    pub p: [u8; 14],
}

/// What one move did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Played {
    /// The last seed landed in the mover's own store: they move again.
    pub extra: bool,
    /// Seeds moved to the store by a capture (0 if none; includes the capturing seed).
    pub captured: u8,
    /// A side ran out of seeds; the other side's seeds were swept into its store.
    pub over: bool,
    /// Absolute index where the last seed landed.
    pub last: usize,
}

pub fn store(side: usize) -> usize {
    side * 7 + PITS
}

pub fn pit(side: usize, i: usize) -> usize {
    side * 7 + i
}

impl Board {
    pub fn new() -> Board {
        let mut p = [SEEDS; 14];
        p[store(0)] = 0;
        p[store(1)] = 0;
        Board { p }
    }

    pub fn from_slice(v: &[u8]) -> Option<Board> {
        let p: [u8; 14] = v.try_into().ok()?;
        (p.iter().map(|&x| x as u32).sum::<u32>() == 48).then_some(Board { p })
    }

    pub fn seeds_on(&self, side: usize) -> u32 {
        (0..PITS).map(|i| self.p[pit(side, i)] as u32).sum()
    }

    pub fn can_play(&self, side: usize, i: usize) -> bool {
        i < PITS && self.p[pit(side, i)] > 0
    }

    pub fn is_over(&self) -> bool {
        self.seeds_on(0) == 0 || self.seeds_on(1) == 0
    }

    /// Sow pit `i` of `side`. None if the pit is empty or out of range.
    pub fn play(&mut self, side: usize, i: usize) -> Option<Played> {
        if !self.can_play(side, i) {
            return None;
        }
        let start = pit(side, i);
        let skip = store(1 - side);
        let mut n = std::mem::take(&mut self.p[start]);
        let mut pos = start;
        while n > 0 {
            pos = (pos + 1) % 14;
            if pos == skip {
                continue;
            }
            self.p[pos] += 1;
            n -= 1;
        }
        let extra = pos == store(side);
        let mut captured = 0;
        let own = pit(side, 0)..pit(side, PITS);
        if own.contains(&pos) && self.p[pos] == 1 && self.p[12 - pos] > 0 {
            captured = self.p[12 - pos] + 1;
            self.p[store(side)] += captured;
            self.p[12 - pos] = 0;
            self.p[pos] = 0;
        }
        let over = self.is_over();
        if over {
            for s in 0..2 {
                for k in 0..PITS {
                    let a = pit(s, k);
                    self.p[store(s)] += std::mem::take(&mut self.p[a]);
                }
            }
        }
        Some(Played {
            extra: extra && !over,
            captured,
            over,
            last: pos,
        })
    }

    /// Store difference, bot minus you.
    pub fn lead(&self) -> i32 {
        self.p[store(1)] as i32 - self.p[store(0)] as i32
    }
}
