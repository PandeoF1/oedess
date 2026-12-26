//! Springs solved in closed form: the result does not depend on the frame rate, and a long frame cannot blow up.

/// A damped spring chasing `target`.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    /// Seconds the motion takes to feel settled.
    pub response: f32,
    /// 1 = no overshoot, lower = bouncier.
    pub damping: f32,
}

impl Spring {
    pub const fn new(value: f32, response: f32, damping: f32) -> Self {
        Self { value, velocity: 0.0, target: value, response, damping }
    }

    /// Quick and precise: hover, press, magnification.
    pub const fn snappy(value: f32) -> Self {
        Self::new(value, 0.22, 1.0)
    }

    /// Default for things that move or resize.
    pub const fn smooth(value: f32) -> Self {
        Self::new(value, 0.36, 0.9)
    }

    /// A little life: popups, new icons.
    pub const fn bouncy(value: f32) -> Self {
        Self::new(value, 0.42, 0.72)
    }

    pub fn jump(&mut self, v: f32) {
        (self.value, self.target, self.velocity) = (v, v, 0.0);
    }

    pub fn settled(&self) -> bool {
        (self.value - self.target).abs() < 0.0015 && self.velocity.abs() < 0.02
    }

    /// Advances by `dt` seconds; returns true while still moving.
    pub fn step(&mut self, dt: f32) -> bool {
        if self.settled() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        let w = std::f32::consts::TAU / self.response.max(0.01);
        let z = self.damping.clamp(0.05, 1.0);
        let (x0, v0) = (self.value - self.target, self.velocity);
        let e = (-z * w * dt).exp();
        let (x, v) = if z >= 0.999 {
            let c = v0 + w * x0;
            ((x0 + c * dt) * e, (v0 - w * c * dt) * e)
        } else {
            let wd = w * (1.0 - z * z).sqrt();
            let (s, c) = (wd * dt).sin_cos();
            let b = (v0 + z * w * x0) / wd;
            ((x0 * c + b * s) * e, (v0 * c - (z * w * b + wd * x0) * s) * e)
        };
        self.value = self.target + x;
        self.velocity = v;
        true
    }
}

/// Height (0..=1) of an icon `t` seconds into its launch bounce, or `None` once it has landed for good.
pub fn launch_bounce(t: f32, bounces: u32) -> Option<f32> {
    const PERIOD: f32 = 0.62;
    let n = t / PERIOD;
    if n >= bounces as f32 {
        return None;
    }
    let p = n.fract();
    Some(4.0 * p * (1.0 - p))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(mut s: Spring, dt: f32, total: f32) -> f32 {
        for _ in 0..(total / dt).round() as u32 {
            s.step(dt);
        }
        s.value
    }

    #[test]
    fn frame_rate_does_not_change_the_motion() {
        for proto in [Spring::snappy(0.0), Spring::smooth(0.0), Spring::bouncy(0.0)] {
            let s = Spring { target: 1.0, ..proto };
            let (a, b) = (run(s, 1.0 / 240.0, 0.1), run(s, 1.0 / 60.0, 0.1));
            assert!((a - b).abs() < 1e-3, "{a} vs {b}");
        }
    }

    #[test]
    fn settles_exactly_and_stops_asking_for_frames() {
        let mut s = Spring { target: 1.0, ..Spring::bouncy(0.0) };
        let frames = (0..600).take_while(|_| s.step(1.0 / 60.0)).count();
        assert!(frames < 120, "still moving after {frames} frames");
        assert_eq!(s.value, 1.0);
    }

    #[test]
    fn a_long_stall_is_harmless() {
        let mut s = Spring { target: 1.0, ..Spring::bouncy(0.0) };
        s.step(10.0);
        assert!((s.value - 1.0).abs() < 1e-3);
    }

    #[test]
    fn critically_damped_never_overshoots() {
        let mut s = Spring { target: 1.0, ..Spring::snappy(0.0) };
        while s.step(1.0 / 120.0) {
            assert!(s.value <= 1.0 + 1e-4);
        }
    }

    #[test]
    fn bounce_starts_and_ends_on_the_ground() {
        assert_eq!(launch_bounce(0.0, 3), Some(0.0));
        assert!(launch_bounce(0.31, 3).unwrap() > 0.99);
        assert_eq!(launch_bounce(2.0, 3), None);
    }
}
