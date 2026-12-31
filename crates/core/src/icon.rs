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
    /// Lightness of its darkest and of its lightest parts, but for a few pixels.
    pub levels: (f32, f32),
    /// How far its colours go from `edge`.
    pub reach: f32,
    /// It fills its square with more than a symbol on a plain ground: a photograph, a drawing.
    pub picture: bool,
}

/// Where `share` of what was counted lies below, 0..=1.
fn below(counts: &[u32; 64], share: f32) -> f32 {
    let all = counts.iter().sum::<u32>() as f32;
    let mut sum = 0.0;
    let at = counts.iter().position(|n| {
        sum += *n as f32;
        sum >= all * share
    });
    (at.unwrap_or(0) as f32 + 0.5) / 64.0
}

/// Its lightness from end to end, how far its colours go from that of its border, and whether it is a picture.
fn contents(px: &[u8], edge: Color, full: bool) -> ((f32, f32), f32, bool) {
    let (mut light, mut far) = ([0u32; 64], [0u32; 64]);
    for p in px.chunks_exact(4).filter(|p| p[3] > 200) {
        let [b, g, r] = [p[0], p[1], p[2]].map(|v| (v as f32 / p[3] as f32).min(1.0));
        light[((0.2126 * r + 0.7152 * g + 0.0722 * b) * 63.9) as usize] += 1;
        let d = ((r - edge.r).powi(2) + (g - edge.g).powi(2) + (b - edge.b).powi(2)).sqrt();
        far[((d / 1.7321).min(1.0) * 63.9) as usize] += 1;
    }
    let levels = (below(&light, 0.04), below(&light, 0.96));
    let reach = below(&far, 0.97) * 1.7321;
    let within = |most: f32| {
        let n = far.iter().enumerate().filter(|(i, _)| (*i as f32 + 0.5) / 64.0 * 1.7321 < most).map(|(_, n)| *n).sum::<u32>();
        n as f32 / far.iter().sum::<u32>().max(1) as f32
    };
    // A symbol is far from its ground, which may go from one shade to the next, and there is little in between but its own outline.
    let (ground, between) = (within(0.14f32.max(reach * 0.34)), within(reach * 0.66));
    let symbol = reach > 0.24 && ground > 0.36 && between - ground < 0.24;
    (levels, reach, full && !symbol)
}

impl IconShape {
    /// A white symbol on light glass, or a black one on dark glass: made for another background. It may well carry a
    /// coloured badge.
    pub fn lost_on(&self, dark: bool) -> bool {
        !self.full_bleed && 0.35 < if dark { self.outline.1 } else { self.outline.0 }
    }
}

/// The white symbol of an icon that is one on a coloured plate, alone: among symbols, the plate would be the odd one out.
pub fn emblem(px: &[u8], size: usize) -> Option<Vec<u8>> {
    let whiteness = |p: &[u8]| {
        let a = p[3] as f32;
        let (low, high) = (p[0].min(p[1]).min(p[2]) as f32 / a.max(1.0), p[0].max(p[1]).max(p[2]) as f32 / a.max(1.0));
        ((low - 0.55) / 0.35).clamp(0.0, 1.0) * ((0.25 - (high - low)) / 0.12).clamp(0.0, 1.0)
    };
    let (mut x0, mut y0, mut x1, mut y1) = (size, size, 0, 0);
    let (mut seen, mut white, mut pale) = (0usize, 0usize, 0usize);
    for (i, p) in px.chunks_exact(4).enumerate().filter(|(_, p)| p[3] > 200) {
        let (x, y) = (i % size, i / size);
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
        let w = whiteness(p);
        seen += 1;
        white += (w > 0.6) as usize;
        pale += (w > 0.05 && w <= 0.6) as usize;
    }
    let (w, h) = (x1.saturating_sub(x0) as f32, y1.saturating_sub(y0) as f32);
    // A disc fills three quarters of its square.
    let plate = seen > 0 && seen as f32 > 0.72 * w * h && (0.9..1.1).contains(&(w / h)) && w > size as f32 * 0.5;
    let share = |n: usize| n as f32 / seen.max(1) as f32;
    if !plate || !(0.08..0.55).contains(&share(white)) || share(pale) > 0.22 {
        return None;
    }
    let alone = |p: &[u8]| [(p[3] as f32 * whiteness(p)).round() as u8; 4];
    Some(px.chunks_exact(4).flat_map(alone).collect())
}

