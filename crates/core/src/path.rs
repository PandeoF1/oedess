//! A small SVG path reader, enough for the built-in icon set: `M L H V C Q A Z`, absolute and relative.
//!
//! Arcs must be circular; they come out as cubic curves, so the renderer only has to know lines and Béziers.

use std::f32::consts::{FRAC_PI_2, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    Cubic([f32; 6]),
    Quad([f32; 4]),
    Close,
}

struct Scan<'a> {
    s: &'a [u8],
    i: usize,
}

impl Scan<'_> {
    fn skip(&mut self) {
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_whitespace() || *c == b',') {
            self.i += 1;
        }
    }

    fn number(&mut self) -> Option<f32> {
        self.skip();
        let start = self.i;
        let mut dot = false;
        while let Some(&c) = self.s.get(self.i) {
            match c {
                b'-' | b'+' if self.i == start => {}
                b'.' if !dot => dot = true,
                b'0'..=b'9' => {}
                _ => break,
            }
            self.i += 1;
        }
        std::str::from_utf8(&self.s[start..self.i]).ok()?.parse().ok()
    }

    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let c = *self.s.get(self.i)?;
        self.i += 1;
        matches!(c, b'0' | b'1').then_some(c == b'1')
    }
}

/// Returns `None` on malformed input.
pub fn parse(d: &str) -> Option<Vec<Seg>> {
    let mut sc = Scan { s: d.as_bytes(), i: 0 };
    let mut out = Vec::new();
    let (mut x, mut y, mut sx, mut sy) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut cmd = 0u8;
    loop {
        sc.skip();
        let Some(&c) = sc.s.get(sc.i) else { break };
        if c.is_ascii_alphabetic() {
            cmd = c;
            sc.i += 1;
        } else if cmd == 0 || cmd.eq_ignore_ascii_case(&b'z') {
            return None;
        }
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
        match cmd.to_ascii_uppercase() {
            b'M' => {
                (x, y) = (sc.number()? + ox, sc.number()? + oy);
                (sx, sy) = (x, y);
                out.push(Seg::Move(x, y));
                cmd = if rel { b'l' } else { b'L' };
            }
            b'L' => {
                (x, y) = (sc.number()? + ox, sc.number()? + oy);
                out.push(Seg::Line(x, y));
            }
            b'H' => {
                x = sc.number()? + ox;
                out.push(Seg::Line(x, y));
            }
            b'V' => {
                y = sc.number()? + oy;
                out.push(Seg::Line(x, y));
            }
            b'C' => {
                let mut p = [0.0; 6];
                for (i, v) in p.iter_mut().enumerate() {
                    *v = sc.number()? + if i % 2 == 0 { ox } else { oy };
                }
                (x, y) = (p[4], p[5]);
                out.push(Seg::Cubic(p));
            }
            b'Q' => {
                let mut p = [0.0; 4];
                for (i, v) in p.iter_mut().enumerate() {
                    *v = sc.number()? + if i % 2 == 0 { ox } else { oy };
                }
                (x, y) = (p[2], p[3]);
                out.push(Seg::Quad(p));
            }
            b'A' => {
                let r = sc.number()?;
                let (_ry, _rot) = (sc.number()?, sc.number()?);
                let (large, sweep) = (sc.flag()?, sc.flag()?);
                let from = (x, y);
                (x, y) = (sc.number()? + ox, sc.number()? + oy);
                arc(from, (x, y), r, large, sweep, &mut out);
            }
            b'Z' => {
                (x, y) = (sx, sy);
                out.push(Seg::Close);
            }
            _ => return None,
        }
    }
    Some(out)
}

fn arc(from: (f32, f32), to: (f32, f32), r: f32, large: bool, sweep: bool, out: &mut Vec<Seg>) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let chord = dx.hypot(dy);
    if chord < 1e-6 {
        return;
    }
    // Too small a radius is scaled up, as the SVG specification asks.
    let r = r.abs().max(chord * 0.5);
    let h = (r * r - chord * chord * 0.25).max(0.0).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let (cx, cy) = ((from.0 + to.0) * 0.5 - dy / chord * h, (from.1 + to.1) * 0.5 + dx / chord * h);
    let start = (from.1 - cy).atan2(from.0 - cx);
    let mut turn = (to.1 - cy).atan2(to.0 - cx) - start;
    if sweep && turn < 0.0 {
        turn += TAU;
    } else if !sweep && turn > 0.0 {
        turn -= TAU;
    }
    let n = (turn.abs() / FRAC_PI_2 - 1e-3).ceil().max(1.0);
    let step = turn / n;
    let k = 4.0 / 3.0 * (step * 0.25).tan() * r;
    for i in 0..n as usize {
        let (s0, c0) = (start + step * i as f32).sin_cos();
        let (s1, c1) = (start + step * (i + 1) as f32).sin_cos();
        let (x0, y0, x1, y1) = (cx + r * c0, cy + r * s0, cx + r * c1, cy + r * s1);
        out.push(Seg::Cubic([x0 - k * s0, y0 + k * c0, x1 + k * s1, y1 - k * c1, x1, y1]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_relative_and_compact_syntax() {
        let p = parse("M2 3l4-1h2v.5a2 2 0 012 2z").unwrap();
        assert_eq!(p[0], Seg::Move(2.0, 3.0));
        assert_eq!(p[1], Seg::Line(6.0, 2.0));
        assert_eq!(p[2], Seg::Line(8.0, 2.0));
        assert_eq!(p[3], Seg::Line(8.0, 2.5));
        assert!(matches!(p[4], Seg::Cubic([.., x, y]) if (x - 10.0).abs() < 1e-4 && (y - 4.5).abs() < 1e-4));
        assert_eq!(p[5], Seg::Close);
    }

    #[test]
    fn arcs_stay_on_their_circle() {
        // Three quarters of a circle of radius 5 around the origin, then the short way back.
        for (d, turns) in [("M5 0A5 5 0 1 1 0 -5", 3), ("M5 0A5 5 0 0 0 0 -5", 1)] {
            let p = parse(d).unwrap();
            assert_eq!(p.len() - 1, turns, "{d}");
            let mut from = (5.0f32, 0.0f32);
            for s in &p[1..] {
                let Seg::Cubic(c) = s else { panic!() };
                let mid = |a: f32, b: f32, c: f32, d: f32| (a + 3.0 * b + 3.0 * c + d) / 8.0;
                let m = (mid(from.0, c[0], c[2], c[4]), mid(from.1, c[1], c[3], c[5]));
                assert!((m.0.hypot(m.1) - 5.0).abs() < 0.01, "{d}: {m:?}");
                from = (c[4], c[5]);
            }
            assert!((from.0).abs() < 1e-4 && (from.1 + 5.0).abs() < 1e-4);
        }
    }

    #[test]
    fn rejects_garbage_without_panicking() {
        for bad in ["3 4", "M", "M1", "X1 2", "M1 2 L", "z1 2", "M1 2 A1 1 0 5 1 2 2"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert_eq!(parse(""), Some(vec![]));
    }
}
