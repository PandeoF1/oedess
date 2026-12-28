//! Snow: what falls, what settles, and what one makes of it.
//!
//! There is one world for the whole desktop, in pixels, so that a ball thrown on one monitor lands on the next. Snow settles on
//! shelves: the foot of each monitor, the top of windows, the dock. It lies there in columns, slides when a slope is too steep,
//! and falls when its shelf goes. Balls gather what they roll over; one big ball put on another makes a snowman.
//!
//! Everything moves in steps of the same length, whatever the pace of the screen: the same throw always goes as far.

use crate::geom::Rect;
use crate::motion::Spring;

/// Width of a column of settled snow. This and all that follows is for a scale of 1: see `Weather::unit`.
const COLUMN: f32 = 6.0;
const STEP: f32 = 1.0 / 120.0;
const GRAVITY: f32 = 2400.0;
/// Of the columns, once enough has fallen, at the foot of the screen and on a window.
const DEEP: f32 = 92.0;
const TOP: f32 = 40.0;
/// Two columns further apart than this slide.
const SLOPE: f32 = 0.85 * COLUMN;
/// How much larger a ball gets than the snow it takes: nobody has the patience of a real one.
const GROWTH: f32 = 2.4;
const SMALLEST: f32 = 9.0;
const LARGEST: f32 = 84.0;
/// What it takes to hold a head, and to be one.
const BASE: f32 = 24.0;
const HEAD: f32 = 15.0;
/// Balls smaller than this burst when they hit something faster than `BURST`.
const SOLID: f32 = 30.0;
const BURST: f32 = 1350.0;
/// A thing in hand goes through a shelf once the hand is this far below it.
const PULL: f32 = 70.0;
const FASTEST: f32 = 4200.0;
const MOST_BALLS: usize = 40;
const MOST_FLAKES: usize = 1600;

/// What it is like outside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weather {
    pub amount: f32,
    pub size: f32,
    pub wind: f32,
    /// 0..=1. At 0 nothing settles.
    pub depth: f32,
    /// Pixels in what is one at a scale of 1.
    pub unit: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Flake {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    /// 0 = far away, 1 = close: larger, faster, brighter.
    pub near: f32,
    vx: f32,
    vy: f32,
    phase: f32,
    /// It lands on windows rather than passing in front of them.
    lands: bool,
    /// Torn from something: it falls like a stone, and only once.
    pub loose: bool,
    room: usize,
}

/// Something flat to settle on.
#[derive(Clone, Debug, PartialEq)]
pub struct Shelf {
    pub id: isize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    /// The foot of a monitor: nothing goes through it.
    pub ground: bool,
    /// Where it gets less deep: from, to, and how much of what it could be. 0 where something hides it.
    pub low: Vec<(f32, f32, f32)>,
}

/// The same with snow on.
#[derive(Clone, Debug)]
pub struct Ledge {
    pub id: isize,
    pub x: f32,
    pub y: f32,
    pub ground: bool,
    /// How deep it is, column by column.
    pub depth: Vec<f32>,
    most: Vec<f32>,
    /// Nothing is behind it that somebody may want to click.
    free: Vec<bool>,
    column: f32,
    vx: f32,
    vy: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Ball {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub r: f32,
    /// How far it has turned.
    pub angle: f32,
    vx: f32,
    vy: f32,
    spin: f32,
    on: Option<isize>,
    /// For how long it will not hold a head, or be one: it has just been part of a snowman.
    dazed: f32,
}

#[derive(Clone, Debug)]
pub struct Man {
    pub id: u32,
    /// Its foot.
    pub x: f32,
    pub y: f32,
    /// From the base to the head.
    pub r: Vec<f32>,
    /// Away from upright, in radians.
    lean: Spring,
    /// Seconds.
    pub age: f32,
    /// 1 when it has just been hit, then less and less.
    pub ouch: f32,
    /// Until it finds its hat again.
    bare: f32,
    vx: f32,
    vy: f32,
    on: Option<isize>,
}

#[derive(Clone, Copy, Debug)]
pub struct Hat {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub age: f32,
    vx: f32,
    vy: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Grip {
    Nothing,
    Ball(u32),
    /// Where it was taken, from its foot.
    Man(u32, f32, f32),
}

#[derive(Clone, Copy, Debug)]
struct Hand {
    x: f32,
    y: f32,
    to: (f32, f32),
    vx: f32,
    vy: f32,
    grip: Grip,
    /// Nobody has shown it yet.
    seen: bool,
}

pub struct World {
    pub flakes: Vec<Flake>,
    pub ledges: Vec<Ledge>,
    pub balls: Vec<Ball>,
    pub men: Vec<Man>,
    pub hats: Vec<Hat>,
    pub weather: Weather,
    /// It has stopped, and what is left goes away.
    pub melting: bool,
    rooms: Vec<Rect>,
    hand: Hand,
    time: f32,
    left: f32,
    ticks: u32,
    next: u32,
    seed: u32,
    /// Flakes that are due.
    due: f32,
}

impl Ledge {
    fn new(s: &Shelf, unit: f32) -> Self {
        let column = COLUMN * unit;
        let n = (s.w / column).ceil().max(1.0) as usize;
        Self {
            id: s.id,
            x: s.x,
            y: s.y,
            ground: s.ground,
            depth: vec![0.0; n],
            most: Vec::new(),
            free: Vec::new(),
            column,
            vx: 0.0,
            vy: 0.0,
        }
    }

    pub fn width(&self) -> f32 {
        self.depth.len() as f32 * self.column
    }

    /// Width of one column.
    pub fn step(&self) -> f32 {
        self.column
    }

    fn at(&self, x: f32) -> Option<usize> {
        let i = (x - self.x) / self.column;
        (i >= 0.0 && i < self.depth.len() as f32).then_some(i as usize)
    }

    /// Of the columns that touch `x - r..x + r`.
    fn near(&self, x: f32, r: f32) -> std::ops::Range<usize> {
        let i = |x: f32| ((x - self.x) / self.column).clamp(0.0, self.depth.len() as f32);
        i(x - r) as usize..(i(x + r).ceil() as usize)
    }

    fn limit(&mut self, s: &Shelf, w: &Weather) {
        let n = self.depth.len();
        let most = if s.ground { DEEP } else { TOP } * w.depth * w.unit;
        self.most.clear();
        self.free.clear();
        self.most.extend((0..n).map(|i| {
            let x = self.x + (i as f32 + 0.5) * self.column;
            let low = s.low.iter().filter(|(a, b, _)| x >= *a && x < *b).map(|l| l.2).fold(1.0, f32::min);
            self.free.push(low >= 1.0);
            // It thins out towards the ends of a window: from there it falls.
            let edge = if s.ground { 1.0 } else { (i.min(n - 1 - i) as f32 + 0.6) / 9.0 };
            most * low * (1.0 - (1.0 - edge.min(1.0)).powi(2)).sqrt()
        }));
    }

    /// Adds this much snow around `x`. The deeper it already is, the less stays.
    fn drop(&mut self, x: f32, snow: f32) {
        let Some(c) = self.at(x) else { return };
        for (d, share) in [(-2, 0.1), (-1, 0.22), (0, 0.36), (1, 0.22), (2, 0.1)] {
            if let Some(i) = c.checked_add_signed(d).filter(|i| *i < self.depth.len()) {
                let room = if self.most[i] > 0.0 { 1.0 - self.depth[i] / self.most[i] } else { 0.0 };
                self.depth[i] += snow / self.column * share * room.clamp(0.0, 1.0);
            }
        }
    }

