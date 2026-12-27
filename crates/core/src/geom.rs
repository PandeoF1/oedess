/// Axis-aligned rectangle. Units are whatever the caller works in (device-independent or physical pixels).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w * 0.5, self.y + self.h * 0.5)
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// Shrinks every side by `d` (grows when negative).
    pub fn inset(&self, d: f32) -> Self {
        Self::new(self.x + d, self.y + d, (self.w - 2.0 * d).max(0.0), (self.h - 2.0 * d).max(0.0))
    }

    pub fn inset_xy(&self, dx: f32, dy: f32) -> Self {
        Self::new(self.x + dx, self.y + dy, (self.w - 2.0 * dx).max(0.0), (self.h - 2.0 * dy).max(0.0))
    }

    pub fn translate(&self, dx: f32, dy: f32) -> Self {
        Self::new(self.x + dx, self.y + dy, self.w, self.h)
    }

    /// Part of the way to another one.
    pub fn toward(&self, o: &Rect, k: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * k;
        Self { x: mix(self.x, o.x), y: mix(self.y, o.y), w: mix(self.w, o.w), h: mix(self.h, o.h) }
    }

    pub fn scale(&self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.w * s, self.h * s)
    }

    pub fn intersects(&self, o: &Rect) -> bool {
        self.x < o.right() && o.x < self.right() && self.y < o.bottom() && o.y < self.bottom()
    }

    pub fn union(&self, o: &Rect) -> Self {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Self::new(x, y, self.right().max(o.right()) - x, self.bottom().max(o.bottom()) - y)
    }
}

/// How steep a curve is at a point, from the climbs before and after it: smooth, and never past the points themselves.
pub fn slope(before: f32, after: f32) -> f32 {
    if before * after <= 0.0 { 0.0 } else { 2.0 * before * after / (before + after) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_stays_between_its_points() {
        let points = [0.0f32, 0.1, 0.9, 1.0, 1.0, 0.2, 0.0, 0.7];
        let at = |i: isize| points[i.clamp(0, 7) as usize];
        let steep = |i: isize| slope(at(i) - at(i - 1), at(i + 1) - at(i));
        // Flat on a summit, but not on the way up.
        assert!(steep(3) == 0.0 && steep(6) == 0.0 && steep(1) > 0.0 && steep(5) < 0.0);
        for i in 0..7 {
            let (a, b, low, high) = (at(i), at(i + 1), at(i).min(at(i + 1)), at(i).max(at(i + 1)));
            for t in (0..=20).map(|t| t as f32 / 20.0) {
                let u = 1.0 - t;
                let y = u * u * (1.0 + 2.0 * t) * a + t * t * (1.0 + 2.0 * u) * b + t * u * (u * steep(i) - t * steep(i + 1));
                assert!((low - 1e-5..=high + 1e-5).contains(&y), "{i} {t} {y}");
            }
        }
    }
}
