//! What it looks like when it snows. The snow itself is in `oedess_core::snow`: here it only gets its shape.

use oedess_core::color::Color;
use oedess_core::snow::{Ball, Hat, Ledge, Man, World};

use crate::gfx::draw::Draw;

const COAL: Color = Color::hex(0x20242c);
const WOOD: (u32, u32) = (0x5b4030, 0x7a583f);
const CARROT: (u32, u32) = (0xf07a1c, 0xffa23a);
const FELT: (u32, u32) = (0x1d2028, 0x2d313c);

/// Draws what of the world shows on a surface whose upper left corner is at `at`, on the desktop.
pub fn draw(d: &mut Draw, w: &World, at: (f32, f32), size: (f32, f32), accent: Color) {
    let unit = w.weather.unit;
    let seen = |x: f32, y: f32, r: f32| x + r > at.0 && x - r < at.0 + size.0 && y + r > at.1 && y - r < at.1 + size.1;
    let to = |x: f32, y: f32| (x - at.0, y - at.1);
    for l in &w.ledges {
        heap(d, l, at, size, unit);
    }
    for b in w.balls.iter().filter(|b| seen(b.x, b.y, b.r)) {
        ball(d, b, to(b.x, b.y), unit);
    }
    let pointer = to(w.pointer().0, w.pointer().1);
    for m in &w.men {
        let tall: f32 = m.r.iter().sum::<f32>() * 2.6;
        if seen(m.x, m.y, tall) {
            man(d, m, at, pointer, unit, accent);
        }
    }
    for h in w.hats.iter().filter(|h| seen(h.x, h.y, 3.0 * h.r)) {
        flying(d, h, to(h.x, h.y), accent);
    }
    // In front of everything: it is closer.
    for f in w.flakes.iter().filter(|f| seen(f.x, f.y, f.r)) {
        let (x, y) = to(f.x, f.y);
        if f.loose {
            d.flake((x, y), (f.r, f.r), Color::rgba(0.97, 0.99, 1.0, 0.96), 0.35, None, 0.9);
            continue;
        }
        let crystal = f.r > 3.1 * unit;
        let ink = Color::rgba(0.97, 0.985, 1.0, 0.42 + 0.5 * f.near);
        let r = if crystal { f.r * 1.5 } else { f.r + 0.4 };
        // They turn as they come down.
        let turn = crystal.then_some(f.x * 0.011 + f.y * 0.013);
        d.flake((x, y), (r, r), ink, 0.95 - 0.45 * f.near, turn, 0.8);
    }
}

fn heap(d: &mut Draw, l: &Ledge, at: (f32, f32), size: (f32, f32), unit: f32) {
    let (step, n) = (l.step(), l.depth.len());
    if l.y < at.1 - 12.0 || l.y > at.1 + size.1 + l.depth.iter().fold(0.0, |a: f32, b| a.max(*b)) {
        return;
    }
    let deep = |i: isize| if i < 0 || i >= n as isize { 0.0 } else { l.depth[i as usize] };
    // Between the middles of two columns. It starts and ends at nothing on a window, and goes on past the edge of a monitor.
    let ends = |i: isize| if l.ground { deep(i.clamp(0, n as isize - 1)) } else { deep(i) };
    let slope = |i: isize| (ends(i + 1) - ends(i - 1)) * 0.5;
    for i in -1..n as isize {
        let x = l.x + (i as f32 + 0.5) * step - at.0;
        let (a, b) = (ends(i), ends(i + 1));
        if x + step < 0.0 || x > size.0 || a.max(b) < 0.4 {
            continue;
        }
        d.pile((x, l.y - at.1, step), [a, b], [slope(i), slope(i + 1)], unit, at.0);
    }
}

fn ball(d: &mut Draw, b: &Ball, (x, y): (f32, f32), unit: f32) {
    d.flake((x, y + b.r * 0.96), (b.r * 1.05, b.r * 0.22), Color::BLACK.alpha(0.20), 1.0, None, 0.0);
    d.snowball((x, y), b.r, b.angle, b.id, unit);
}