    /// Takes `share` of the snow around `x`, and says how much that was.
    fn take(&mut self, x: f32, r: f32, share: f32) -> f32 {
        let mut all = 0.0;
        for i in self.near(x, r) {
            let some = self.depth[i] * share.clamp(0.0, 1.0);
            self.depth[i] -= some;
            all += some * self.column;
        }
        all
    }

    fn settle(&mut self, melting: bool) {
        let steep = SLOPE / COLUMN * self.column;
        for i in 1..self.depth.len() {
            let d = self.depth[i - 1] - self.depth[i];
            let slip = (d.abs() - steep).max(0.0) * 0.25 * d.signum() + d * 0.004;
            self.depth[i - 1] -= slip;
            self.depth[i] += slip;
        }
        for (d, most) in self.depth.iter_mut().zip(&self.most) {
            if melting {
                *d = (*d * 0.955 - 0.06).max(0.0);
            } else if *d > *most {
                *d += (*most - *d) * 0.12;
            }
        }
    }
}

impl Man {
    /// Middle and radius of what it is made of, from the base to the head.
    pub fn circles(&self) -> Vec<(f32, f32, f32)> {
        let (sin, cos) = self.lean.value.sin_cos();
        let mut up = 0.0;
        let mut last = 0.0;
        self.r
            .iter()
            .enumerate()
            .map(|(i, r)| {
                // Pressed together where they meet.
                up += if i == 0 { r * 0.94 } else { (last + r) * 0.80 };
                last = *r;
                (self.x + sin * up, self.y - cos * up, *r)
            })
            .collect()
    }

    pub fn lean(&self) -> f32 {
        self.lean.value
    }

    pub fn hat(&self) -> bool {
        self.bare <= 0.0
    }

    fn weight(&self) -> f32 {
        self.r.iter().map(|r| r * r).sum()
    }
}

impl Hat {
    /// On the ground, and not in the air.
    pub fn resting(&self) -> bool {
        self.vy == 0.0
    }
}

impl World {
    pub fn new(rooms: Vec<Rect>, weather: Weather, seed: u32) -> Self {
        let hand = Hand { x: 0.0, y: 0.0, to: (0.0, 0.0), vx: 0.0, vy: 0.0, grip: Grip::Nothing, seen: false };
        Self {
            flakes: Vec::new(),
            ledges: Vec::new(),
            balls: Vec::new(),
            men: Vec::new(),
            hats: Vec::new(),
            weather,
            melting: false,
            rooms,
            hand,
            time: 0.0,
            left: 0.0,
            ticks: 0,
            next: 1,
            seed: seed | 1,
            due: 0.0,
        }
    }

    pub fn rooms(&self) -> &[Rect] {
        &self.rooms
    }

    /// The monitors may have changed: what is on none of them any more is gone.
    pub fn settle_in(&mut self, rooms: Vec<Rect>) {
        if self.rooms != rooms {
            self.flakes.retain(|f| f.loose);
            self.rooms = rooms;
        }
    }

    /// 0..1
    fn dice(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }

    fn between(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.dice()
    }

