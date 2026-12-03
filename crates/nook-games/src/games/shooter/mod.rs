//! Space shooter: the ship moves along the bottom, enemy formations swing across the field,
//! peel off to dive at the ship and shoot back. Real-time: physics runs in fixed 16 ms steps
//! fed from `tick(dt)`, so results do not depend on the frame rate.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use serde::{Deserialize, Serialize};

use crate::game::{Game, GameKey, Level, Meta, Outcome};
use crate::rng::Rng;

mod patterns;
#[cfg(test)]
mod tests;
mod view;

/// Field size in cells (one character per column, one row per line).
pub const W: f64 = 50.0;
pub const H: f64 = 18.0;
const STEP_MS: u32 = 16;
const SHIP_Y: f64 = H - 1.0;
const MOVE_STEP: f64 = 2.0;
const FIRE_COOLDOWN: f64 = 0.26;
const MAX_PLAYER_BULLETS: usize = 4;
const BULLET_SPEED: f64 = 28.0;
const ENEMY_BULLET_SPEED: f64 = 9.0;
const INVULN: f64 = 1.8;
const INTERMISSION: f64 = 1.2;

pub fn meta() -> Meta {
    Meta { id: "shooter", name: "Space shooter", mode: "solo", new, load }
}

fn new(level: Level, seed: u64) -> Box<dyn Game> {
    Box::new(Shooter::fresh(level, seed, 0))
}