/// Lying or standing, and longer than wide: with a percentage next to it, the charge of something.
pub fn is_battery(px: &[u8], size: usize) -> bool {
    let (mut x0, mut y0, mut x1, mut y1) = (size, size, 0, 0);
    for (i, _) in px.chunks_exact(4).enumerate().filter(|(_, p)| p[3] > 100) {
        let (x, y) = (i % size, i / size);
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
    }
    let (w, h) = (x1.saturating_sub(x0) as f32, y1.saturating_sub(y0) as f32);
    w > 0.0 && (1.4..3.0).contains(&(w.max(h) / w.min(h).max(1.0)))
}

/// The percentage in a line such as `G502 X - 67%`, 0..=1.
pub fn percentage(tip: &str) -> Option<f32> {
    let before = tip[..tip.find('%')?].trim_end();
    let digits = before.len() - before.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let n: u32 = before[before.len() - digits..].parse().ok()?;
    (n <= 100).then_some(n as f32 / 100.0)
}

/// Whether a program, by its name or by what it says, is about a mouse.
pub fn is_mouse(program: &str, tip: &str) -> bool {
    let about = format!("{program} {tip}").to_lowercase();
    ["mouse", "souris", "g502", "g pro", "viper", "deathadder"].iter().any(|w| about.contains(w))
}

/// The colour of a picture at large. Vivid pixels count more than grey ones, or everything would come out brown.
pub fn tone(bgra: &[u8]) -> Option<Color> {
    let mut sum = [0.0f32; 4];
    for p in bgra.chunks_exact(4).step_by(7).filter(|p| p[3] > 128) {
        let [b, g, r] = [p[0], p[1], p[2]].map(|v| v as f32 / 255.0);
        let vivid = r.max(g).max(b) - r.min(g).min(b);
        let w = 0.04 + vivid * vivid;
        for (s, v) in sum.iter_mut().zip([r * w, g * w, b * w, w]) {
            *s += v;
        }
    }
    let [r, g, b, w] = sum;
    (w > 0.0).then(|| Color { r: r / w, g: g / w, b: b / w, a: 1.0 })
}

/// The two colours one remembers of a picture: that which strikes most, and the next that is really another. An average of a
/// sunset is mud.
pub fn palette(bgra: &[u8]) -> Option<[Color; 2]> {
    const HUES: usize = 24;
    let mut all = [[0.0f32; 4]; HUES];
    for p in bgra.chunks_exact(4).step_by(5).filter(|p| p[3] > 128) {
        let [b, g, r] = [p[0], p[1], p[2]].map(|v| v as f32 / 255.0);
        let (most, least) = (r.max(g).max(b), r.min(g).min(b));
        let vivid = most - least;
        if vivid < 0.08 {
            continue;
        }
        let hue = if most == r {
            ((g - b) / vivid).rem_euclid(6.0)
        } else if most == g {
            (b - r) / vivid + 2.0
        } else {
            (r - g) / vivid + 4.0
        };
        let w = vivid * vivid;
        let at = (hue / 6.0 * HUES as f32) as usize % HUES;
        for (s, v) in all[at].iter_mut().zip([r * w, g * w, b * w, w]) {
            *s += v;
        }
    }
    // A hue is worth what its neighbours are too: few colours stop right at the edge of a slice.
    let near = |i: usize| [i + HUES - 1, i, i + 1].map(|n| all[n % HUES]);
    let worth = |i: usize| near(i).iter().map(|s| s[3]).sum::<f32>();
    let color = |i: usize| {
        let [r, g, b, w] = near(i).iter().fold([0.0; 4], |a, s| std::array::from_fn(|k| a[k] + s[k]));
        Color::rgba(r / w, g / w, b / w, 1.0)
    };
    let best = |ok: &dyn Fn(usize) -> bool| (0..HUES).filter(|i| ok(*i)).max_by(|a, b| worth(*a).total_cmp(&worth(*b)));
    let first = best(&|i| worth(i) > 0.5)?;
    let apart = |i: usize| (i + HUES - first) % HUES;
    let second = best(&|i| (4..=HUES - 4).contains(&apart(i)) && worth(i) > worth(first) * 0.06);
    let a = color(first);
    // Only one colour: two shades of it.
    Some([a, second.map_or(a.mix(Color::BLACK, 0.45), color)])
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
        return IconShape {
            full_bleed: false,
            crop,
            edge: Color::CLEAR,
            lightness: 0.5,
            outline: (0.0, 0.0),
            levels: (0.0, 1.0),
            reach: 1.0,
            picture: false,
        };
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
    let (levels, reach, picture) = contents(px, edge, full_bleed);
    IconShape {
        levels,
        reach,
        picture,
        full_bleed,
        crop: [(cx - side * 0.5) / s, (cy - side * 0.5) / s, side / s, side / s],
        edge,
        lightness: if weight > 0.0 { light / weight } else { 0.5 },
        outline: (white / rim.max(1.0), black / rim.max(1.0)),
    }
}