    fn name(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    /// The feet of the monitors: where no other one goes on below.
    pub fn grounds(rooms: &[Rect]) -> Vec<Shelf> {
        let mut all = Vec::new();
        for (i, r) in rooms.iter().enumerate() {
            let below = |o: &&Rect| (o.y - r.bottom()).abs() < 2.0 && o.x < r.right() && o.right() > r.x;
            let mut holes: Vec<(f32, f32)> = rooms.iter().filter(below).map(|o| (o.x.max(r.x), o.right().min(r.right()))).collect();
            holes.sort_by(|a, b| a.0.total_cmp(&b.0));
            holes.push((r.right(), r.right()));
            let mut x = r.x;
            for (a, b) in holes {
                if a - x > 1.0 {
                    let id = -((i * 100 + all.len()) as isize) - 1;
                    all.push(Shelf { id, x, y: r.bottom(), w: a - x, ground: true, low: Vec::new() });
                }
                x = x.max(b);
            }
        }
        all
    }

    /// Where the shelves are now. `dt` seconds have gone by since the last time.
    pub fn place(&mut self, shelves: &[Shelf], dt: f32) {
        let unit = self.weather.unit;
        let mut old = std::mem::take(&mut self.ledges);
        let mut fallen = Vec::new();
        for s in shelves.iter().filter(|s| s.w > 0.0) {
            let mut l = match old.iter().position(|l| l.id == s.id) {
                Some(i) => old.swap_remove(i),
                None => Ledge::new(s, unit),
            };
            let (dx, dy) = (s.x - l.x, s.y - l.y);
            let n = (s.w / l.column).ceil().max(1.0) as usize;
            let far = dx.hypot(dy);
            if far > 260.0 * unit {
                // Gone in a blink: what was on it is still there, for a moment.
                fallen.push(l.clone());
                l.depth.fill(0.0);
            } else if far > 0.0 {
                // Carried, up to a point: shaken, it comes off.
                let fast = far / dt.max(STEP) / unit;
                if fast > 1100.0 {
                    let mut shaken = l.clone();
                    let share = ((fast - 1100.0) / 5000.0).min(0.4);
                    shaken.depth.iter_mut().for_each(|d| *d *= share);
                    l.depth.iter_mut().for_each(|d| *d *= 1.0 - share);
                    fallen.push(shaken);
                }
                for b in self.balls.iter_mut().filter(|b| b.on == Some(s.id)) {
                    b.y += dy;
                }
                for m in self.men.iter_mut().filter(|m| m.on == Some(s.id)) {
                    (m.x, m.y) = (m.x + dx, m.y + dy);
                    let jerk = dx / dt.max(STEP) - l.vx;
                    m.lean.velocity = (m.lean.velocity - jerk / unit * 0.0011).clamp(-7.0, 7.0);
                }
            }
            (l.vx, l.vy) = if far > 260.0 * unit { (0.0, 0.0) } else { (dx / dt.max(STEP), dy / dt.max(STEP)) };
            (l.x, l.y) = (s.x, s.y);
            l.depth.resize(n, 0.0);
            l.limit(s, &self.weather);
            self.ledges.push(l);
        }
        fallen.extend(old);
        for l in fallen {
            self.shed(&l);
        }
        for i in 0..self.ledges.len() {
            for c in 0..self.ledges[i].depth.len() {
                // Something has come in front.
                let l = &mut self.ledges[i];
                if l.most[c] <= 0.0 && l.depth[c] > 0.0 {
                    l.depth[c] = (l.depth[c] * 0.8 - 0.1).max(0.0);
                }
            }
        }
    }

    /// What lay there falls, in lumps.
    fn shed(&mut self, l: &Ledge) {
        const LUMP: usize = 3;
        for (i, d) in l.depth.chunks(LUMP).enumerate() {
            let snow = d.iter().sum::<f32>() * l.column;
            if snow < 6.0 {
                continue;
            }
            let x = l.x + (i as f32 + 0.5) * LUMP as f32 * l.column;
            for _ in 0..(snow / (60.0 * self.weather.unit.powi(2))).ceil().min(5.0) as u32 {
                let (a, b, v) = (self.dice(), self.dice(), self.between(-40.0, 40.0));
                self.lump(x + (a - 0.5) * 3.0 * l.column, l.y - b * d[0], v, self.weather.unit * (2.0 + 3.0 * a));
            }
        }
    }

    fn lump(&mut self, x: f32, y: f32, vx: f32, r: f32) {
        if self.flakes.len() < MOST_FLAKES {
            let vy = self.between(-30.0, 60.0);
            self.flakes.push(Flake { x, y, r, near: 1.0, vx, vy, phase: 0.0, lands: true, loose: true, room: 0 });
        }
    }

    /// A ball goes to pieces.
    fn burst(&mut self, x: f32, y: f32, r: f32, (vx, vy): (f32, f32)) {
        let u = self.weather.unit;
        for _ in 0..(r / u * 1.1).clamp(8.0, 46.0) as u32 {
            let (turn, far, size) = (self.dice() * std::f32::consts::TAU, self.dice().sqrt(), self.between(1.2, 4.2));
            let out = self.between(40.0, 420.0) * u;
            let (s, c) = turn.sin_cos();
            self.lump(x + c * far * r, y + s * far * r, vx * 0.28 + c * out, size * u);
            if let Some(f) = self.flakes.last_mut() {
                f.vy = -vy.abs() * 0.16 + s * out * 0.8 - 60.0 * u;
            }
        }
    }

    // ---------------------------------------------------------------------------------------------------------------- hand

    /// The pointer is there. It stirs the air, and everybody looks at it.
    pub fn point(&mut self, x: f32, y: f32) {
        let h = &mut self.hand;
        if !std::mem::replace(&mut h.seen, true) {
            (h.x, h.y) = (x, y);
        }
        h.to = (x, y);
    }

    pub fn pointer(&self) -> (f32, f32) {
        self.hand.to
    }

    pub fn holding(&self) -> bool {
        self.hand.grip != Grip::Nothing
    }

    /// Whether there is something to take there, and to click on.
    pub fn holds(&self, x: f32, y: f32) -> bool {
        self.under(x, y).is_some() || self.pile(x, y).is_some()
    }

    fn under(&self, x: f32, y: f32) -> Option<Grip> {
        let slack = 5.0 * self.weather.unit;
        let on = |(cx, cy, r): &(f32, f32, f32)| (x - cx).hypot(y - cy) <= r + slack;
        let man = self.men.iter().rev().find(|m| m.circles().iter().any(on));
        let ball = || self.balls.iter().rev().find(|b| on(&(b.x, b.y, b.r)));
        man.map(|m| Grip::Man(m.id, x - m.x, y - m.y)).or_else(|| ball().map(|b| Grip::Ball(b.id)))
    }

    /// The ledge whose snow is under this point, if there is enough of it.
    fn pile(&self, x: f32, y: f32) -> Option<usize> {
        let u = self.weather.unit;
        let there = |l: &Ledge, c: usize| l.free[c] && l.depth[c] >= 5.0 * u && y >= l.y - l.depth[c] - 3.0 * u && y <= l.y;
        self.ledges.iter().position(|l| l.at(x).is_some_and(|c| there(l, c)))
    }

    /// Takes what is there: a snowman, a ball, or a handful of snow. False if there is nothing.
    pub fn press(&mut self, x: f32, y: f32) -> bool {
        self.point(x, y);
        (self.hand.x, self.hand.y, self.hand.vx, self.hand.vy) = (x, y, 0.0, 0.0);
        if let Some(g) = self.under(x, y) {
            self.hand.grip = g;
            return true;
        }
        let Some(l) = self.pile(x, y).filter(|_| self.balls.len() < MOST_BALLS) else { return false };
        let u = self.weather.unit;
        let snow = self.ledges[l].take(x, 13.0 * u, 0.7);
        let r = (snow * GROWTH / std::f32::consts::PI).sqrt().clamp(SMALLEST * u, 15.0 * u);
        let id = self.name();
        self.balls.push(Ball { id, x, y: y.min(self.ledges[l].y - r), r, angle: 0.0, vx: 0.0, vy: 0.0, spin: 0.0, on: None, dazed: 0.0 });
        self.hand.grip = Grip::Ball(id);
        true
    }

    /// Lets go, with whatever pace the hand had.
    pub fn release(&mut self) {
        let h = self.hand;
        let fast = h.vx.hypot(h.vy);
        let k = if fast > FASTEST * self.weather.unit { FASTEST * self.weather.unit / fast } else { 1.0 };
        match h.grip {
            Grip::Ball(id) => {
                if let Some(b) = self.balls.iter_mut().find(|b| b.id == id) {
                    (b.vx, b.vy) = (h.vx * k, h.vy * k);
                }
            }
            Grip::Man(id, ..) => {
                if let Some(m) = self.men.iter_mut().find(|m| m.id == id) {
                    // It is heavier than it looks.
                    (m.vx, m.vy) = (h.vx * k * 0.6, h.vy * k * 0.6);
                }
            }
            Grip::Nothing => {}
        }
        self.hand.grip = Grip::Nothing;
    }

    /// What can be taken lies in these rectangles, for a window to be cut to them.
    pub fn reach(&self) -> Vec<Rect> {
        const TOGETHER: usize = 12;
        let u = self.weather.unit;
        let mut all = Vec::new();
        for l in &self.ledges {
            for (i, (d, free)) in l.depth.chunks(TOGETHER).zip(l.free.chunks(TOGETHER)).enumerate() {
                let deep = d.iter().zip(free).filter(|f| *f.1).map(|d| *d.0).fold(0.0, f32::max);
                // Too thin to be worth a click, that somebody else is waiting for.
                if deep >= 9.0 * u {
                    let w = l.column * d.len() as f32;
                    // In steps, or it would change with each flake.
                    let deep = (deep / (4.0 * u)).ceil() * 4.0 * u;
                    all.push(Rect::new(l.x + (i * TOGETHER) as f32 * l.column, l.y - deep, w, deep));
                }
            }
        }
        let round = |x: f32, y: f32, r: f32| Rect::new(x - r, y - r, 2.0 * r, 2.0 * r).inset(-3.0 * u);
        all.extend(self.balls.iter().map(|b| round(b.x, b.y, b.r)));
        all.extend(self.men.iter().flat_map(Man::circles).map(|(x, y, r)| round(x, y, r)));
        all
    }

    /// As if it had snowed for long: 1 is as deep as it gets.
    pub fn cover(&mut self, share: f32) {
        for l in &mut self.ledges {
            let k = l.column / self.weather.unit;
            for (i, (d, most)) in l.depth.iter_mut().zip(&l.most).enumerate() {
                let x = (l.x / l.column + i as f32) * k;
                *d = most * share * (0.86 + 0.09 * (x * 0.017).sin() + 0.05 * (x * 0.047 + 1.0).sin());
            }
        }
    }

    /// Puts a ball there.
    pub fn put(&mut self, x: f32, y: f32, r: f32) -> u32 {
        let id = self.name();
        self.balls.push(Ball { id, x, y, r, angle: x, vx: 0.0, vy: 0.0, spin: 0.0, on: None, dazed: 0.0 });
        id
    }

    /// Takes everything away but what is still in the air.
    pub fn sweep(&mut self) {
        self.hand.grip = Grip::Nothing;
        for b in std::mem::take(&mut self.balls) {
            self.burst(b.x, b.y, b.r, (0.0, 0.0));
        }
        for m in std::mem::take(&mut self.men) {
            m.circles().into_iter().for_each(|(x, y, r)| self.burst(x, y, r, (0.0, 0.0)));
        }
        self.hats.clear();
        self.ledges.iter_mut().for_each(|l| l.depth.fill(0.0));
    }

    /// Nothing is left of it.
    pub fn gone(&self) -> bool {
        self.melting && self.flakes.is_empty() && self.balls.is_empty() && self.men.is_empty() && self.ledges.iter().all(bare)
    }

    // ---------------------------------------------------------------------------------------------------------------- time

    /// Lets `dt` seconds go by.
    pub fn step(&mut self, dt: f32) {
        // After a pause it goes on from where it was.
        let dt = dt.clamp(0.0, 0.05);
        let n = ((self.left + dt) / STEP) as u32;
        self.left += dt - n as f32 * STEP;
        let (to, from) = (self.hand.to, (self.hand.x, self.hand.y));
        for i in 1..=n {
            let k = i as f32 / n as f32;
            let h = &mut self.hand;
            let (x, y) = (from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k);
            let soft = 1.0 - (-STEP / 0.045f32).exp();
            h.vx += ((x - h.x) / STEP - h.vx) * soft;
            h.vy += ((y - h.y) / STEP - h.vy) * soft;
            (h.x, h.y) = (x, y);
            self.tick();
        }
    }

    fn tick(&mut self) {
        self.time += STEP;
        self.ticks = self.ticks.wrapping_add(1);
        self.spawn();
        self.fall();
        if self.ticks.is_multiple_of(4) {
            let melting = self.melting;
            self.ledges.iter_mut().for_each(|l| l.settle(melting));
        }
        self.roll();
        self.meet();
        self.stand();
        self.fly();
        // Thrown where no monitor is, nothing would ever stop them.
        let end = self.rooms.iter().map(|r| r.bottom()).fold(f32::MIN, f32::max) + 600.0 * self.weather.unit;
        self.balls.retain(|b| b.y < end);
        self.men.retain(|m| m.y < end);
        self.hats.retain(|h| h.y < end);
        if self.melting {
            for r in self.balls.iter_mut().map(|b| &mut b.r).chain(self.men.iter_mut().flat_map(|m| &mut m.r)) {
                *r *= 1.0 - 0.9 * STEP;
            }
            let least = 5.0 * self.weather.unit;
            self.balls.retain(|b| b.r > least);
            self.men.retain(|m| m.r[0] > 2.0 * least);
        }
    }

    /// How many of them there are when it has snowed for a while.
    fn wanted(&self) -> f32 {
        let u = self.weather.unit;
        let area: f32 = self.rooms.iter().map(|r| r.w * r.h).sum();
        (area / (1920.0 * 1080.0 * u * u) * 230.0 * self.weather.amount).min(1100.0)
    }

    fn spawn(&mut self) {
        if self.melting || self.rooms.is_empty() {
            return;
        }
        let there = self.flakes.iter().filter(|f| !f.loose).count() as f32;
        // They take about ten seconds to reach the ground: as many come as leave.
        self.due += if there < self.wanted() { self.wanted() / 7.0 * STEP } else { 0.0 };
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
            let near = self.dice().powf(1.3);
            // Upwind of where they will be seen.
            let drift = -self.weather.wind * 0.6 * r.h;
            let x = r.x + self.between(-0.05, 1.05) * r.w + drift * self.dice();
            let u = self.weather.unit;
            let size = (1.1 + 2.6 * near) * self.weather.size * u;
            let (phase, lands) = (self.dice() * 100.0, self.dice() < 0.62);
            self.flakes.push(Flake { x, y: r.y - size, r: size, near, vx: 0.0, vy: 0.0, phase, lands, loose: false, room });
        }
    }

