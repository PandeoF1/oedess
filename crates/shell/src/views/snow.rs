//! What it looks like when it snows. The snow itself is in `oedess_core::snow`: here it only gets its place in front of the eye.

use oedess_core::color::Color;
use oedess_core::geom::Rect;
use oedess_core::snow::{Ball, Flake, Ledge, Man, RISE, TILT, World};

use crate::gfx::draw::{Bank, Draw, Figure};
use crate::gfx::{Gfx, HIGH};

/// Columns drawn at once: no more air than needed above and below them.
const TOGETHER: usize = 24;

/// Where the heights of each ledge are in the texture that the shaders read. Made once per frame, for all monitors.
pub struct Heights {
    wide: usize,
    all: Vec<u16>,
    rows: Vec<usize>,
}

impl Heights {
    pub fn of(w: &World) -> Self {
        let wide = w.ledges.iter().map(Ledge::columns).max().unwrap_or(0).next_multiple_of(256);
        let (mut all, mut rows) = (Vec::new(), Vec::new());
        let write = |v: f32| (v / HIGH * 65535.0).clamp(0.0, 65535.0) as u16;
        for l in &w.ledges {
            let n = l.columns();
            rows.push(all.len() / wide.max(1));
            let tall: Vec<f32> = (0..n).map(|c| (0..l.rows).map(|r| l.cells[r * n + c]).fold(0.0, f32::max)).collect();
            // On a window a heap goes down to the edge: seen from the front, there would be a slit below it.
            let least = if l.ground { 0.0 } else { 0.35 };
            for r in 0..l.rows {
                all.extend(l.cells[r * n..(r + 1) * n].iter().zip(&tall).map(|(h, t)| write(h.max(least * t))));
                all.resize(all.len().next_multiple_of(wide), 0);
            }
            // How far back it goes, below a row of nothing.
            all.resize(all.len() + wide, 0);
            all.extend((0..n).map(|c| write(l.reach(c))));
            all.resize(all.len().next_multiple_of(wide), 0);
            // And how high it is at most.
            all.extend(tall.iter().map(|t| write(*t)));
            all.resize(all.len().next_multiple_of(wide), 0);
        }
        Self { wide, all, rows }
    }

    pub fn send(&self, gfx: &Gfx) -> windows::core::Result<()> {
        gfx.heights(self.wide as u32, &self.all)
    }

    fn bank(&self, w: &World, i: usize, at: (f32, f32)) -> Bank {
        let l = &w.ledges[i];
        let tile = [0.0, self.rows[i] as f32, l.columns() as f32, l.rows as f32];
        Bank { tile, at: [l.x - at.0, l.y - at.1, l.step(), w.weather.unit], ground: l.ground }
    }
}

/// Draws what of the world shows on a surface whose upper left corner is at `at`, on the desktop.
pub fn draw(d: &mut Draw, w: &World, high: &Heights, at: (f32, f32), size: (f32, f32)) {
    let unit = w.weather.unit;
    let seen = |x: f32, y: f32, r: f32| x + r > at.0 && x - r < at.0 + size.0 && y + r > at.1 && y - r < at.1 + size.1;
    let to = |x: f32, y: f32| (x - at.0, y - at.1);
    // The sparkles follow the pointer. See `snowy`.
    let pointer = to(w.pointer().0, w.pointer().1);
    d.lamp = [pointer.0 / d.scale, pointer.1 / d.scale, 0.0];

    for (i, l) in w.ledges.iter().enumerate() {
        let b = high.bank(w, i, at);
        for r in parts(l, at, size, unit) {
            d.bank(r, &b);
        }
    }
    // What is under x, and not far below y.
    let under = |x: f32, foot: f32| {
        let on = |l: &&Ledge| x > l.x && x < l.x + l.width() && foot < l.y + 2.0 * unit;
        let l = w.ledges.iter().filter(on).min_by(|a, b| a.y.total_cmp(&b.y))?;
        let i = w.ledges.iter().position(|o| o.id == l.id)?;
        let c = (((x - l.x) / l.step()) as usize).min(l.columns() - 1);
        Some((high.bank(w, i, at), (0.5 - l.edge) * l.reach(c)))
    };
    // All shadows, then all bodies.
    for shade in [true, false] {
        for m in &w.men {
            let tall: f32 = m.r.iter().sum::<f32>() * 2.6;
            if seen(m.x, m.y, tall) {
                man(d, m, to(m.x, m.y), pointer, under(m.x, m.y - 2.0 * unit).map(|u| u.0), unit, shade);
            }
        }
        for b in w.balls.iter().filter(|b| seen(b.x, b.y, 4.0 * b.r)) {
            ball(d, b, to(b.x, b.y), under(b.x, b.y + b.r), unit, shade);
        }
    }
    for h in w.hats.iter().filter(|h| seen(h.x, h.y, 3.0 * h.r)) {
        let (x, y) = to(h.x, h.y);
        d.top_hat((x, y - 0.42 * h.r), h.r, if h.resting() { 0.06 } else { h.age * 7.0 }, unit);
    }
    for p in w.puffs.iter().filter(|p| seen(p.x, p.y, p.r)) {
        d.puff(to(p.x, p.y), p.r, p.thick, p.age / p.life, p.own);
    }
    // The far ones first.
    let mut flakes: Vec<&Flake> = w.flakes.iter().filter(|f| seen(f.x, f.y, 3.0 * f.r + 12.0)).collect();
    flakes.sort_unstable_by(|a, b| a.near.total_cmp(&b.near));
    flakes.into_iter().for_each(|f| flake(d, f, to(f.x, f.y), unit));
}