/// Somebody, who watches the pointer and waves now and then.
fn man(d: &mut Draw, m: &Man, at: (f32, f32), pointer: (f32, f32), unit: f32, accent: Color) {
    let all: Vec<(f32, f32, f32)> = m.circles().into_iter().map(|(x, y, r)| (x - at.0, y - at.1, r)).collect();
    let (Some(&base), Some(&(hx, hy, r))) = (all.first(), all.last()) else { return };
    let (sin, cos) = m.lean().sin_cos();
    // From a point: so far to the right, and so far up, as it stands.
    let from = |(x, y): (f32, f32), side: f32, up: f32| (x + cos * side + sin * up, y + sin * side - cos * up);
    // What it wears comes one thing after the other.
    let there = |after: f32| {
        let t = ((m.age - after) / 0.30).clamp(0.0, 1.0);
        1.0 + 2.2 * (t - 1.0).powi(3) + 1.2 * (t - 1.0).powi(2)
    };
    let two = |c: (u32, u32)| [Color::hex(c.0), Color::hex(c.1)];

    d.flake((m.x - at.0, base.1 + base.2 * 0.95), (base.2 * 1.15, base.2 * 0.24), Color::BLACK.alpha(0.24), 1.0, None, 0.0);
    // Arms, stuck in the ball below the head.
    let chest = all[all.len().saturating_sub(2)];
    let k = there(0.15);
    if k > 0.01 {
        let close = (pointer.0 - hx).hypot(pointer.1 - hy) < 5.0 * r;
        let waves = if close || m.age % 11.0 < 1.6 { (m.age * 11.0).sin() * 0.28 + 0.55 } else { 0.0 };
        for side in [-1.0, 1.0] {
            let rise = 0.45 + if side > 0.0 { waves } else { 0.08 * (m.age * 1.3).sin() } - m.lean() * side * 0.8;
            let shoulder = from((chest.0, chest.1), side * chest.2 * 0.72, chest.2 * 0.30);
            let reach = |far: f32, turn: f32| from(shoulder, side * far * (rise + turn).cos(), far * (rise + turn).sin());
            let (long, thick) = (chest.2 * 1.18 * k, (chest.2 * 0.055).max(1.1 * unit));
            let hand = reach(long, 0.0);
            d.bone(shoulder, hand, (thick, thick * 0.7), two(WOOD), false);
            let knot = reach(long * 0.72, 0.0);
            for turn in [0.75f32, -0.6] {
                let (a, far) = (rise + turn, long * 0.26);
                d.bone(knot, from(knot, side * far * a.cos(), far * a.sin()), (thick * 0.7, thick * 0.45), two(WOOD), false);
            }
        }
    }
    for (i, (x, y, r)) in all.iter().enumerate() {
        d.snowball((*x, *y), *r, m.lean() * 0.5, m.id + i as u32 * 7, unit);
    }
    // Buttons.
    let k = there(0.30);
    for up in [0.42, 0.06, -0.30] {
        let p = from((chest.0, chest.1), 0.0, chest.2 * up);
        d.bone(p, p, (chest.2 * 0.065 * k, chest.2 * 0.065 * k), [COAL; 2], false);
    }

    // The scarf, and its end that swings.
    let k = there(0.62);
    if k > 0.01 {
        let head = (hx, hy);
        let (deep, cloth) = (accent.mix(Color::BLACK, 0.26), accent);
        let (l, c, e) = (from(head, -0.66 * r * k, -0.66 * r), from(head, 0.0, -0.90 * r), from(head, 0.66 * r * k, -0.66 * r));
        let swing = -m.lean() * 1.4 + 0.06 * (m.age * 1.7).sin();
        let knot = from(head, 0.34 * r, -0.80 * r);
        let end = (knot.0 + (0.12 + swing) * r, knot.1 + 0.86 * r * k);
        d.bone(knot, end, (r * 0.15, r * 0.19), [deep, cloth], true);
        let stripe = (knot.0 + (end.0 - knot.0) * 0.80, knot.1 + (end.1 - knot.1) * 0.80);
        d.bone(stripe, (stripe.0 + (end.0 - knot.0) * 0.09, stripe.1 + 0.08 * r), (r * 0.185, r * 0.187), [Color::WHITE; 2], true);
        d.bone(l, c, (r * 0.155, r * 0.185), [deep, cloth], false);
        d.bone(c, e, (r * 0.185, r * 0.155), [cloth, deep], false);
        d.bone(knot, knot, (r * 0.20, r * 0.20), [cloth.mix(Color::WHITE, 0.08); 2], false);
    }

    // The face turns to where the pointer is.
    let (dx, dy) = (pointer.0 - hx, pointer.1 - hy);
    let far = dx.hypot(dy).max(1.0);
    let k = (far / (4.0 * r)).min(1.0) * 0.17 * r;
    let (dx, dy) = (dx / far * k, dy / far * k);
    let look = (hx + dx, hy + dy);
    let k = there(0.42);
    let hurt = m.ouch > 0.05;
    let blinks = (m.age + m.id as f32 * 0.7) % 4.3 < 0.13;
    for side in [-1.0, 1.0] {
        let eye = from(look, side * 0.31 * r, 0.20 * r);
        let big = 0.095 * r * k;
        if hurt {
            // Shut tight.
            for up in [-1.0, 1.0] {
                let (a, b) = (from(eye, -side * 0.10 * r, 0.0), from(eye, side * 0.10 * r, up * 0.10 * r));
                d.bone(a, b, (big * 0.45, big * 0.45), [COAL; 2], false);
            }
        } else if blinks {
            d.bone(from(eye, -big, 0.0), from(eye, big, 0.0), (big * 0.3, big * 0.3), [COAL; 2], false);
        } else {
            d.bone(eye, eye, (big, big), [COAL; 2], false);
            let light = from(eye, -0.30 * big, 0.35 * big);
            d.bone(light, light, (big * 0.28, big * 0.28), [Color::WHITE.alpha(0.9); 2], false);
        }
        let cheek = from(look, side * 0.52 * r, -0.10 * r);
        d.flake(cheek, (0.20 * r * k, 0.15 * r * k), Color::hex(0xff7a86).alpha(0.32), 1.0, None, 0.0);
    }
    if hurt {
        let o = from(look, 0.0, -0.44 * r);
        d.bone(o, o, (0.10 * r * k, 0.10 * r * k), [COAL; 2], false);
    } else {
        for i in -2..=2 {
            let a = i as f32 * 0.36;
            let p = from(look, a.sin() * 0.46 * r, 0.02 * r - a.cos() * 0.46 * r);
            d.bone(p, p, (0.045 * r * k, 0.045 * r * k), [COAL; 2], false);
        }
    }
    let k = there(0.52);
    let nose = from(look, 0.0, 0.02 * r);
    let side = (dx / (0.17 * r)).clamp(-1.0, 1.0);
    let tip = from(nose, (0.30 + 0.42 * side.abs()) * r * k * if side < 0.0 { -1.0 } else { 1.0 }, -0.12 * r - dy * 0.9);
    d.bone(nose, tip, (0.125 * r * k, 0.022 * r), two(CARROT), false);

    if m.hat() {
        let drop = (1.0 - ((m.age - 0.78) / 0.28).clamp(0.0, 1.0)).powi(2) * 2.4 * r;
        if m.age > 0.78 {
            hat(d, from((hx + dx * 0.4, hy), 0.0, 0.74 * r + drop), r, m.lean() - 0.10, accent);
        }
    }
}

/// Its brim is at `p`.
fn hat(d: &mut Draw, p: (f32, f32), r: f32, turn: f32, accent: Color) {
    let (sin, cos) = turn.sin_cos();
    let at = |side: f32, up: f32| (p.0 + (cos * side + sin * up) * r, p.1 + (sin * side - cos * up) * r);
    let felt = [Color::hex(FELT.0), Color::hex(FELT.1)];
    d.bone(at(0.0, 0.0), at(0.0, 0.80), (0.50 * r, 0.55 * r), felt, true);
    d.bone(at(0.0, 0.06), at(0.0, 0.24), (0.505 * r, 0.515 * r), [accent.mix(Color::BLACK, 0.15), accent], true);
    d.bone(at(-0.78, 0.0), at(0.78, 0.0), (0.075 * r, 0.075 * r), [felt[1], felt[0]], false);
}

fn flying(d: &mut Draw, h: &Hat, p: (f32, f32), accent: Color) {
    hat(d, (p.0, p.1 - 0.05 * h.r), h.r, if h.resting() { 0.0 } else { h.age * 7.0 }, accent);
}