    fn fall(&mut self) {
        let Weather { size, wind, unit: u, .. } = self.weather;
        let t = self.time;
        let gust = wind * (130.0 + 60.0 * (t * 0.23).sin() + 40.0 * (t * 0.71 + 1.0).sin()) + 10.0 * (t * 0.13).sin();
        let (h, reach) = (self.hand, 120.0 * u);
        let stirs = h.seen && h.vx.hypot(h.vy) > 60.0 * u;
        let (calm, thick) = ((-2.4 * STEP).exp(), (-0.5 * STEP).exp());
        let mut i = 0;
        while i < self.flakes.len() {
            let f = &mut self.flakes[i];
            let before = f.y;
            if f.loose {
                f.vy = (f.vy + GRAVITY * 0.55 * u * STEP).min(900.0 * u);
                f.vx *= thick;
                f.x += f.vx * STEP;
                f.y += f.vy * STEP;
            } else {
                let away = (f.x - h.x).hypot(f.y - h.y);
                if stirs && away < reach {
                    let k = (1.0 - away / reach) * 5.0 * STEP;
                    f.vx += (h.vx * 0.5 - f.vx) * k;
                    f.vy += (h.vy * 0.5 - f.vy) * k;
                }
                f.vx *= calm;
                f.vy *= calm;
                let sway = (t * (0.7 + f.near) + f.phase).sin() * 16.0;
                f.x += (gust * (0.45 + 0.75 * f.near) + sway) * u * STEP + f.vx * STEP;
                f.y += ((44.0 + 86.0 * f.near) * (0.6 + 0.4 * size) * u + f.vy) * STEP;
            }
            let (x, y, now) = (f.x, f.y, *f);
            let on = |l: &&mut Ledge| {
                (l.ground || now.lands)
                    && l.at(x).is_some_and(|c| {
                        let top = l.y - l.depth[c];
                        (l.most[c] > 0.0 || l.ground) && before <= top + 1.0 && y > top
                    })
            };
            if let Some(l) = self.ledges.iter_mut().find(on) {
                l.drop(x, now.r * now.r * if now.loose { 1.9 } else { 1.5 });
                self.flakes.swap_remove(i);
                continue;
            }
            let out = match self.rooms.get(now.room) {
                Some(r) if !now.loose => y > r.bottom() + now.r || x < r.x - 0.8 * r.h || x > r.right() + 0.8 * r.h,
                _ => !self.rooms.iter().any(|r| y < r.bottom() + 40.0 && x > r.x - 200.0 && x < r.right() + 200.0),
            };
            if out {
                self.flakes.swap_remove(i);
            } else {
                i += 1;
            }
        }
    }

    /// The outer walls of the desktop.
    fn walls(&self) -> (f32, f32) {
        self.rooms.iter().fold((f32::MAX, f32::MIN), |(a, b), r| (a.min(r.x), b.max(r.right())))
    }

