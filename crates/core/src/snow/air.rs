//! What is in the air: flakes near and far, lumps that fall, and clouds of powder.

use super::bank::Ledge;
use super::*;

/// Of the flakes that are neither far away nor before one's eyes: these are the ones that land on windows.
const PLANE: std::ops::Range<f32> = 0.22..0.86;
/// Closer than that they are out of focus, large and faint.
const CLOSE: f32 = 0.94;
const MOST_PUFFS: usize = 70;

#[derive(Clone, Copy, Debug, Default)]
pub struct Flake {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    /// 0 = far away, 1 = before one's eyes: larger, faster, and out of focus.
    pub near: f32,
    /// How fast it goes, all told.
    pub run: (f32, f32),
    /// How far it has turned, and one number that is only its own, 0..1.
    pub turn: f32,
    pub own: f32,
    /// Torn from something: it falls like a stone, and only once.
    pub loose: bool,
    /// What the pointer, or a blow, has added to the wind.
    pub(super) vx: f32,
    pub(super) vy: f32,
    /// How far back it lands: 0 at the back, 1 at the front.
    pub(super) z: f32,
    /// What it adds to what lies there. Only for those that are loose.
    pub(super) snow: f32,
    pub(super) lands: bool,
    pub(super) room: usize,
}

/// A cloud of powder.
#[derive(Clone, Copy, Debug)]
pub struct Puff {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    /// How much of it there is: 1 is as thick as it gets.
    pub thick: f32,
    /// Seconds, and how many it lasts.
    pub age: f32,
    pub life: f32,
    pub own: f32,
    vx: f32,
    vy: f32,
}

/// Air that turns on itself, at a point and a moment. It comes from nowhere and goes nowhere: what drifts in it never heaps up.
fn flow(x: f32, y: f32, t: f32) -> (f32, f32) {
    const WAVES: [(f32, f32, f32, f32, f32); 4] = [
        (0.0031, 0.0017, 0.31, 0.0, 24.0),
        (-0.0049, 0.0043, -0.23, 1.7, 17.0),
        (0.0021, -0.0083, 0.47, 4.0, 12.0),
        (0.0127, 0.0092, 0.90, 2.3, 7.0),
    ];
    WAVES.iter().fold((0.0, 0.0), |(u, v), (kx, ky, w, p, fast)| {
        let k = kx.hypot(*ky);
        let c = (kx * x + ky * y + w * t + p).cos() * fast;
        (u + c * ky / k, v - c * kx / k)
    })
}

impl World {
    /// How many of them there are when it has snowed for a while.
    fn wanted(&self) -> f32 {
        let u = self.weather.unit;
        let area: f32 = self.rooms.iter().map(|r| r.w * r.h).sum();
        (area / (1920.0 * 1080.0 * u * u) * 1000.0 * self.weather.amount).min(MOST_FLAKES as f32 * 0.7)
    }

    pub(super) fn spawn(&mut self) {
        if self.melting || self.rooms.is_empty() {
            return;
        }
        let there = self.flakes.iter().filter(|f| !f.loose).count() as f32;
        // As many come as leave, once the first ones have reached the ground.
        self.due += if there < self.wanted() { self.wanted() / 10.0 * STEP } else { 0.0 };
        while self.due >= 1.0 {
            self.due -= 1.0;
            let all: f32 = self.rooms.iter().map(|r| r.w).sum();
            let mut at = self.dice() * all;
            let room = self.rooms.iter().position(|r| {
                at -= r.w;
                at < 0.0
            });
            let room = room.unwrap_or(0);
            let r = self.rooms[room];
            let near = self.dice().powf(1.7);
            // Upwind of where they will be seen.
            let drift = -self.weather.wind * 0.8 * r.h;
            let x = r.x + self.between(-0.05, 1.05) * r.w + drift * self.dice();
            let u = self.weather.unit * self.weather.size;
            let size = if near > CLOSE { self.between(4.0, 8.0) } else { 0.55 + 2.7 * near * near + 0.5 * self.dice() } * u;
            let lands = PLANE.contains(&near) && self.dice() < 0.8;
            let (z, turn, own) = (self.dice(), self.dice() * std::f32::consts::TAU, self.dice());
            let y = r.y - size * 3.0;
            self.flakes.push(Flake { x, y, r: size, near, turn, own, z, lands, room, ..Default::default() });
        }
    }

    /// The wind of the moment, for something as near as that.
    fn wind(&self) -> f32 {
        let t = self.time;
        self.weather.wind * (150.0 + 70.0 * (t * 0.23).sin() + 50.0 * (t * 0.71 + 1.0).sin()) + 12.0 * (t * 0.13).sin()
    }

