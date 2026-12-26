//! Where a window goes when it is asked to share the screen.

/// Left, top, right, bottom, in pixels.
pub type Area = [i32; 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tile {
    Left,
    Right,
    /// Thirds are for wide screens, where halves are too wide to read.
    FirstThird,
    MiddleThird,
    LastThird,
    /// Centred, at a comfortable width.
    Center,
}

/// Wide enough for thirds to make sense.
pub fn is_wide(w: i32, h: i32) -> bool {
    w as f32 / h.max(1) as f32 > 2.0
}

pub fn tile(a: Area, t: Tile) -> Area {
    let [l, top, r, b] = a;
    let w = r - l;
    // Neighbours share the same edge, whatever the rounding.
    let at = |n: i32, of: i32| l + (w as i64 * n as i64 / of as i64) as i32;
    match t {
        Tile::Left => [l, top, at(1, 2), b],
        Tile::Right => [at(1, 2), top, r, b],
        Tile::FirstThird => [l, top, at(1, 3), b],
        Tile::MiddleThird => [at(1, 3), top, at(2, 3), b],
        Tile::LastThird => [at(2, 3), top, r, b],
        Tile::Center => {
            let h = b - top;
            // The width of an ordinary screen as tall as this one.
            let cw = (h as i64 * 14 / 9).min(w as i64 * 9 / 10) as i32;
            let x = l + (w - cw) / 2;
            [x, top, x + cw, b]
        }
    }
}

/// Moves a window from one screen to another, keeping its relative place and size.
pub fn carry(window: Area, from: Area, to: Area) -> Area {
    let map = |v: i32, a: (i32, i32), b: (i32, i32)| {
        let k = (v - a.0) as f64 / (a.1 - a.0).max(1) as f64;
        b.0 + (k * (b.1 - b.0) as f64).round() as i32
    };
    let x = |v| map(v, (from[0], from[2]), (to[0], to[2]));
    let y = |v| map(v, (from[1], from[3]), (to[1], to[3]));
    let (w, h) = ((x(window[2]) - x(window[0])).min(to[2] - to[0]), (y(window[3]) - y(window[1])).min(to[3] - to[1]));
    // Never beyond an edge, even if it was on the old screen.
    let l = x(window[0]).clamp(to[0], to[2] - w);
    let t = y(window[1]).clamp(to[1], to[3] - h);
    [l, t, l + w, t + h]
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: Area = [-3440, 30, 0, 1396];

    #[test]
    fn thirds_cover_the_screen_without_gaps() {
        let [a, b, c] = [Tile::FirstThird, Tile::MiddleThird, Tile::LastThird].map(|t| tile(WIDE, t));
        assert_eq!((a[0], a[2], b[2], c[2]), (WIDE[0], b[0], c[0], WIDE[2]));
        assert_eq!(tile(WIDE, Tile::Left)[2], tile(WIDE, Tile::Right)[0]);
    }

    #[test]
    fn center_is_centred() {
        let c = tile(WIDE, Tile::Center);
        assert!((c[0] - WIDE[0] - (WIDE[2] - c[2])).abs() <= 1 && c[2] - c[0] < 2200);
    }

    #[test]
    fn carried_windows_stay_on_the_new_screen() {
        let small = [0, 0, 1280, 720];
        assert_eq!(carry(WIDE, WIDE, small), small);
        let c = carry([-3600, 0, -2000, 1000], WIDE, small);
        assert!(c[0] >= 0 && c[1] >= 0 && c[2] <= 1280 && c[3] <= 720, "{c:?}");
    }

    #[test]
    fn only_wide_screens_are_wide() {
        assert!(is_wide(3440, 1440) && is_wide(5120, 1440) && !is_wide(1920, 1080) && !is_wide(1080, 1920));
    }
}