    fn roll(&mut self) {
        let u = self.weather.unit;
        let (left, right) = self.walls();
        let h = self.hand;
        let mut i = 0;
        'balls: while i < self.balls.len() {
            let mut b = self.balls[i];
            let held = h.grip == Grip::Ball(b.id);
            if held {
                // A spring that never swings.
                b.vx += ((h.x - b.x) * 900.0 - (b.vx - h.vx) * 60.0) * STEP;
                b.vy += ((h.y - b.y) * 900.0 - (b.vy - h.vy) * 60.0) * STEP;
                b.spin *= 0.99;
            } else {
                b.vy += GRAVITY * u * STEP;
            }
            let (from, foot) = (b.x, b.y + b.r);
            b.x += b.vx * STEP;
            b.y += b.vy * STEP;
            b.dazed = (b.dazed - STEP).max(0.0);
            b.angle = (b.angle + b.spin * STEP) % std::f32::consts::TAU;
            b.on = None;
            if b.x - b.r < left || b.x + b.r > right {
                b.x = b.x.clamp(left + b.r, (right - b.r).max(left + b.r));
                b.vx *= -0.35;
            }
            for l in &mut self.ledges {
                let Some(c) = l.at(b.x) else { continue };
                // It sinks in a little.
                let top = l.y - l.depth[c] * 0.6;
                if l.ground && foot > l.y + 40.0 * u {
                    // The foot of a lower monitor next to this one: that is a wall.
                    (b.x, b.vx) = (from, -b.vx * 0.35);
                    continue;
                }
                let above = foot <= top + 7.0 * u + l.vy.abs() * STEP * 2.0;
                if b.y + b.r <= top || !(l.ground || above) || held && !l.ground && h.y - top > PULL * u {
                    continue;
                }
                // The shelf itself is moved between two frames, with what lies on it: here it stands still.
                let hit = b.vy;
                b.y = top - b.r;
                if hit > BURST * u && !held && b.r < SOLID * u {
                    l.drop(b.x, b.r * b.r * 1.5);
                    self.balls.swap_remove(i);
                    self.burst(b.x, b.y, b.r, (b.vx, b.vy));
                    continue 'balls;
                }
                b.vy = if hit > 140.0 * u { -hit * 0.12 } else { 0.0 };
                // What touches the ground must not slip: it turns instead.
                let grip = 0.9 * (hit.max(0.0) + GRAVITY * u * STEP);
                let push = (-(b.vx - l.vx - b.spin * b.r) / 3.0).clamp(-grip, grip);
                b.vx += push;
                b.spin -= 2.0 * push / b.r;
                let gone = b.vx - l.vx;
                let slow = (-(0.55 + 0.05 * l.depth[c] / u) * STEP).exp();
                if !held {
                    b.vx = if gone.abs() < 4.0 * u { l.vx } else { l.vx + gone * slow };
                    b.spin *= slow;
                }
                // It takes the snow it goes over, and leaves a trail.
                let far = gone.abs() * STEP;
                if far > 0.0 && b.r < LARGEST * u {
                    let snow = l.take(b.x, b.r * 0.45, (far / (0.7 * b.r)).min(1.0) * 0.8);
                    b.r = (b.r * b.r + snow * GROWTH / std::f32::consts::PI).sqrt().min(LARGEST * u);
                }
                b.on = Some(l.id);
            }
            self.balls[i] = b;
            i += 1;
        }
    }

    /// Balls against each other.
    fn meet(&mut self) {
        let u = self.weather.unit;
        let held = if let Grip::Ball(id) = self.hand.grip { id } else { 0 };
        let mut i = 0;
        'all: while i < self.balls.len() {
            let mut j = i + 1;
            while j < self.balls.len() {
                let (a, b) = (self.balls[i], self.balls[j]);
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let far = dx.hypot(dy).max(0.01);
                let deep = a.r + b.r - far;
                if deep <= 0.0 {
                    j += 1;
                    continue;
                }
                let n = (dx / far, dy / far);
                let closing = (a.vx - b.vx) * n.0 + (a.vy - b.vy) * n.1;
                let (low, top) = if a.y > b.y { (i, j) } else { (j, i) };
                if self.makes_a_man(low, top, n.1.abs(), closing, held) {
                    let (l, t) = (self.balls[low], self.balls[top]);
                    self.balls.swap_remove(low.max(top));
                    self.balls.swap_remove(low.min(top));
                    self.build(l, t);
                    continue 'all;
                }
                let small = if a.r <= b.r { i } else { j };
                let s = self.balls[small];
                if closing > BURST * 0.8 * u && s.r < SOLID * u && s.id != held {
                    // It ends on the other one, that feels it.
                    let o = &mut self.balls[i + j - small];
                    let share = (s.r / o.r).powi(2) * 0.7;
                    (o.vx, o.vy) = (o.vx + (s.vx - o.vx) * share, o.vy + (s.vy - o.vy) * share);
                    o.r = (o.r * o.r + s.r * s.r * 0.3).sqrt().min(LARGEST * u);
                    self.balls.swap_remove(small);
                    self.burst(s.x, s.y, s.r, (s.vx, s.vy));
                    continue 'all;
                }
                // The hand is stronger than any ball.
                let weigh = |o: &Ball| if o.id == held { 0.02 } else { 1.0 } / (o.r * o.r);
                let (ka, kb) = (weigh(&a), weigh(&b));
                let push = if closing > 0.0 { 1.1 * closing / (ka + kb) } else { 0.0 };
                let apart = deep * 0.8 / (ka + kb);
                let (a, b) = {
                    let (head, tail) = self.balls.split_at_mut(j);
                    (&mut head[i], &mut tail[0])
                };
                (a.vx, a.vy) = (a.vx - n.0 * push * ka, a.vy - n.1 * push * ka);
                (b.vx, b.vy) = (b.vx + n.0 * push * kb, b.vy + n.1 * push * kb);
                (a.x, a.y) = (a.x - n.0 * apart * ka, a.y - n.1 * apart * ka);
                (b.x, b.y) = (b.x + n.0 * apart * kb, b.y + n.1 * apart * kb);
                j += 1;
            }
            i += 1;
        }
    }

    /// Whether the ball `top`, that has just touched `low`, stays on it. `up`: how much it is above rather than beside.
    fn makes_a_man(&self, low: usize, top: usize, up: f32, closing: f32, held: u32) -> bool {
        let (l, t, u) = (&self.balls[low], &self.balls[top], self.weather.unit);
        let calm = |b: &Ball| b.vx.hypot(b.vy) < 1000.0 * u && b.dazed <= 0.0;
        let sizes = l.r >= BASE * u && t.r >= HEAD * u && t.r <= l.r * 1.12;
        let free = l.id != held && t.id != held && !self.melting;
        up > 0.70 && closing < 900.0 * u && sizes && free && l.on.is_some() && calm(l) && calm(t)
    }

    fn build(&mut self, low: Ball, top: Ball) {
        let mut lean = Spring::new(0.0, 0.55, 0.22);
        // From where it was put, it swings upright.
        lean.value = ((top.x - low.x) / (low.r + top.r)).clamp(-0.5, 0.5);
        lean.velocity = 0.3;
        let id = self.name();
        let y = low.y + low.r;
        self.men.push(Man { id, x: low.x, y, r: vec![low.r, top.r], lean, age: 0.0, ouch: 0.0, bare: 0.0, vx: 0.0, vy: 0.0, on: low.on });
        self.puff(top.x, top.y + top.r * 0.8, top.r);
    }

    /// A little powder, where two things are pressed together.
    fn puff(&mut self, x: f32, y: f32, r: f32) {
        for _ in 0..14 {
            let (a, v, size) = (self.between(-1.0, 1.0), self.between(-160.0, 160.0), self.between(1.0, 2.6));
            self.lump(x + a * r, y, v * self.weather.unit, size * self.weather.unit);
        }
    }