/// What a ledge covers on this surface, in pieces that hold little else.
fn parts(l: &Ledge, at: (f32, f32), size: (f32, f32), unit: f32) -> Vec<Rect> {
    let mut all = Vec::new();
    let n = l.columns();
    for from in (0..n).step_by(TOGETHER) {
        let to = (from + TOGETHER).min(n);
        let (left, right) = (l.x + from as f32 * l.step() - at.0, l.x + to as f32 * l.step() - at.0);
        if right < 0.0 || left > size.0 {
            continue;
        }
        // Its neighbours too: the surface goes on from one column to the next.
        let near = from.saturating_sub(4)..(to + 4).min(n);
        let high = near.clone().flat_map(|c| (0..l.rows).map(move |r| l.cells[r * n + c])).fold(0.0, f32::max);
        if high < 0.3 * unit {
            continue;
        }
        let back = near.map(|c| l.reach(c)).fold(0.0, f32::max);
        let top = l.y - at.1 - high * RISE - l.edge * back * TILT - 3.0 * unit;
        // The lip hangs over the edge, and throws a shadow.
        let bottom = l.y - at.1 + if l.ground { 0.0 } else { 2.3 * high + 10.0 * unit };
        let (top, bottom) = (top.floor().max(0.0), bottom.ceil().min(size.1));
        let (left, right) = (left.max(0.0), right.min(size.0));
        if top < bottom && left < right {
            all.push(Rect::new(left, top, right - left, bottom - top));
        }
    }
    all
}

fn flake(d: &mut Draw, f: &Flake, p: (f32, f32), unit: f32) {
    /// What the eye sees at once, in seconds.
    const BLINK: f32 = 1.0 / 70.0;
    let way = (f.run.0 * BLINK, f.run.1 * BLINK);
    if f.loose {
        if f.r > 1.7 * unit {
            return d.snowball(p, f.r, (f.turn, f.own), None, unit, false);
        }
        return d.flake(p, f.r, 0.3, way, Color::rgba(0.97, 0.985, 1.0, 0.95), (f.own, f.turn));
    }
    // The eye looks at the windows: what is before or behind them is not sharp.
    let off = (f.near - 0.5).abs();
    let (soft, ink) = match f.near {
        n if n > 0.94 => (f.r * 2.6, 0.13),
        n => (((off - 0.18).max(0.0) * 3.4 * unit).min(1.4 * unit), 0.60 + 0.38 * (n * 2.4).min(1.0)),
    };
    let blue = Color::rgba(0.80, 0.89, 1.0, 1.0);
    let far = if f.near > 0.94 { blue } else { blue.mix(Color::WHITE, (f.near * 2.2).min(1.0)) };
    d.flake(p, f.r, soft, way, far.alpha(ink), (f.own, f.turn));
}

fn ball(d: &mut Draw, b: &Ball, p: (f32, f32), under: Option<(Bank, f32)>, unit: f32, shade: bool) {
    if shade && under.is_none() {
        return;
    }
    let own = (b.id % 61) as f32 * 0.37;
    d.snowball(p, b.r, (b.angle, own), under.as_ref().map(|u| (&u.0, u.1)), unit, shade);
}

/// It looks at the pointer, and waves now and then.
fn man(d: &mut Draw, m: &Man, foot: (f32, f32), pointer: (f32, f32), under: Option<Bank>, unit: f32, shade: bool) {
    if shade && under.is_none() {
        return;
    }
    let mut r = [0.0; 3];
    r.iter_mut().zip(&m.r).for_each(|(a, b)| *a = *b);
    let Some(&(hx, hy, head)) = m.circles().last() else { return };
    let eye = (hx - m.x + foot.0, hy - m.y + foot.1);
    let (dx, dy) = ((pointer.0 - eye.0) / (7.0 * head), (eye.1 - pointer.1) / (9.0 * head));
    let look = (dx.atan() * 0.62, 0.20 + dy.atan() * 0.34);
    // It comes down on it last.
    let hat = if !m.hat() || m.age < 0.78 { -1.0 } else { (1.0 - ((m.age - 0.78) / 0.28).min(1.0)).powi(2) * 2.4 };
    d.snowman(&Figure { foot, r, lean: m.lean(), age: m.age, hurt: m.ouch, look, hat }, under.as_ref(), unit, shade);
}