    /// `step`: seconds. Half as often as the rest is plenty.
    pub(super) fn fall(&mut self, step: f32) {
        let Weather { size, wind, unit: u, .. } = self.weather;
        let (t, gust) = (self.time, self.wind());
        let rough = 0.7 + 1.3 * wind.abs();
        let (h, reach) = (self.hand, 130.0 * u);
        let stirs = h.seen && h.vx.hypot(h.vy) > 60.0 * u;
        let (calm, thick) = ((-2.0 * step).exp(), (-0.5 * step).exp());
        let mut i = 0;
        while i < self.flakes.len() {
            let f = &mut self.flakes[i];
            let before = f.y;
            if f.loose {
                f.vy = (f.vy + GRAVITY * 0.55 * u * step).min(900.0 * u);
                f.vx *= thick;
                f.run = (f.vx, f.vy);
                f.turn += f.vx * 0.02 * step;
            } else {
                let away = (f.x - h.x).hypot(f.y - h.y);
                if stirs && away < reach {
                    let k = (1.0 - away / reach) * 6.0 * step;
                    f.vx += (h.vx * 0.5 - f.vx) * k;
                    f.vy += (h.vy * 0.5 - f.vy) * k;
                }
                f.vx *= calm;
                f.vy *= calm;
                let far = 0.4 + 0.9 * f.near;
                let (a, b) = flow(f.x / u + f.near * 900.0, f.y / u, t);
                let fast = (40.0 + 150.0 * f.near * f.near.sqrt()) * (0.6 + 0.4 * size);
                f.run = ((gust * far + a * rough * far) * u + f.vx, (fast + b * rough * far) * u + f.vy);
                f.turn += (0.5 + 1.6 * f.own) * step;
            }
            f.x += f.run.0 * step;
            f.y += f.run.1 * step;
            let now = *f;
            // Only what is as far as the windows meets the ground: the rest is before or behind it.
            let on = |l: &&mut Ledge| {
                (now.loose || now.lands || l.ground && now.near < CLOSE)
                    && l.at(now.x).is_some_and(|c| {
                        let top = l.skin(c, now.z);
                        (l.most[c] > 0.0 || l.ground) && before <= top + 1.0 && now.y > top
                    })
            };
            if let Some(l) = self.ledges.iter_mut().find(on) {
                if now.loose {
                    l.drop(now.x, now.z, 13.0 * u, now.snow);
                } else {
                    l.land(now.x, now.z, now.r);
                }
                self.flakes.swap_remove(i);
                continue;
            }
            let out = match self.rooms.get(now.room) {
                Some(r) if !now.loose => now.y > r.bottom() + 4.0 * now.r || now.x < r.x - 1.1 * r.h || now.x > r.right() + 1.1 * r.h,
                _ => !self.rooms.iter().any(|r| now.y < r.bottom() + 40.0 && now.x > r.x - 200.0 && now.x < r.right() + 200.0),
            };
            if out {
                self.flakes.swap_remove(i);
            } else {
                i += 1;
            }
        }
    }

    pub(super) fn lump(&mut self, (x, y, z): (f32, f32, f32), vx: f32, r: f32, snow: f32) {
        if self.flakes.len() < MOST_FLAKES {
            let (vy, turn, own) = (self.between(-30.0, 60.0), self.dice() * 6.0, self.dice());
            self.flakes.push(Flake { x, y, r, near: 0.5, vx, vy, z, snow, turn, own, lands: true, loose: true, ..Default::default() });
        }
    }

    pub(super) fn cloud(&mut self, x: f32, y: f32, r: f32, thick: f32, (vx, vy): (f32, f32)) {
        if self.puffs.len() < MOST_PUFFS {
            let (life, own) = (self.between(0.9, 1.9), self.dice());
            self.puffs.push(Puff { x, y, r, thick: thick.min(1.0), age: 0.0, life, own, vx, vy });
        }
    }

    pub(super) fn blow(&mut self) {
        let u = self.weather.unit;
        let gust = self.wind() * u;
        for p in &mut self.puffs {
            p.age += STEP;
            // It is hardly heavier than air: it slows down at once, then goes with it, and spreads.
            let slow = 1.0 - (-3.2 * STEP).exp();
            p.vx += (gust * 0.5 - p.vx) * slow;
            p.vy += (14.0 * u - p.vy) * slow;
            p.x += p.vx * STEP;
            p.y += p.vy * STEP;
            p.r += (26.0 * u + p.r * 0.5) * STEP * (1.0 - p.age / p.life).max(0.0);
        }
        self.puffs.retain(|p| p.age < p.life);
        // A strong wind takes powder from the crests.
        let strong = (self.weather.wind.abs() - 0.35).max(0.0);
        if strong <= 0.0 || self.ledges.is_empty() || self.dice() > strong * 7.0 * STEP * self.ledges.len() as f32 {
            return;
        }
        let i = (self.dice() * self.ledges.len() as f32) as usize % self.ledges.len();
        let (k, r) = (self.dice(), self.between(12.0, 26.0));
        let l = &mut self.ledges[i];
        let c = ((k * l.columns() as f32) as usize).min(l.columns() - 1);
        if l.depth[c] > 7.0 * u {
            let (x, y) = (l.x + (c as f32 + 0.5) * l.step(), l.crest(c));
            l.take(x, 0.4, 14.0 * u, 0.06, 0.0);
            self.cloud(x, y - 0.3 * r * u, r * u, 0.35, (gust * 1.4, -30.0 * u));
        }
    }
}