    fn stand(&mut self) {
        let u = self.weather.unit;
        let (left, right) = self.walls();
        let h = self.hand;
        let mut i = 0;
        while i < self.men.len() {
            let held = match h.grip {
                Grip::Man(id, x, y) if id == self.men[i].id => Some((x, y)),
                _ => None,
            };
            let m = &mut self.men[i];
            m.age += STEP;
            m.ouch = (m.ouch - 1.6 * STEP).max(0.0);
            m.bare = (m.bare - STEP).max(0.0);
            let (was, foot) = (m.vx, m.y);
            match held {
                Some((gx, gy)) => {
                    m.vx += ((h.x - gx - m.x) * 700.0 - (m.vx - h.vx) * 53.0) * STEP;
                    m.vy += ((h.y - gy - m.y) * 700.0 - (m.vy - h.vy) * 53.0) * STEP;
                }
                None => m.vy += GRAVITY * u * STEP,
            }
            m.x += m.vx * STEP;
            m.y += m.vy * STEP;
            m.on = None;
            let wide = m.r[0];
            if m.x - wide < left || m.x + wide > right {
                m.x = m.x.clamp(left + wide, (right - wide).max(left + wide));
                m.vx *= -0.3;
            }
            let mut broken = false;
            for l in &mut self.ledges {
                let Some(c) = l.at(m.x) else { continue };
                let top = l.y - l.depth[c] * 0.35;
                let above = foot <= top + 7.0 * u + l.vy.abs() * STEP * 2.0;
                let through = held.is_some_and(|(_, gy)| !l.ground && h.y - gy - top > PULL * u);
                if m.y <= top || !(l.ground || above) || through {
                    continue;
                }
                broken |= m.vy > 1500.0 * u && held.is_none();
                (m.y, m.vy) = (top, 0.0);
                // It does not roll: the shelf takes it along. See `place`.
                m.vx *= (-7.0 * STEP).exp();
                m.on = Some(l.id);
            }
            // The top stays behind when the foot moves.
            m.lean.velocity = (m.lean.velocity - (m.vx - was) / u * 0.006).clamp(-9.0, 9.0);
            m.lean.step(STEP);
            broken |= m.lean.value.abs() > 1.05;
            if broken || self.struck(i) {
                let m = self.men.swap_remove(i);
                self.collapse(m);
            } else {
                i += 1;
            }
        }
    }

    /// The balls that touch this one: they bounce, burst, make it swing, or become its head. Returns true if it falls apart.
    fn struck(&mut self, i: usize) -> bool {
        let u = self.weather.unit;
        let held = if let Grip::Ball(id) = self.hand.grip { id } else { 0 };
        let circles = self.men[i].circles();
        let mut j = 0;
        while j < self.balls.len() {
            let b = self.balls[j];
            let near = |(x, y, r): &(f32, f32, f32)| (b.x - x).hypot(b.y - y) - r - b.r;
            let Some((part, c)) = circles.iter().enumerate().min_by(|p, q| near(p.1).total_cmp(&near(q.1))) else { return false };
            if near(c) >= 0.0 {
                j += 1;
                continue;
            }
            let far = (b.x - c.0).hypot(b.y - c.1).max(0.01);
            let n = ((b.x - c.0) / far, (b.y - c.1) / far);
            let m = &mut self.men[i];
            let closing = (m.vx - b.vx) * n.0 + (m.vy - b.vy) * n.1;
            let head = part + 1 == circles.len();
            let fits = b.r >= HEAD * 0.7 * u && b.r <= c.2 * 1.08 && m.r.len() < 3;
            if head && fits && n.1 < -0.66 && b.id != held && closing < 900.0 * u {
                m.r.push(b.r);
                (m.age, m.lean.velocity) = (0.0, m.lean.velocity + n.0);
                self.balls.swap_remove(j);
                self.puff(b.x, b.y + b.r * 0.8, b.r);
                return false;
            }
            let share = b.r * b.r / m.weight();
            if closing > 420.0 * u {
                // The higher it is hit, the more it swings.
                let high = (part + 1) as f32 / circles.len() as f32;
                m.lean.velocity -= n.0 * closing / u * share.min(1.0) * 0.016 * high;
                m.vx -= n.0 * closing * share.min(1.0) * 0.4;
                m.ouch = 1.0;
                let broken = closing * share > 620.0 * u;
                if (head && closing > 700.0 * u || broken) && m.bare <= 0.0 {
                    m.bare = 9.0;
                    let (hx, hy, hr) = circles[circles.len() - 1];
                    self.hats.push(Hat { x: hx, y: hy - hr, r: hr, age: 0.0, vx: b.vx * 0.35, vy: -460.0 * u });
                }
                if b.r < SOLID * u && b.id != held {
                    self.balls.swap_remove(j);
                    self.burst(b.x, b.y, b.r, (b.vx, b.vy));
                } else {
                    let b = &mut self.balls[j];
                    (b.vx, b.vy) = (b.vx + n.0 * closing * 1.1, b.vy + n.1 * closing * 1.1);
                }
                if broken {
                    return true;
                }
                continue;
            }
            let deep = -near(c);
            let b = &mut self.balls[j];
            (b.x, b.y) = (b.x + n.0 * deep, b.y + n.1 * deep);
            if closing > 0.0 {
                (b.vx, b.vy) = (b.vx + n.0 * closing * 1.05, b.vy + n.1 * closing * 1.05);
            }
            j += 1;
        }
        false
    }

    fn collapse(&mut self, m: Man) {
        if self.hand.grip == Grip::Nothing || matches!(self.hand.grip, Grip::Man(id, ..) if id == m.id) {
            self.hand.grip = Grip::Nothing;
        }
        let u = self.weather.unit;
        let all = m.circles();
        if let (true, Some((x, y, r))) = (m.hat(), all.last()) {
            self.hats.push(Hat { x: *x, y: y - r, r: *r, age: 0.0, vx: m.vx * 0.4 + 60.0 * u, vy: -420.0 * u });
        }
        for (i, (x, y, r)) in all.into_iter().enumerate() {
            let side = if (i % 2 == 0) == (m.lean.value > 0.0) { -1.0 } else { 1.0 };
            let id = self.name();
            let (vx, vy) = (m.vx * 0.5 + side * (90.0 + 60.0 * i as f32) * u, -120.0 * u * i as f32);
            // Some of it is lost.
            self.balls.push(Ball { id, x, y, r: r * 0.92, angle: 0.0, vx, vy, spin: vx / r, on: None, dazed: 1.5 });
            self.burst(x, y, r * 0.5, (m.vx, 0.0));
        }
    }

    fn fly(&mut self) {
        let u = self.weather.unit;
        for h in &mut self.hats {
            h.age += STEP;
            let before = h.y;
            h.vy += GRAVITY * 0.7 * u * STEP;
            h.vx *= 1.0 - 0.9 * STEP;
            (h.x, h.y) = (h.x + h.vx * STEP, h.y + h.vy * STEP);
            for l in &self.ledges {
                let Some(c) = l.at(h.x) else { continue };
                let top = l.y - l.depth[c] * 0.8;
                if h.y > top && (l.ground || before <= top + 7.0 * u) {
                    (h.y, h.vy, h.vx) = (top, 0.0, l.vx);
                }
            }
        }
        self.hats.retain(|h| h.age < 6.0);
    }
}