/// Cells to a side when two pictures are compared.
const CELLS: usize = 16;
/// How alike two shapes must be to be the same symbol.
const LIKE: f32 = 0.62;

/// A mask stretched over `CELLS` x `CELLS`, from its visible part (x, y, side) alone: margins differ from one size of an icon to
/// the next.
fn reduced(mask: &[f32], size: usize, (x, y, side): (f32, f32, f32)) -> Vec<f32> {
    let step = side / CELLS as f32;
    let taps = (step.ceil() as usize).max(1);
    let mut out = Vec::with_capacity(CELLS * CELLS);
    for j in 0..CELLS {
        for i in 0..CELLS {
            let mut sum = 0.0;
            for v in 0..taps {
                for u in 0..taps {
                    let at = |o: f32, i: usize, t: usize| (o + (i as f32 + (t as f32 + 0.5) / taps as f32) * step) as isize;
                    let (px, py) = (at(x, i, u), at(y, j, v));
                    if (0..size as isize).contains(&px) && (0..size as isize).contains(&py) {
                        sum += mask[py as usize * size + px as usize];
                    }
                }
            }
            out.push(sum / (taps * taps) as f32);
        }
    }
    out
}

/// Square around what a mask shows.
fn visible(mask: &[f32], size: usize) -> Option<(f32, f32, f32)> {
    let (mut x0, mut y0, mut x1, mut y1) = (size, size, 0, 0);
    for (i, _) in mask.iter().enumerate().filter(|(_, v)| **v > 0.35) {
        let (x, y) = (i % size, i / size);
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
    }
    let side = (x1.checked_sub(x0)?).max(y1 - y0) as f32;
    Some(((x0 + x1) as f32 * 0.5 - side * 0.5, (y0 + y1) as f32 * 0.5 - side * 0.5, side))
}

/// How alike two masks are, from -1 to 1.
fn likeness(a: &[f32], b: &[f32]) -> f32 {
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    let (ma, mb) = (mean(a), mean(b));
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        let (x, y) = (x - ma, y - mb);
        (ab, aa, bb) = (ab + x * y, aa + x * x, bb + y * y);
    }
    if aa * bb > 0.0 { ab / (aa * bb).sqrt() } else { 0.0 }
}