fn load(v: &serde_json::Value) -> Option<Box<dyn Game>> {
    let s: Shooter = serde_json::from_value(v.clone()).ok()?;
    s.valid().then(|| Box::new(s) as Box<dyn Game>)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Dive {
    x0: f64,
    y0: f64,
    vx: f64,
    vy: f64,
    t: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Enemy {
    /// Slot in the formation.
    hx: f64,
    hy: f64,
    kind: u8,
    hp: u8,
    dive: Option<Dive>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Formation {
    fx: f64,
    /// Starts above the field and glides in; the rows below the top are `1 + fy + hy`.
    fy: f64,
    dir: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Shooter {
    ship_x: f64,
    lives: u32,
    score: u64,
    best: u64,
    wave: u32,
    enemies: Vec<Enemy>,
    form: Formation,
    bullets: Vec<(f64, f64)>,
    shots: Vec<(f64, f64)>,
    /// Seconds until the ship may fire again / is vulnerable again / the next wave appears.
    cool: f64,
    invuln: f64,
    inter: f64,
    /// Milliseconds towards the next enemy dive / the next enemy shot (and its target).
    dive_acc: f64,
    shot_acc: f64,
    next_shot: f64,
    over: bool,
    level: Level,
    kills: u32,
    /// Leftover milliseconds below one physics step.
    acc: u32,
    rng: Rng,
}

impl Shooter {
    fn fresh(level: Level, seed: u64, best: u64) -> Shooter {
        let mut s = Shooter {
            ship_x: W / 2.0,
            lives: match level {
                Level::Easy => 5,
                Level::Normal => 3,
                Level::Hard => 2,
            },
            score: 0,
            best,
            wave: 1,
            enemies: Vec::new(),
            form: Formation { fx: 0.0, fy: 0.0, dir: 1.0 },
            bullets: Vec::new(),
            shots: Vec::new(),
            cool: 0.0,
            invuln: 0.0,
            inter: 0.0,
            dive_acc: 0.0,
            shot_acc: 0.0,
            next_shot: 1200.0,
            over: false,
            level,
            kills: 0,
            acc: 0,
            rng: Rng::new(seed),
        };
        s.spawn_wave();
        s
    }

    fn valid(&self) -> bool {
        let fin = |v: f64| v.is_finite();
        let pts_ok = |v: &Vec<(f64, f64)>| v.len() < 200 && v.iter().all(|p| fin(p.0) && fin(p.1));
        fin(self.ship_x)
            && fin(self.form.fx)
            && fin(self.form.fy)
            && self.wave >= 1
            && self.enemies.len() < 200
            && self.enemies.iter().all(|e| fin(e.hx) && fin(e.hy) && e.kind <= 2 && e.hp <= 3)
            && self.enemies.iter().all(|e| {
                e.dive.as_ref().is_none_or(|d| [d.x0, d.y0, d.vx, d.vy, d.t].into_iter().all(fin))
            })
            && pts_ok(&self.bullets)
            && pts_ok(&self.shots)
            && [self.cool, self.invuln, self.inter, self.dive_acc, self.shot_acc, self.next_shot]
                .into_iter()
                .all(fin)
            && self.next_shot > 0.0
    }

    /// Difficulty multiplier from the level (speed of swing, dives and enemy fire).
    fn mult(&self) -> f64 {
        match self.level {
            Level::Easy => 0.8,
            Level::Normal => 1.0,
            Level::Hard => 1.3,
        }
    }

    fn spawn_wave(&mut self) {
        let slots = patterns::formation(self.wave);
        let depth = slots.iter().map(|s| s.1).fold(0.0, f64::max);
        self.enemies = slots
            .into_iter()
            .map(|(hx, hy, kind)| Enemy { hx, hy, kind, hp: patterns::hp(kind), dive: None })
            .collect();
        self.form = Formation { fx: 0.0, fy: -(depth + 2.0), dir: 1.0 };
        self.shots.clear();
        self.dive_acc = 0.0;
    }

    fn entering(&self) -> bool {
        self.form.fy < 0.0
    }

    /// World position of an enemy.
    pub fn pos(&self, e: &Enemy) -> (f64, f64) {
        match &e.dive {
            Some(d) => {
                let x = d.x0 + d.vx * d.t + 2.5 * (d.t * 4.0).sin();
                (x.clamp(1.5, W - 2.5), d.y0 + d.vy * d.t)
            }
            None => (W / 2.0 + self.form.fx + e.hx, 1.0 + self.form.fy + e.hy),
        }
    }

    fn lose_life(&mut self) {
        if self.invuln > 0.0 || self.over {
            return;
        }
        self.lives = self.lives.saturating_sub(1);
        self.invuln = INVULN;
        self.shots.clear();
        if self.lives == 0 {
            self.over = true;
            self.best = self.best.max(self.score);
        }
    }

    fn fire(&mut self) -> bool {
        if self.over || self.cool > 0.0 || self.bullets.len() >= MAX_PLAYER_BULLETS {
            return false;
        }
        self.bullets.push((self.ship_x, SHIP_Y - 1.0));
        self.cool = FIRE_COOLDOWN;
        true
    }

    fn step(&mut self, dt: f64) {
        if self.over {
            return;
        }
        self.cool = (self.cool - dt).max(0.0);
        self.invuln = (self.invuln - dt).max(0.0);
        for b in &mut self.bullets {
            b.1 -= BULLET_SPEED * dt;
        }
        self.bullets.retain(|b| b.1 > -1.0);
        for b in &mut self.shots {
            b.1 += ENEMY_BULLET_SPEED * (0.8 + 0.1 * self.wave.min(6) as f64) * dt;
        }
        self.shots.retain(|b| b.1 < H);
        if self.inter > 0.0 {
            self.inter -= dt;
            if self.inter <= 0.0 {
                self.inter = 0.0;
                self.spawn_wave();
            }
        } else if self.enemies.is_empty() {
            self.score += 100 * self.wave as u64;
            self.wave += 1;
            self.inter = INTERMISSION;
        } else {
            self.move_formation(dt);
            self.move_dives(dt);
            self.enemy_fire(dt);
        }
        self.collide();
        self.best = self.best.max(self.score);
    }

    fn move_formation(&mut self, dt: f64) {
        if self.entering() {
            self.form.fy = (self.form.fy + 9.0 * dt).min(0.0);
            return;
        }
        let speed = (5.0 + self.wave as f64 * 0.7).min(16.0) * self.mult();
        self.form.fx += self.form.dir * speed * dt;
        let xs: Vec<f64> =
            self.enemies.iter().filter(|e| e.dive.is_none()).map(|e| W / 2.0 + self.form.fx + e.hx).collect();
        let lo = xs.iter().copied().fold(f64::MAX, f64::min);
        let hi = xs.iter().copied().fold(f64::MIN, f64::max);
        if !xs.is_empty() && ((hi > W - 2.5 && self.form.dir > 0.0) || (lo < 2.5 && self.form.dir < 0.0)) {
            self.form.dir = -self.form.dir;
            self.form.fy += 1.0;
        }
        let lowest = self
            .enemies
            .iter()
            .filter(|e| e.dive.is_none())
            .map(|e| 1.0 + self.form.fy + e.hy)
            .fold(f64::MIN, f64::max);
        if lowest >= SHIP_Y - 1.0 {
            self.form.fy -= 5.0; // they reached the ship line: it costs a life, then they back off
            self.lose_life();
        }
    }

    fn move_dives(&mut self, dt: f64) {
        self.dive_acc += dt * 1000.0;
        let interval = (3200.0 - self.wave as f64 * 180.0).max(900.0) / self.mult();
        if self.dive_acc >= interval {
            self.dive_acc = 0.0;
            let idle: Vec<usize> = (0..self.enemies.len()).filter(|&i| self.enemies[i].dive.is_none()).collect();
            if !idle.is_empty() {
                let i = idle[self.rng.range(0, idle.len() as i64) as usize];
                let (x, y) = self.pos(&self.enemies[i]);
                let vy = (7.0 + self.wave as f64 * 0.4).min(12.0) * self.mult();
                let vx = ((self.ship_x - x) / ((H - y).max(1.0) / vy)).clamp(-14.0, 14.0);
                self.enemies[i].dive = Some(Dive { x0: x, y0: y, vx, vy, t: 0.0 });
            }
        }
        for e in &mut self.enemies {
            if let Some(d) = &mut e.dive {
                d.t += dt;
                if d.y0 + d.vy * d.t > H + 1.0 {
                    e.dive = None; // flew past: back to its slot in the formation
                }
            }
        }
    }

    fn enemy_fire(&mut self, dt: f64) {
        self.shot_acc += dt * 1000.0;
        while self.shot_acc >= self.next_shot {
            self.shot_acc -= self.next_shot;
            let interval = (1500.0 - self.wave as f64 * 80.0).max(350.0) / self.mult();
            self.next_shot = (interval * (0.5 + self.rng.unit())).max(175.0);
            if self.enemies.is_empty() {
                break;
            }
            let i = self.rng.range(0, self.enemies.len() as i64) as usize;
            let (x, y) = self.pos(&self.enemies[i]);
            if y >= 0.0 && y < SHIP_Y - 2.0 && self.shots.len() < 60 {
                self.shots.push((x, y + 1.0));
            }
        }
    }

    fn collide(&mut self) {
        // player bullets against enemies
        let mut b = 0;
        while b < self.bullets.len() {
            let (bx, by) = self.bullets[b];
            let hit = (0..self.enemies.len()).find(|&i| {
                let (ex, ey) = self.pos(&self.enemies[i]);
                (bx - ex).abs() <= 1.6 && (by - ey).abs() <= 0.8
            });
            match hit {
                Some(i) => {
                    self.bullets.remove(b);
                    let e = &mut self.enemies[i];
                    e.hp = e.hp.saturating_sub(1);
                    if e.hp == 0 {
                        let pts = patterns::points(e.kind) * if e.dive.is_some() { 2 } else { 1 };
                        self.enemies.remove(i);
                        self.score += pts;
                        self.kills += 1;
                    }
                }
                None => b += 1,
            }
        }
        if self.invuln > 0.0 {
            return;
        }
        let shot = self.shots.iter().any(|s| (s.0 - self.ship_x).abs() <= 1.4 && (s.1 - SHIP_Y).abs() <= 0.8);
        let rammed = self.enemies.iter().any(|e| {
            let (ex, ey) = self.pos(e);
            (ex - self.ship_x).abs() <= 2.2 && (ey - SHIP_Y).abs() <= 0.9
        });
        if shot || rammed {
            self.lose_life();
        }
    }

    fn restart(&mut self) {
        let seed = self.rng.next_u64();
        *self = Shooter::fresh(self.level, seed, self.best);
    }
}

fn short(n: u64) -> String {
    if n >= 1000 { format!("{:.1}k", n as f64 / 1000.0) } else { n.to_string() }
}

impl Game for Shooter {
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
                let x = (self.ship_x - MOVE_STEP).max(2.0);
                std::mem::replace(&mut self.ship_x, x) != x
            }
            GameKey::Right | GameKey::Char('d') => {
                let x = (self.ship_x + MOVE_STEP).min(W - 3.0);
                std::mem::replace(&mut self.ship_x, x) != x
            }
            GameKey::Space | GameKey::Up | GameKey::Char('w') => self.fire(),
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
        vec![("←→", "move"), ("space", "fire"), ("enter", "restart when dead")]
    }

    fn save(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }

    fn level(&self) -> Level {
        self.level
    }

    /// Changes enemy speed and fire rate straight away; lives only change in the next game.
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
            ("enemies".to_string(), self.enemies.len().to_string()),
        ]
    }
}
