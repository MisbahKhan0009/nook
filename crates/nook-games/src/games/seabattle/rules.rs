//! Sea Battle rules: the 10x10 board, the standard fleet, placement and shooting.

use serde::{Deserialize, Serialize};

use crate::rng::Rng;

pub(crate) const N: usize = 10;

/// The standard fleet: (length, name).
pub(crate) const FLEET: [(usize, &str); 5] = [
    (5, "carrier"),
    (4, "battleship"),
    (3, "cruiser"),
    (3, "submarine"),
    (2, "destroyer"),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Ship {
    pub len: usize,
    /// Top-left cell.
    pub x: usize,
    pub y: usize,
    pub horiz: bool,
}

impl Ship {
    pub(crate) fn cells(&self) -> Vec<(usize, usize)> {
        (0..self.len)
            .map(|i| if self.horiz { (self.x + i, self.y) } else { (self.x, self.y + i) })
            .collect()
    }

    fn inside(&self) -> bool {
        self.len > 0
            && if self.horiz { self.x + self.len <= N && self.y < N } else { self.y + self.len <= N && self.x < N }
    }
}

/// Result of a shot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shot {
    Miss,
    Hit,
    /// Index of the ship that just sank.
    Sunk(usize),
}

/// One side's board: its ships and the shots it has received (0 none, 1 miss, 2 hit).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Fleet {
    pub ships: Vec<Ship>,
    pub shots: Vec<u8>,
}

impl Fleet {
    pub(crate) fn empty() -> Fleet {
        Fleet { ships: Vec::new(), shots: vec![0; N * N] }
    }

    pub(crate) fn random(rng: &mut Rng) -> Fleet {
        let mut f = Fleet::empty();
        f.fill_random(rng);
        f
    }

    /// Place every missing ship of the fleet at random.
    pub(crate) fn fill_random(&mut self, rng: &mut Rng) {
        while self.ships.len() < FLEET.len() {
            let len = FLEET[self.ships.len()].0;
            loop {
                let horiz = rng.chance(0.5);
                let (mx, my) = if horiz { (N - len + 1, N) } else { (N, N - len + 1) };
                let s = Ship {
                    len,
                    x: rng.range(0, mx as i64) as usize,
                    y: rng.range(0, my as i64) as usize,
                    horiz,
                };
                if self.can_place(&s) {
                    self.ships.push(s);
                    break;
                }
            }
        }
    }

    pub(crate) fn ship_at(&self, x: usize, y: usize) -> Option<usize> {
        self.ships.iter().position(|s| s.cells().contains(&(x, y)))
    }

    /// Inside the board and not overlapping a ship already placed.
    pub(crate) fn can_place(&self, s: &Ship) -> bool {
        s.inside() && s.cells().iter().all(|&(x, y)| self.ship_at(x, y).is_none())
    }

    pub(crate) fn shot_at(&self, x: usize, y: usize) -> u8 {
        self.shots[y * N + x]
    }

    pub(crate) fn sunk(&self, idx: usize) -> bool {
        self.ships[idx].cells().iter().all(|&(x, y)| self.shot_at(x, y) == 2)
    }

    pub(crate) fn all_sunk(&self) -> bool {
        !self.ships.is_empty() && (0..self.ships.len()).all(|i| self.sunk(i))
    }

    pub(crate) fn afloat(&self) -> usize {
        (0..self.ships.len()).filter(|&i| !self.sunk(i)).count()
    }

    /// Fire at a cell. `None` if it was already shot (or off the board).
    pub(crate) fn fire(&mut self, x: usize, y: usize) -> Option<Shot> {
        if x >= N || y >= N || self.shot_at(x, y) != 0 {
            return None;
        }
        match self.ship_at(x, y) {
            Some(i) => {
                self.shots[y * N + x] = 2;
                Some(if self.sunk(i) { Shot::Sunk(i) } else { Shot::Hit })
            }
            None => {
                self.shots[y * N + x] = 1;
                Some(Shot::Miss)
            }
        }
    }

    pub(crate) fn valid(&self) -> bool {
        let mut seen = [false; N * N];
        self.shots.len() == N * N
            && self.shots.iter().all(|&s| s <= 2)
            && self.ships.len() <= FLEET.len()
            && self.ships.iter().enumerate().all(|(i, s)| {
                s.len == FLEET[i].0
                    && s.inside()
                    && s.cells().iter().all(|&(x, y)| !std::mem::replace(&mut seen[y * N + x], true))
            })
    }
}