/// Notification icons are often a white version, sixteen pixels wide, of the symbol on the tile of their program. When `small` is
/// one, this is the same symbol cut out of `large`, with the coloured badge `small` may carry. Both are premultiplied BGRA,
/// `size` x `size`.
pub fn symbol(small: &[u8], large: &[u8], size: usize) -> Option<Vec<u8>> {
    let chroma = |p: &[u8]| (p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2])) as f32 / 255.0;
    let (mut mask, mut badge) = (vec![0.0f32; size * size], (0.0f32, [0.0f32; 5]));
    let (mut seen, mut spread) = (0.0, 0.0);
    for (i, p) in small.chunks_exact(4).enumerate() {
        let a = p[3] as f32 / 255.0;
        seen += a;
        if chroma(p) > 0.35 {
            badge.0 += 1.0;
            spread += (i % size).pow(2) as f32 + (i / size).pow(2) as f32;
            let at = [(i % size) as f32, (i / size) as f32, p[0] as f32 / a, p[1] as f32 / a, p[2] as f32 / a];
            badge.1.iter_mut().zip(at).for_each(|(s, v)| *s += v);
        } else {
            // Many have a dark outline, to show on a light taskbar.
            mask[i] = p[1] as f32 / 255.0;
        }
    }
    // A badge is small and round. Anything else is a picture with colours of its own.
    let (n, [x, y, ..]) = badge;
    if n > 0.4 * seen || n > 0.0 && spread / n - (x / n).powi(2) - (y / n).powi(2) > 1.5 * n / std::f32::consts::TAU {
        return None;
    }
    let tile = analyze(large, size).edge;
    let cut: Vec<f32> = large
        .chunks_exact(4)
        .map(|p| {
            let a = p[3] as f32 / 255.0;
            let of = |c: u8, t: f32| (c as f32 / 255.0 / a.max(0.01) - t).powi(2);
            let far = (of(p[2], tile.r) + of(p[1], tile.g) + of(p[0], tile.b)).sqrt();
            let k = ((far - 0.22) / 0.26).clamp(0.0, 1.0);
            a * k * k * (3.0 - 2.0 * k)
        })
        .collect();
    let (from, to) = (visible(&cut, size)?, visible(&mask, size)?);
    // Too few pixels to tell, or a badge that hides most of it.
    if to.2 < size as f32 * 0.4 || likeness(&reduced(&mask, size, to), &reduced(&cut, size, from)) < LIKE {
        return None;
    }
    let (n, sum) = badge;
    // Its place among the pixels, and a dark ring of nothing around it so that it stands apart.
    let dot = (n > 0.0).then(|| (sum[0] / n + 0.5, sum[1] / n + 0.5, (n / std::f32::consts::PI).sqrt() * 1.05));
    let k = from.2 / to.2;
    let sample = |x: f32, y: f32| {
        let (x, y) = (from.0 + (x - to.0) * k - 0.5, from.1 + (y - to.1) * k - 0.5);
        let at = |x: f32, y: f32| {
            let inside = x >= 0.0 && y >= 0.0 && x < size as f32 && y < size as f32;
            if inside { cut[y as usize * size + x as usize] } else { 0.0 }
        };
        let (l, t) = (x.floor(), y.floor());
        let (fx, fy) = (x - l, y - t);
        (at(l, t) * (1.0 - fx) + at(l + 1.0, t) * fx) * (1.0 - fy) + (at(l, t + 1.0) * (1.0 - fx) + at(l + 1.0, t + 1.0) * fx) * fy
    };
    let mut out = Vec::with_capacity(size * size * 4);
    for i in 0..size * size {
        let (x, y) = ((i % size) as f32 + 0.5, (i / size) as f32 + 0.5);
        let mut ink = [sample(x, y); 4];
        if let Some((cx, cy, r)) = dot {
            let d = (x - cx).hypot(y - cy);
            ink = ink.map(|v| v * (d - r * 1.35).clamp(0.0, 1.0));
            let k = (r - d + 0.5).clamp(0.0, 1.0);
            for (c, v) in ink.iter_mut().enumerate() {
                *v = *v * (1.0 - k) + k * if c < 3 { (sum[c + 2] / n / 255.0).min(1.0) } else { 1.0 };
            }
        }
        out.extend(ink.map(|v| (v * 255.0 + 0.5) as u8));
    }
    Some(out)
}