fn bare(l: &Ledge) -> bool {
    l.depth.iter().all(|d| *d < 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Rect = Rect::new(0.0, 0.0, 1200.0, 800.0);
    const FAIR: Weather = Weather { amount: 1.0, size: 1.0, wind: 0.0, depth: 0.5, unit: 1.0 };

    fn world(shelves: &[Shelf]) -> World {
        let mut w = World::new(vec![ROOM], Weather { amount: 0.0, ..FAIR }, 7);
        let mut all = World::grounds(w.rooms());
        all.extend_from_slice(shelves);
        w.place(&all, STEP);
        w
    }

    fn run(w: &mut World, seconds: f32) {
        for _ in 0..(seconds * 60.0) as u32 {
            w.step(1.0 / 60.0);
            let fine = |v: f32| v.is_finite();
            assert!(w.balls.iter().all(|b| fine(b.x) && fine(b.y) && fine(b.vx) && fine(b.spin) && b.r > 0.0), "{:?}", w.balls);
            assert!(w.men.iter().all(|m| fine(m.x) && fine(m.y) && fine(m.lean.value)), "{:?}", w.men);
            assert!(w.ledges.iter().all(|l| l.depth.iter().all(|d| fine(*d) && *d >= 0.0)));
        }
    }

    fn window(x: f32, y: f32, w: f32) -> Shelf {
        Shelf { id: 42, x, y, w, ground: false, low: Vec::new() }
    }

    fn ball(w: &mut World, x: f32, y: f32, r: f32, v: (f32, f32)) -> u32 {
        let id = w.name();
        w.balls.push(Ball { id, x, y, r, angle: 0.0, vx: v.0, vy: v.1, spin: 0.0, on: None, dazed: 0.0 });
        id
    }

    fn snow(l: &Ledge) -> f32 {
        l.depth.iter().sum()
    }

    #[test]
    fn it_settles_on_the_ground_and_on_windows_and_nowhere_too_deep() {
        let mut w = world(&[window(300.0, 400.0, 400.0)]);
        w.weather = Weather { amount: 2.0, ..FAIR };
        run(&mut w, 60.0);
        assert!(w.flakes.len() > 80, "{}", w.flakes.len());
        assert!(w.ledges.iter().all(|l| snow(l) > 60.0), "{:?}", w.ledges.iter().map(snow).collect::<Vec<_>>());
        run(&mut w, 400.0);
        let (ground, top) = (&w.ledges[0], &w.ledges[1]);
        assert!(ground.depth.iter().all(|d| *d <= 0.5 * DEEP + 2.0) && top.depth.iter().all(|d| *d <= 0.5 * TOP + 2.0));
        // It thins out towards the edge of a window.
        assert!(top.depth[0] < top.depth[top.depth.len() / 2] * 0.7, "{:?}", top.depth);
    }

    #[test]
    fn nothing_settles_when_it_must_not() {
        let mut w = world(&[window(300.0, 400.0, 400.0)]);
        w.weather = Weather { amount: 2.0, depth: 0.0, ..FAIR };
        let shelves = World::grounds(&[ROOM]);
        w.place(&shelves, STEP);
        run(&mut w, 40.0);
        assert!(w.ledges.iter().all(bare) && w.reach().is_empty());
        // Hidden by another window: nothing shows there either.
        let mut hidden = window(300.0, 400.0, 400.0);
        hidden.low = vec![(300.0, 500.0, 0.0)];
        let mut w = world(&[hidden]);
        w.weather = Weather { amount: 2.0, ..FAIR };
        run(&mut w, 40.0);
        let l = &w.ledges[1];
        let edge = l.at(490.0).unwrap();
        assert!(l.depth[..edge].iter().all(|d| *d < 6.0) && snow(l) > 10.0, "{:?}", l.depth);
    }

    #[test]
    fn steep_snow_slides_but_none_is_lost() {
        let mut w = world(&[]);
        w.ledges[0].depth[100] = 40.0;
        run(&mut w, 3.0);
        let l = &w.ledges[0];
        assert!((snow(l) - 40.0).abs() < 0.5, "{}", snow(l));
        assert!(l.depth[100] < 15.0 && l.depth.windows(2).all(|d| (d[0] - d[1]).abs() < SLOPE + 0.5));
    }

    #[test]
    fn a_ball_grows_as_it_rolls_and_leaves_a_trail() {
        let mut w = world(&[]);
        w.ledges[0].depth.fill(20.0);
        ball(&mut w, 200.0, 760.0, 14.0, (900.0, 0.0));
        run(&mut w, 1.0);
        let b = w.balls[0];
        assert!(b.r > 20.0 && b.x > 400.0 && b.angle != 0.0, "{b:?}");
        let l = &w.ledges[0];
        assert!(l.depth[l.at(300.0).unwrap()] < 14.0 && l.depth[l.at(1100.0).unwrap()] > 19.0);
        // It ends up standing still, on the ground.
        run(&mut w, 20.0);
        let b = w.balls[0];
        assert!(b.vx.abs() < 5.0 && b.r <= LARGEST && b.y + b.r <= 801.0, "{b:?}");
    }

    #[test]
    fn a_handful_can_be_taken_and_thrown() {
        let mut w = world(&[]);
        assert!(!w.press(500.0, 790.0) && !w.holding());
        w.ledges[0].depth.fill(24.0);
        assert!(w.holds(500.0, 790.0) && !w.holds(500.0, 500.0));
        assert!(w.press(500.0, 790.0) && w.holding());
        // Up and to the right, faster and faster.
        for i in 0..14 {
            let i = i as f32;
            w.point(500.0 + i * i * 1.2, 790.0 - i * 26.0);
            w.step(1.0 / 60.0);
        }
        w.release();
        let from = w.balls[0].x;
        assert!(!w.holding() && w.balls[0].vx > 600.0 && w.balls[0].vy < -300.0, "{:?}", w.balls[0]);
        run(&mut w, 0.4);
        assert!(w.balls.first().is_none_or(|b| b.x > from + 100.0));
    }

    #[test]
    fn a_ball_that_hits_hard_goes_to_pieces() {
        let mut w = world(&[]);
        ball(&mut w, 600.0, 100.0, 14.0, (0.0, 1500.0));
        run(&mut w, 0.6);
        assert!(w.balls.is_empty());
        run(&mut w, 3.0);
        assert!(w.flakes.is_empty() && snow(&w.ledges[0]) > 5.0);
        // A big one does not.
        ball(&mut w, 600.0, 100.0, 60.0, (0.0, 1500.0));
        run(&mut w, 3.0);
        assert_eq!(w.balls.len(), 1);
    }

    #[test]
    fn two_big_balls_make_a_snowman_and_small_ones_do_not() {
        for (low, top, man) in [(50.0, 34.0, true), (50.0, 10.0, false), (18.0, 16.0, false), (30.0, 60.0, false)] {
            let mut w = world(&[]);
            ball(&mut w, 600.0, 800.0 - low, low, (0.0, 0.0));
            run(&mut w, 0.2);
            ball(&mut w, 604.0, 800.0 - 2.0 * low - top - 8.0, top, (0.0, 0.0));
            run(&mut w, 2.0);
            assert_eq!((w.men.len(), w.balls.len()), if man { (1, 0) } else { (0, 2) }, "{low} {top}");
        }
    }

    #[test]
    fn snow_in_front_of_a_window_is_not_in_the_way() {
        let mut w = world(&[]);
        let mut all = World::grounds(&[ROOM]);
        all[0].low = vec![(0.0, 600.0, 0.15)];
        w.weather = Weather { amount: 2.0, depth: 1.0, ..FAIR };
        w.place(&all, STEP);
        w.ledges[0].depth.fill(12.0);
        assert!(!w.holds(300.0, 795.0) && w.holds(900.0, 795.0));
        assert!(w.reach().iter().all(|r| r.x >= 560.0) && !w.reach().is_empty());
    }

    fn man() -> World {
        let mut w = world(&[]);
        ball(&mut w, 600.0, 750.0, 50.0, (0.0, 0.0));
        run(&mut w, 0.2);
        ball(&mut w, 600.0, 660.0, 34.0, (0.0, 0.0));
        run(&mut w, 4.0);
        assert_eq!(w.men.len(), 1);
        w
    }

    #[test]
    fn a_snowman_stands_grows_a_second_belly_and_loses_its_hat() {
        let mut w = man();
        assert!(w.men[0].lean().abs() < 0.02 && w.men[0].hat() && (w.men[0].y - 800.0).abs() < 1.0);
        ball(&mut w, 600.0, 560.0, 24.0, (0.0, 0.0));
        run(&mut w, 2.0);
        assert_eq!((w.men[0].r.len(), w.balls.len()), (3, 0));
        // In the face.
        let (x, y, _) = w.men[0].circles()[2];
        ball(&mut w, x - 200.0, y, 12.0, (1600.0, -100.0));
        run(&mut w, 0.3);
        assert!(w.men[0].ouch > 0.0 && !w.men[0].hat() && w.hats.len() == 1 && w.balls.is_empty());
        run(&mut w, 12.0);
        assert!(w.men[0].hat() && w.hats.is_empty() && w.men[0].lean().abs() < 0.02);
    }

    #[test]
    fn a_big_ball_brings_a_snowman_down() {
        let mut w = man();
        let (_, y, _) = w.men[0].circles()[1];
        ball(&mut w, 300.0, y, 48.0, (2600.0, -200.0));
        run(&mut w, 1.0);
        assert!(w.men.is_empty() && w.balls.len() >= 2, "{:?}", w.balls);
    }

    #[test]
    fn a_snowman_can_be_carried_and_dropped() {
        let mut w = man();
        assert!(w.press(600.0, 740.0));
        for i in 0..60 {
            w.point(600.0 + i as f32 * 4.0, 740.0 - i as f32 * 3.0);
            w.step(1.0 / 60.0);
        }
        run(&mut w, 1.0);
        assert!((w.men[0].x - 836.0).abs() < 4.0 && w.men[0].y < 640.0, "{:?}", w.men[0]);
        w.release();
        run(&mut w, 3.0);
        assert!(w.men.len() == 1 && (w.men[0].y - 800.0).abs() < 1.0);
        // From the top of the screen, it does not survive.
        w.press(836.0, 740.0);
        w.point(836.0, 60.0);
        run(&mut w, 1.5);
        w.release();
        run(&mut w, 2.0);
        assert!(w.men.is_empty());
    }

    #[test]
    fn what_a_window_carries_moves_with_it_and_falls_with_it() {
        let mut w = world(&[window(300.0, 400.0, 400.0)]);
        w.ledges[1].depth.fill(12.0);
        ball(&mut w, 500.0, 360.0, 30.0, (0.0, 0.0));
        run(&mut w, 0.5);
        assert_eq!(w.balls[0].on, Some(42));
        // Slowly, up.
        for i in 0..60 {
            let mut all = World::grounds(&[ROOM]);
            all.push(window(300.0, 400.0 - i as f32 * 2.0, 400.0));
            w.place(&all, 1.0 / 60.0);
            w.step(1.0 / 60.0);
        }
        assert!(w.balls[0].on == Some(42) && w.balls[0].y < 290.0 && snow(&w.ledges[1]) > 300.0, "{:?}", w.balls[0]);
        // Closed: all of it goes down.
        w.place(&World::grounds(&[ROOM]), 1.0 / 60.0);
        assert!(w.flakes.iter().filter(|f| f.loose).count() > 20);
        run(&mut w, 4.0);
        assert!(w.balls[0].y > 700.0 && snow(&w.ledges[0]) > 50.0 && w.flakes.is_empty());
    }

    #[test]
    fn a_ball_goes_from_one_monitor_to_the_next_but_not_below_it() {
        let rooms = vec![ROOM, Rect::new(1200.0, -200.0, 1000.0, 800.0)];
        let mut w = World::new(rooms, Weather { amount: 0.0, ..FAIR }, 3);
        let all = World::grounds(w.rooms());
        assert_eq!(all.len(), 2);
        w.place(&all, STEP);
        // The foot of the second one is higher.
        ball(&mut w, 1100.0, 740.0, 40.0, (1500.0, 0.0));
        ball(&mut w, 1000.0, 300.0, 40.0, (1500.0, -900.0));
        run(&mut w, 6.0);
        assert!(w.balls[0].x < 1200.0 && w.balls[0].y > 700.0, "{:?}", w.balls[0]);
        assert!(w.balls[1].x > 1200.0 && w.balls[1].y < 600.0, "{:?}", w.balls[1]);
    }

    #[test]
    fn monitors_above_others_have_no_ground() {
        let one = World::grounds(&[ROOM, Rect::new(0.0, 800.0, 1200.0, 800.0)]);
        assert_eq!(one.iter().map(|s| (s.x, s.y, s.w)).collect::<Vec<_>>(), [(0.0, 1600.0, 1200.0)]);
        let part = World::grounds(&[ROOM, Rect::new(300.0, 800.0, 400.0, 300.0)]);
        let of = |y: f32| part.iter().filter(|s| s.y == y).map(|s| (s.x, s.w)).collect::<Vec<_>>();
        assert_eq!((of(800.0), of(1100.0)), (vec![(0.0, 300.0), (700.0, 500.0)], vec![(300.0, 400.0)]));
    }

    #[test]
    fn once_it_stops_everything_melts() {
        let mut w = man();
        w.weather = FAIR;
        w.ledges[0].depth.fill(30.0);
        ball(&mut w, 200.0, 700.0, 40.0, (0.0, 0.0));
        run(&mut w, 5.0);
        w.melting = true;
        assert!(!w.gone());
        run(&mut w, 25.0);
        assert!(w.gone(), "{} {} {}", w.flakes.len(), w.balls.len(), w.men.len());
    }

    #[test]
    fn a_long_game_stays_within_bounds() {
        let mut w = world(&[window(100.0, 500.0, 500.0), Shelf { id: 7, ..window(700.0, 300.0, 300.0) }]);
        w.weather = Weather { amount: 2.0, wind: 0.8, depth: 1.0, ..FAIR };
        for n in 0..900u32 {
            let (x, y) = (w.between(0.0, 1200.0), w.between(200.0, 799.0));
            if n % 3 == 0 {
                w.press(x, y);
            }
            for _ in 0..5 {
                let (x, y) = (w.between(-50.0, 1250.0), w.between(0.0, 850.0));
                w.point(x, y);
                w.step(1.0 / 60.0);
            }
            w.release();
            let mut all = World::grounds(&[ROOM]);
            all.push(window(100.0 + (n % 90) as f32 * 6.0, 500.0 - (n % 40) as f32 * 9.0, 500.0));
            w.place(&all, 1.0 / 60.0);
        }
        run(&mut w, 2.0);
        assert!(w.flakes.len() <= MOST_FLAKES + 1100 && w.balls.len() <= MOST_BALLS + 3 * w.men.len().max(20));
        assert!(w.balls.iter().all(|b| b.x >= 0.0 && b.x <= 1200.0 && b.y <= 801.0), "{:?}", w.balls);
        w.sweep();
        assert!(w.balls.is_empty() && w.men.is_empty() && w.ledges.iter().all(bare));
    }
}
