//! Asteroids: a ship that turns, thrusts and fires, rocks that split, a field that wraps.
//! Real-time with fixed 16 ms physics steps fed from `tick(dt)`. Drawn with half-block
//! characters, so the field is 60×40 square pixels in 60×20 character cells.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde::{Deserialize, Serialize};

use crate::game::{Game, GameKey, Level, Meta, Outcome};
use crate::rng::Rng;

#[cfg(test)]
mod tests;
mod view;

/// Field size in pixels (a pixel is half a character cell high).
pub const W: f64 = 60.0;
pub const PH: f64 = 40.0;
const STEP_MS: u32 = 16;
const TURN_STEP: f64 = 0.32;
const THRUST_ACCEL: f64 = 34.0;
const THRUST_HOLD: f64 = 0.16;
const DRAG: f64 = 0.45;
const MAX_SPEED: f64 = 30.0;
const FIRE_COOLDOWN: f64 = 0.22;
const MAX_BULLETS: usize = 4;
const BULLET_SPEED: f64 = 48.0;
const BULLET_LIFE: f64 = 0.95;
const INVULN: f64 = 2.2;
const INTERMISSION: f64 = 1.5;
const EXTRA_LIFE_EVERY: u64 = 5000;
const SHAPE_POINTS: usize = 10;