/// Same picture, drawn small and large.
pub fn same(small: &[u8], large: &[u8], size: usize) -> bool {
    let plane = |px: &[u8], c: usize| px.chunks_exact(4).map(|p| p[c] as f32 / 255.0).collect::<Vec<_>>();
    let (Some(a), Some(b)) = (visible(&plane(small, 3), size), visible(&plane(large, 3), size)) else { return false };
    let gap = |c| {
        let (a, b) = (reduced(&plane(small, c), size, a), reduced(&plane(large, c), size, b));
        a.iter().zip(&b).map(|(a, b)| (a - b).abs()).sum::<f32>() / a.len() as f32
    };
    (0..4).map(gap).sum::<f32>() / 4.0 < 0.067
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

    /// An L in a frame of `margin`, on a tile or alone.
    fn letter(margin: f32, ink: [u8; 3], tile: Option<[u8; 3]>, dot: Option<[u8; 3]>) -> Vec<u8> {
        draw(64, move |x, y| {
            if dot.is_some() && (x - 0.8).hypot(y - 0.2) < 0.14 {
                return dot;
            }
            let (u, v) = ((x - margin) / (1.0 - 2.0 * margin), (y - margin) / (1.0 - 2.0 * margin));
            let on = (0.0..1.0).contains(&u) && (0.0..1.0).contains(&v) && (u < 0.35 || v > 0.65);
            if on { Some(ink) } else { tile }
        })
    }

    #[test]
    fn a_small_white_symbol_is_found_on_the_tile_of_its_program() {
        let large = letter(0.25, [255; 3], Some([88, 101, 242]), None);
        let at = |px: &[u8], x: usize, y: usize| <[u8; 4]>::try_from(&px[(y * 64 + x) * 4..][..4]).unwrap();
        let plain = symbol(&letter(0.05, [230; 3], None, None), &large, 64).unwrap();
        assert_eq!((at(&plain, 8, 8), at(&plain, 40, 20)), ([255; 4], [0; 4]));
        let badged = symbol(&letter(0.05, [230; 3], None, Some([240, 40, 40])), &large, 64).unwrap();
        assert_eq!((at(&badged, 8, 8), at(&badged, 51, 13)), ([255; 4], [40, 40, 240, 255]));
        // Another symbol, and one with colours all over.
        let ring = draw(64, |x, y| (0.3..0.45).contains(&(x - 0.5).hypot(y - 0.5)).then_some([255; 3]));
        assert!(symbol(&ring, &large, 64).is_none());
        assert!(symbol(&letter(0.05, [230, 40, 40], None, None), &large, 64).is_none());
    }

    #[test]
    fn the_same_picture_is_known_with_other_margins() {
        let large = letter(0.25, [200, 90, 30], None, None);
        assert!(same(&letter(0.05, [200, 90, 30], None, None), &large, 64));
        assert!(!same(&letter(0.05, [30, 90, 200], None, None), &large, 64));
    }

    #[test]
    fn a_coloured_tile_is_recognised_with_its_colour() {
        let px = draw(64, |x, y| Some(if (x - 0.5).hypot(y - 0.5) < 0.2 { [255; 3] } else { [88, 101, 242] }));
        let s = analyze(&px, 64);
        assert!(s.full_bleed);
        assert!((s.edge.b - 242.0 / 255.0).abs() < 0.01 && (s.edge.r - 88.0 / 255.0).abs() < 0.01);
    }

    #[test]
    fn a_drawing_is_not_taken_for_a_symbol() {
        let disc = |x: f32, y: f32| (x - 0.5).hypot(y - 0.5) < 0.24;
        let symbol = analyze(&draw(64, |x, y| Some(if disc(x, y) { [255; 3] } else { [88, 101, 242] })), 64);
        assert!(!symbol.picture && symbol.reach > 0.5);
        // The ground may be lit from above.
        let lit = |y: f32| [0x8e, 0x95, 0xa1].map(|c: u8| (c as f32 * (1.12 - 0.45 * y)) as u8);
        assert!(!analyze(&draw(64, |x, y| Some(if disc(x, y) { [255; 3] } else { lit(y) })), 64).picture);
        // Every shade there is, from one corner to the other.
        let photo = analyze(&draw(64, |x, y| Some([(x * 255.0) as u8, (y * 255.0) as u8, ((x + y) * 127.0) as u8])), 64);
        assert!(photo.full_bleed && photo.picture && photo.levels.1 - photo.levels.0 > 0.5);
        // Half and half, and all of one colour: neither has a symbol to take out.
        assert!(analyze(&draw(64, |x, y| Some(if x + y < 1.0 { [240, 170, 30] } else { [20, 24, 40] })), 64).picture);
        assert!(analyze(&draw(64, |_, _| Some([200, 60, 60])), 64).picture);
        // One that does not fill its square keeps its own outline.
        let alone = analyze(&draw(64, |x, y| disc(x, y).then_some([30, 40, 200])), 64);
        assert!(!alone.full_bleed && !alone.picture && alone.levels.1 - alone.levels.0 < 0.05);
    }

    #[test]
    fn a_white_symbol_leaves_its_plate() {
        // A blue disc with a white bar across, like many icons.
        let paint = |plate: [u8; 4], bar: [u8; 4]| -> Vec<u8> {
            let at = |i: usize| {
                let (x, y) = ((i % 64) as f32 - 31.5, (i / 64) as f32 - 31.5);
                if x.hypot(y) > 31.0 {
                    [0; 4]
                } else if y.abs() < 7.0 && x.abs() < 22.0 {
                    bar
                } else {
                    plate
                }
            };
            (0..64 * 64).flat_map(at).collect()
        };
        let out = emblem(&paint([0xb0, 0x50, 0x10, 0xff], [0xff; 4]), 64).unwrap();
        assert_eq!(out[(32 * 64 + 32) * 4..][..4], [0xff; 4]);
        assert_eq!(out[(10 * 64 + 32) * 4..][..4], [0; 4]);
        // All white, or black on a colour: nothing to take out.
        assert!(emblem(&paint([0xff; 4], [0xff; 4]), 64).is_none());
        assert!(emblem(&paint([0x60, 0xd0, 0x20, 0xff], [0, 0, 0, 0xff]), 64).is_none());
        assert!(emblem(&vec![0; 64 * 64 * 4], 64).is_none());
    }

    #[test]
    fn a_battery_is_told_by_its_shape_and_its_figure() {
        let block = |w: usize, h: usize| -> Vec<u8> {
            (0..32 * 32).flat_map(|i| if i % 32 < w && i / 32 < h { [0xff; 4] } else { [0; 4] }).collect()
        };
        assert!(is_battery(&block(30, 16), 32) && is_battery(&block(14, 28), 32));
        assert!(!is_battery(&block(28, 28), 32) && !is_battery(&block(0, 0), 32));
        assert_eq!(percentage("G502 X LIGHTSPEED - 67% – 1 d 15 h left"), Some(0.67));
        assert_eq!(percentage("Casque : 5 %"), Some(0.05));
        assert_eq!((percentage("Steam"), percentage("% done"), percentage("é300%")), (None, None, None));
    }

    #[test]
    fn a_mouse_is_told_by_its_name() {
        assert!(is_mouse("openmouse-bridge", "") && is_mouse("lghub", "G502 X LIGHTSPEED - 66%"));
        assert!(!is_mouse("steam", "Steam") && !is_mouse("headset", "Casque : 5 %"));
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

    #[test]
    fn a_sunset_is_remembered_for_its_colours_not_for_their_average() {
        let of = |all: &[(u32, usize)]| -> Vec<u8> {
            all.iter().flat_map(|(c, n)| [*c as u8, (c >> 8) as u8, (c >> 16) as u8, 255].repeat(*n)).collect()
        };
        let [a, b] = palette(&of(&[(0x2b2a9e, 5000), (0xf08a3d, 4000), (0x808080, 9000)])).unwrap();
        assert!((a.b > a.r + 0.2) != (b.b > b.r + 0.2), "{a:?} {b:?}");
        // One colour gives two shades of it, and grey gives none.
        let [a, b] = palette(&of(&[(0x20c060, 5000), (0x101010, 5000)])).unwrap();
        assert!(a.g > a.r + 0.3 && b.g < a.g && b.g > b.r);
        assert_eq!(palette(&of(&[(0x777777, 5000), (0xffffff, 100)])), None);
    }
}
