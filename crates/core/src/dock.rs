//! Dock geometry.
//!
//! Magnification is a continuous warp of the horizontal axis, not a per-icon scale: the point under the cursor never
//! moves, and every icon edge is displaced by the integral of the scale between the cursor and that edge. That is what
//! keeps the wave free of jitter when the pointer crosses from one icon to the next.

use std::f32::consts::PI;

#[derive(Clone, Copy, Debug)]
pub struct Wave {
    /// Extra scale right under the cursor (0.6 = 160 %). Already multiplied by the hover amount.
    pub gain: f32,
    /// Distance over which the effect fades to nothing.
    pub reach: f32,
    pub cursor: f32,
}

impl Wave {
    pub const NONE: Self = Self { gain: 0.0, reach: 1.0, cursor: 0.0 };

    /// Where the resting coordinate `x` lands once the wave is applied.
    pub fn warp(&self, x: f32) -> f32 {
        let d = x - self.cursor;
        let (a, r) = (d.abs(), self.reach.max(1.0));
        // Integral of 1 + gain * cos^2(pi t / 2r) from 0 to a.
        let extra = if a < r { a * 0.5 + r / (2.0 * PI) * (PI * a / r).sin() } else { r * 0.5 };
        self.cursor + d.signum() * (a + self.gain * extra)
    }
}

/// Horizontal extent of one dock item after layout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub x: f32,
    pub w: f32,
}

impl Slot {
    pub fn center(&self) -> f32 {
        self.x + self.w * 0.5
    }
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub slots: Vec<Slot>,
    pub left: f32,
    pub right: f32,
}

/// Total width of the items at rest, gaps included.
pub fn rest_width(widths: &[f32], gap: f32) -> f32 {
    // A slot that is still appearing brings its gap in proportionally, so nothing jumps by a gap at the end.
    widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32
}

/// Lays out items of the given resting `widths`, centred on `center`, then applies the wave.
pub fn layout(widths: &[f32], gap: f32, center: f32, wave: Wave, out: &mut Layout) {
    let total = rest_width(widths, gap);
    let mut x = center - total * 0.5;
    out.left = wave.warp(x);
    out.right = wave.warp(x + total);
    out.slots.clear();
    for w in widths {
        let (a, b) = (wave.warp(x), wave.warp(x + w));
        out.slots.push(Slot { x: a, w: b - a });
        x += w + gap;
    }
}

/// Index of the slot under `x`; the gaps belong to the nearest slot so that there is no dead zone between icons.
pub fn hit(layout: &Layout, x: f32) -> Option<usize> {
    if layout.slots.is_empty() || x < layout.left || x > layout.right {
        return None;
    }
    let dist = |s: &Slot| (x - s.x - s.w).max(s.x - x).max(0.0);
    (0..layout.slots.len()).min_by(|&a, &b| dist(&layout.slots[a]).total_cmp(&dist(&layout.slots[b])))
}

/// Largest icon size that keeps `count` icons (plus `fixed` pixels of padding and separators) within `available`.
pub fn fit_icon(size: f32, gap: f32, count: usize, fixed: f32, available: f32) -> f32 {
    let n = count.max(1) as f32;
    size.min((available - fixed - gap * (n - 1.0)) / n).max(16.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wave(cursor: f32) -> Wave {
        Wave { gain: 0.7, reach: 150.0, cursor }
    }

    fn lay(widths: &[f32], w: Wave) -> Layout {
        let mut l = Layout::default();
        layout(widths, 8.0, 500.0, w, &mut l);
        l
    }

    #[test]
    fn at_rest_items_are_centred_and_evenly_spaced() {
        let l = lay(&[50.0; 5], Wave::NONE);
        assert!((l.left - (500.0 - 141.0)).abs() < 1e-3 && (l.right - 641.0).abs() < 1e-3);
        for p in l.slots.windows(2) {
            assert!((p[1].x - p[0].x - 58.0).abs() < 1e-3);
        }
    }

    #[test]
    fn the_point_under_the_cursor_never_moves() {
        for c in [360.0, 431.5, 500.0, 640.0] {
            assert_eq!(wave(c).warp(c), c);
        }
    }

    #[test]
    fn items_never_overlap_and_grow_at_most_by_the_gain() {
        let mut c = 359.0;
        while c < 641.0 {
            let l = lay(&[50.0; 5], wave(c));
            for p in l.slots.windows(2) {
                assert!(p[0].x + p[0].w < p[1].x);
            }
            assert!(l.slots.iter().all(|s| s.w >= 49.99 && s.w <= 85.01));
            c += 0.5;
        }
    }

    #[test]
    fn moving_the_cursor_one_pixel_moves_edges_smoothly() {
        let mut c = 359.0;
        while c < 640.0 {
            let (a, b) = (lay(&[50.0; 5], wave(c)), lay(&[50.0; 5], wave(c + 1.0)));
            for (s, t) in a.slots.iter().zip(&b.slots) {
                assert!((s.x - t.x).abs() <= 0.71, "jump of {}", (s.x - t.x).abs());
            }
            c += 1.0;
        }
    }

    #[test]
    fn every_pixel_of_the_dock_hits_something() {
        let l = lay(&[50.0, 1.0, 50.0], wave(480.0));
        let mut x = l.left;
        while x <= l.right {
            assert!(hit(&l, x).is_some());
            x += 0.5;
        }
        assert_eq!(hit(&l, l.left - 1.0), None);
        assert_eq!(hit(&Layout::default(), 0.0), None);
    }

    #[test]
    fn icons_shrink_to_fit_a_small_screen() {
        assert_eq!(fit_icon(52.0, 8.0, 10, 40.0, 1900.0), 52.0);
        let s = fit_icon(52.0, 8.0, 40, 40.0, 1300.0);
        assert!(s < 52.0 && 40.0 * s + 39.0 * 8.0 + 40.0 <= 1300.5);
    }
}