pub fn meta() -> Meta {
    Meta { id: "asteroids", name: "Asteroids", mode: "solo", new, load }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(Asteroids::fresh(level, seed, 0))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let a: Asteroids = serde_json::from_value(v.clone()).ok()?;
    a.valid().then(|| Box::new(a) as Box<dyn Game>)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ship {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    /// Radians, 0 = pointing up, clockwise.
    angle: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rock {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    /// 3 big, 2 medium, 1 small.
    size: u8,
    angle: f64,
    spin: f64,
    /// Radius multipliers around the outline, so every rock looks different.
    shape: Vec<f64>,
}

impl Rock {
    pub fn radius(&self) -> f64 {
        match self.size {
            3 => 6.0,
            2 => 3.6,
            _ => 2.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bullet {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    life: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Asteroids {
    ship: Ship,
    rocks: Vec<Rock>,
    bullets: Vec<Bullet>,
    lives: u32,
    score: u64,
    best: u64,
    wave: u32,
    /// Seconds: thrust still burning / until the next shot / ship protected / next wave.
    thrust: f64,
    cool: f64,
    invuln: f64,
    inter: f64,
    over: bool,
    level: Level,
    /// Rocks destroyed.
    kills: u32,
    acc: u32,
    rng: Rng,
}

/// Shortest wrapped distance between two coordinates on a ring of length `len`.
fn wrap_delta(a: f64, b: f64, len: f64) -> f64 {
    let d = (a - b).abs() % len;
    d.min(len - d)
}

fn wrap(v: f64, len: f64) -> f64 {
    v.rem_euclid(len)
}

impl Asteroids {
    fn fresh(level: Level, seed: u64, best: u64) -> Asteroids {
        let mut a = Asteroids {
            ship: Ship { x: W / 2.0, y: PH / 2.0, vx: 0.0, vy: 0.0, angle: 0.0 },
            rocks: Vec::new(),
            bullets: Vec::new(),
            lives: match level {
                Level::Easy => 5,
                Level::Normal => 3,
                Level::Hard => 2,
            },
            score: 0,
            best,
            wave: 1,
            thrust: 0.0,
            cool: 0.0,
            invuln: INVULN,
            inter: 0.0,
            over: false,
            level,
            kills: 0,
            acc: 0,
            rng: Rng::new(seed),
        };
        a.spawn_wave();
        a
    }

    fn valid(&self) -> bool {
        let fin = |v: f64| v.is_finite();
        fin(self.ship.x)
            && fin(self.ship.y)
            && fin(self.ship.vx)
            && fin(self.ship.vy)
            && fin(self.ship.angle)
            && self.wave >= 1
            && self.rocks.len() < 100
            && self.bullets.len() <= MAX_BULLETS
            && self.rocks.iter().all(|r| {
                [r.x, r.y, r.vx, r.vy, r.angle, r.spin].into_iter().all(fin)
                    && (1..=3).contains(&r.size)
                    && r.shape.len() == SHAPE_POINTS
                    && r.shape.iter().all(|&s| fin(s) && s > 0.0)
            })
            && self.bullets.iter().all(|b| [b.x, b.y, b.vx, b.vy, b.life].into_iter().all(fin))
            && [self.thrust, self.cool, self.invuln, self.inter].into_iter().all(fin)
    }

    fn mult(&self) -> f64 {
        match self.level {
            Level::Easy => 0.8,
            Level::Normal => 1.0,
            Level::Hard => 1.25,
        }
    }

    fn make_rock(&mut self, x: f64, y: f64, size: u8, speed: f64) -> Rock {
        let dir = self.rng.unit() * std::f64::consts::TAU;
        let speed = speed * (0.6 + 0.8 * self.rng.unit());
        let shape = (0..SHAPE_POINTS).map(|_| 0.72 + 0.5 * self.rng.unit()).collect();
        Rock {
            x,
            y,
            vx: dir.cos() * speed,
            vy: dir.sin() * speed,
            size,
            angle: self.rng.unit() * std::f64::consts::TAU,
            spin: (self.rng.unit() - 0.5) * 1.6,
            shape,
        }
    }

    fn spawn_wave(&mut self) {
        let count = (3 + self.wave as usize).min(10);
        let speed = (4.5 + self.wave as f64 * 1.1).min(14.0) * self.mult();
        self.rocks.clear();
        while self.rocks.len() < count {
            let (x, y) = (self.rng.unit() * W, self.rng.unit() * PH);
            // keep the start area around the ship clear
            if wrap_delta(x, self.ship.x, W).hypot(wrap_delta(y, self.ship.y, PH)) < 14.0 {
                continue;
            }
            let r = self.make_rock(x, y, 3, speed);
            self.rocks.push(r);
        }
    }

    fn heading(&self) -> (f64, f64) {
        (self.ship.angle.sin(), -self.ship.angle.cos())
    }

    fn fire(&mut self) -> bool {
        if self.over || self.cool > 0.0 || self.bullets.len() >= MAX_BULLETS {
            return false;
        }
        let (hx, hy) = self.heading();
        self.bullets.push(Bullet {
            x: wrap(self.ship.x + hx * 3.2, W),
            y: wrap(self.ship.y + hy * 3.2, PH),
            vx: self.ship.vx + hx * BULLET_SPEED,
            vy: self.ship.vy + hy * BULLET_SPEED,
            life: BULLET_LIFE,
        });
        self.cool = FIRE_COOLDOWN;
        true
    }

    /// Split a rock that was hit: score it and replace it with two smaller ones.
    fn destroy_rock(&mut self, i: usize) {
        let rock = self.rocks.remove(i);
        self.kills += 1;
        let before = self.score;
        self.score += match rock.size {
            3 => 20,
            2 => 50,
            _ => 100,
        };
        if self.score / EXTRA_LIFE_EVERY > before / EXTRA_LIFE_EVERY {
            self.lives += 1;
        }
        if rock.size > 1 {
            let speed = (rock.vx.hypot(rock.vy) * 1.25).max(5.0 * self.mult());
            for _ in 0..2 {
                let mut child = self.make_rock(rock.x, rock.y, rock.size - 1, speed);
                // inherit part of the parent's drift so the break feels physical
                child.vx += rock.vx * 0.4;
                child.vy += rock.vy * 0.4;
                self.rocks.push(child);
            }
        }
    }

    fn lose_life(&mut self) {
        self.lives = self.lives.saturating_sub(1);
        self.ship = Ship { x: W / 2.0, y: PH / 2.0, vx: 0.0, vy: 0.0, angle: 0.0 };
        self.invuln = INVULN;
        self.thrust = 0.0;
        if self.lives == 0 {
            self.over = true;
            self.best = self.best.max(self.score);
        }
    }

    fn step(&mut self, dt: f64) {
        if self.over {
            return;
        }
        self.cool = (self.cool - dt).max(0.0);
        self.invuln = (self.invuln - dt).max(0.0);
        if self.thrust > 0.0 {
            self.thrust = (self.thrust - dt).max(0.0);
            let (hx, hy) = self.heading();
            self.ship.vx += hx * THRUST_ACCEL * dt;
            self.ship.vy += hy * THRUST_ACCEL * dt;
        }
        let drag = (1.0 - DRAG * dt).max(0.0);
        let s = &mut self.ship;
        s.vx *= drag;
        s.vy *= drag;
        let speed = s.vx.hypot(s.vy);
        if speed > MAX_SPEED {
            s.vx *= MAX_SPEED / speed;
            s.vy *= MAX_SPEED / speed;
        }
        s.x = wrap(s.x + s.vx * dt, W);
        s.y = wrap(s.y + s.vy * dt, PH);
        for r in &mut self.rocks {
            r.x = wrap(r.x + r.vx * dt, W);
            r.y = wrap(r.y + r.vy * dt, PH);
            r.angle += r.spin * dt;
        }
        for b in &mut self.bullets {
            b.x = wrap(b.x + b.vx * dt, W);
            b.y = wrap(b.y + b.vy * dt, PH);
            b.life -= dt;
        }
        self.bullets.retain(|b| b.life > 0.0);
        self.collide();
        if self.inter > 0.0 {
            self.inter -= dt;
            if self.inter <= 0.0 {
                self.inter = 0.0;
                self.spawn_wave();
            }
        } else if self.rocks.is_empty() {
            self.score += 250 * self.wave as u64;
            self.wave += 1;
            self.inter = INTERMISSION;
        }
        self.best = self.best.max(self.score);
    }

    fn collide(&mut self) {
        let mut b = 0;
        while b < self.bullets.len() {
            let (bx, by) = (self.bullets[b].x, self.bullets[b].y);
            let hit = self.rocks.iter().position(|r| {
                wrap_delta(bx, r.x, W).hypot(wrap_delta(by, r.y, PH)) <= r.radius() + 0.6
            });
            match hit {
                Some(i) => {
                    self.bullets.remove(b);
                    self.destroy_rock(i);
                }
                None => b += 1,
            }
        }
        if self.invuln > 0.0 {
            return;
        }
        let (sx, sy) = (self.ship.x, self.ship.y);
        let rammed = self.rocks.iter().position(|r| {
            wrap_delta(sx, r.x, W).hypot(wrap_delta(sy, r.y, PH)) <= r.radius() * 0.85 + 1.8
        });
        if let Some(i) = rammed {
            self.destroy_rock(i); // the rock breaks too, as in the arcade game
            self.lose_life();
        }
    }

    fn restart(&mut self) {
        let seed = self.rng.next_u64();
        *self = Asteroids::fresh(self.level, seed, self.best);
    }
}

fn short(n: u64) -> String {
    if n >= 1000 { format!("{:.1}k", n as f64 / 1000.0) } else { n.to_string() }
}

impl Game for Asteroids {
    fn key(&mut self, k: GameKey) -> bool {
        if self.over {
            if matches!(k, GameKey::Enter | GameKey::Space) {
                self.restart();
                return true;
            }
            return false;
        }
        match k {
            GameKey::Left | GameKey::Char('a') => {
                self.ship.angle = (self.ship.angle - TURN_STEP).rem_euclid(std::f64::consts::TAU);
                true
            }
            GameKey::Right | GameKey::Char('d') => {
                self.ship.angle = (self.ship.angle + TURN_STEP).rem_euclid(std::f64::consts::TAU);
                true
            }
            GameKey::Up | GameKey::Char('w') => {
                self.thrust = THRUST_HOLD;
                true
            }
            GameKey::Space => self.fire(),
            _ => false,
        }
    }

    fn tick(&mut self, dt_ms: u32) -> bool {
        if self.over {
            return false;
        }
        self.acc = self.acc.saturating_add(dt_ms.min(2000));
        let mut changed = false;
        while self.acc >= STEP_MS && !self.over {
            self.acc -= STEP_MS;
            self.step(STEP_MS as f64 / 1000.0);
            changed = true;
        }
        changed
    }

    fn draw(&self, buf: &mut Buffer, area: Rect) {
        view::draw(self, buf, area);
    }

    fn status(&self) -> String {
        if self.best == 0 { "–".to_string() } else { format!("best {}", short(self.best)) }
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        vec![("←→", "turn"), ("↑", "thrust"), ("space", "fire"), ("enter", "restart when dead")]
    }

    fn save(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }

    fn level(&self) -> Level {
        self.level
    }

    /// Rock speed changes from the next wave; lives only in the next game.
    fn set_level(&mut self, l: Level) {
        self.level = l;
    }

    fn outcome(&self) -> Option<Outcome> {
        self.over.then_some(Outcome::Score(self.score))
    }

    fn realtime(&self) -> bool {
        true
    }

    fn moves(&self) -> u32 {
        self.kills
    }

    fn facts(&self) -> Vec<(String, String)> {
        vec![
            ("score".to_string(), self.score.to_string()),
            ("wave".to_string(), self.wave.to_string()),
            ("lives".to_string(), self.lives.to_string()),
            ("rocks".to_string(), self.rocks.len().to_string()),
        ]
    }
}
