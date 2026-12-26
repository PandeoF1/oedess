//! Looks at the pixels of an application icon to decide how to present it.

use crate::color::Color;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IconShape {
    /// The icon already fills a square or a squircle: it needs no tile behind it.
    pub full_bleed: bool,
    /// Visible part, as fractions of the picture (x, y, w, h); always square.
    pub crop: [f32; 4],
    /// Colour along the border of a full-bleed icon, which is the colour of its own tile.
    pub edge: Color,
    /// Mean lightness of the visible pixels.
    pub lightness: f32,
    /// Shares of the outline that are near white and near black.
    pub outline: (f32, f32),
}

impl IconShape {
    /// A white symbol on light glass, or a black one on dark glass: made for another background. It may well carry a
    /// coloured badge.
    pub fn lost_on(&self, dark: bool) -> bool {
        !self.full_bleed && 0.35 < if dark { self.outline.1 } else { self.outline.0 }
    }
}

/// `px` is premultiplied BGRA, `size` x `size`.
pub fn analyze(px: &[u8], size: usize) -> IconShape {
    let alpha = |x: usize, y: usize| px[(y * size + x) * 4 + 3];
    let (mut x0, mut y0, mut x1, mut y1) = (size, size, 0, 0);
    let (mut opaque, mut weight, mut light) = (0usize, 0.0f32, 0.0f32);
    let (mut rim, mut white, mut black) = (0.0f32, 0.0f32, 0.0f32);
    for y in 0..size {
        for x in 0..size {
            let a = alpha(x, y);
            if a > 24 {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
            opaque += (a > 200) as usize;
            let p = &px[(y * size + x) * 4..][..4];
            weight += a as f32;
            let l = 0.0722 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.2126 * p[2] as f32;
            light += l;
            let chroma = p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]);
            let clear = |x: usize, y: usize| x >= size || y >= size || alpha(x, y) <= 24;
            if a > 24 && (clear(x.wrapping_sub(1), y) || clear(x + 1, y) || clear(x, y.wrapping_sub(1)) || clear(x, y + 1)) {
                let gray = chroma as f32 <= 0.12 * a as f32;
                rim += 1.0;
                white += (gray && l > 0.7 * a as f32) as u8 as f32;
                black += (gray && l < 0.3 * a as f32) as u8 as f32;
            }
        }
    }
    if x1 <= x0 {
        let crop = [0.0, 0.0, 1.0, 1.0];
        return IconShape { full_bleed: false, crop, edge: Color::CLEAR, lightness: 0.5, outline: (0.0, 0.0) };
    }
    let (w, h) = (x1 - x0, y1 - y0);
    let coverage = opaque as f32 / (w * h) as f32;
    let aspect = w as f32 / h as f32;
    // A disc covers 79 % of its box and a squircle about 95 %.
    let full_bleed = coverage > 0.87 && (0.9..1.12).contains(&aspect);

    // Border colour: the middle half of each side, two pixels in, where neither corners nor antialiasing interfere.
    let (mut sum, mut n) = ([0.0f32; 3], 0.0f32);
    let mut take = |x: usize, y: usize| {
        let p = &px[(y * size + x) * 4..][..4];
        if p[3] > 200 {
            for (s, v) in sum.iter_mut().zip([p[2], p[1], p[0]]) {
                *s += v as f32 / p[3] as f32;
            }
            n += 1.0;
        }
    };
    let depth = (w.min(h) / 24).max(1);
    for x in x0 + w / 4..x1 - w / 4 {
        take(x, (y0 + depth).min(size - 1));
        take(x, y1.saturating_sub(1 + depth));
    }
    for y in y0 + h / 4..y1 - h / 4 {
        take((x0 + depth).min(size - 1), y);
        take(x1.saturating_sub(1 + depth), y);
    }
    let edge = if n > 0.0 { Color::rgba(sum[0] / n, sum[1] / n, sum[2] / n, 1.0) } else { Color::CLEAR };

    // Square crop around the visible part, so that icons with generous margins do not look smaller than the others.
    let side = w.max(h) as f32;
    let (cx, cy) = ((x0 + x1) as f32 * 0.5, (y0 + y1) as f32 * 0.5);
    let s = size as f32;
    IconShape {
        full_bleed,
        crop: [(cx - side * 0.5) / s, (cy - side * 0.5) / s, side / s, side / s],
        edge,
        lightness: if weight > 0.0 { light / weight } else { 0.5 },
        outline: (white / rim.max(1.0), black / rim.max(1.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(size: usize, f: impl Fn(f32, f32) -> Option<[u8; 3]>) -> Vec<u8> {
        let mut px = vec![0; size * size * 4];
        for y in 0..size {
            for x in 0..size {
                let (u, v) = ((x as f32 + 0.5) / size as f32, (y as f32 + 0.5) / size as f32);
                if let Some([r, g, b]) = f(u, v) {
                    px[(y * size + x) * 4..][..4].copy_from_slice(&[b, g, r, 255]);
                }
            }
        }
        px
    }

    #[test]
    fn a_coloured_tile_is_recognised_with_its_colour() {
        let px = draw(64, |x, y| Some(if (x - 0.5).hypot(y - 0.5) < 0.2 { [255; 3] } else { [88, 101, 242] }));
        let s = analyze(&px, 64);
        assert!(s.full_bleed);
        assert!((s.edge.b - 242.0 / 255.0).abs() < 0.01 && (s.edge.r - 88.0 / 255.0).abs() < 0.01);
    }

    #[test]
    fn a_disc_is_not_a_tile() {
        assert!(!analyze(&draw(64, |x, y| ((x - 0.5).hypot(y - 0.5) < 0.5).then_some([255, 0, 0])), 64).full_bleed);
    }

    #[test]
    fn margins_are_cropped() {
        let s = analyze(&draw(64, |x, y| ((0.25..0.75).contains(&x) && (0.25..0.75).contains(&y)).then_some([9; 3])), 64);
        assert!(s.full_bleed);
        assert_eq!(s.crop, [0.25, 0.25, 0.5, 0.5]);
    }

    #[test]
    fn symbols_made_for_another_background_are_spotted() {
        let ring = |c| analyze(&draw(64, move |x, y| ((0.3..0.5).contains(&(x - 0.5).hypot(y - 0.5))).then_some(c)), 64);
        assert!(ring([255; 3]).lost_on(false) && !ring([255; 3]).lost_on(true));
        assert!(ring([20; 3]).lost_on(true) && !ring([20; 3]).lost_on(false));
        assert!(!ring([255, 230, 120]).lost_on(false));
        let badge = draw(64, |x, y| if x > 0.7 && y > 0.7 { Some([220, 30, 30]) } else { (x < 0.6).then_some([255; 3]) });
        assert!(analyze(&badge, 64).lost_on(false));
        let letter = draw(64, |x, y| {
            let r = (x - 0.5).hypot(y - 0.5);
            if r < 0.3 { Some([255; 3]) } else { (r < 0.5).then_some([88, 101, 242]) }
        });
        assert!(!analyze(&letter, 64).lost_on(false));
    }

    #[test]
    fn an_empty_picture_is_fine() {
        assert!(!analyze(&[0; 16 * 16 * 4], 16).full_bleed);
    }
}
