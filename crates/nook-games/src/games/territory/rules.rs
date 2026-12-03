//! Territory rules: movement, trails, capturing a loop (flood fill) and dying.

use super::{Dir, Territory};
use crate::game::Outcome;

impl Territory {
    /// One step for everybody: you first, then the bots (each steers, then moves).
    pub(crate) fn step(&mut self) {
        if self.result.is_some() {
            return;
        }
        if !self.queue.is_empty() {
            let d = self.queue.remove(0);
            if d != self.pl[0].dir.opposite() {
                self.pl[0].dir = d;
            }
        }
        let mut rng = self.rng.clone();
        for i in 1..self.pl.len() {
            if self.pl[i].alive {
                super::bot::steer(self, i, &mut rng);
            }
        }
        self.rng = rng;
        for i in 0..self.pl.len() {
            if self.pl[i].alive {
                self.advance(i);
            }
        }
        self.moves += 1;
        self.check_end();
    }

    /// Move player `i` one cell in its direction and apply what it touches.
    pub(crate) fn advance(&mut self, i: usize) {
        let (dx, dy) = self.pl[i].dir.delta();
        let (nx, ny) = (self.pl[i].x + dx, self.pl[i].y + dy);
        if !self.inside(nx, ny) {
            self.kill(i);
            return;
        }
        let at = self.idx(nx, ny);
        let t = self.trail[at];
        if t != 0 {
            let victim = t as usize - 1;
            self.kill(victim);
            if victim == i {
                return;
            }
            if i == 0 {
                self.kills += 1;
            }
        }
        self.pl[i].x = nx;
        self.pl[i].y = ny;
        let me = i as u8 + 1;
        if self.owner[at] == me {
            if self.pl[i].out {
                self.capture(i);
            }
        } else {
            self.trail[at] = me;
            self.pl[i].out = true;
        }
    }

    /// Close the loop of player `i`: the trail becomes territory, and so does every cell the
    /// trail and the old territory enclose (anything not reachable from the map edge).
    pub(crate) fn capture(&mut self, i: usize) {
        let me = i as u8 + 1;
        for k in 0..self.trail.len() {
            if self.trail[k] == me {
                self.trail[k] = 0;
                self.owner[k] = me;
            }
        }
        let (w, h) = (self.w, self.h);
        let mut outside = vec![false; self.owner.len()];
        let mut stack: Vec<(i32, i32)> = Vec::new();
        for x in 0..w {
            stack.push((x, 0));
            stack.push((x, h - 1));
        }
        for y in 0..h {
            stack.push((0, y));
            stack.push((w - 1, y));
        }
        while let Some((x, y)) = stack.pop() {
            let at = self.idx(x, y);
            if outside[at] || self.owner[at] == me {
                continue;
            }
            outside[at] = true;
            for d in Dir::ALL {
                let (nx, ny) = (x + d.delta().0, y + d.delta().1);
                if self.inside(nx, ny) && !outside[self.idx(nx, ny)] {
                    stack.push((nx, ny));
                }
            }
        }
        for k in 0..self.owner.len() {
            if !outside[k] {
                self.owner[k] = me;
            }
        }
        let p = &mut self.pl[i];
        p.out = false;
        p.legs = 0;
        p.leg = 0;
    }

    /// Player `i` is out: its trail disappears and its territory goes back to nobody.
    pub(crate) fn kill(&mut self, i: usize) {
        if !self.pl[i].alive {
            return;
        }
        let me = i as u8 + 1;
        for k in 0..self.owner.len() {
            if self.trail[k] == me {
                self.trail[k] = 0;
            }
            if self.owner[k] == me {
                self.owner[k] = 0;
            }
        }
        let p = &mut self.pl[i];
        p.alive = false;
        p.out = false;
    }

    pub(crate) fn check_end(&mut self) {
        self.best = self.best.max(self.share(0));
        if !self.pl[0].alive {
            self.result = Some(Outcome::Lost);
        } else if self.share(0) >= self.target() || self.pl.iter().skip(1).all(|p| !p.alive) {
            self.result = Some(Outcome::Won);
            self.wins += 1;
        }
    }
}
