//! What the glass looks at: the monitor's picture, sharp and blurred.
//!
//! In hybrid mode it is the wallpaper, prepared once. In live mode `live.rs` keeps copying screen regions into `sharp` and
//! calls [`Backdrop::blur`] for the part that changed.

use oedess_core::geom::Rect;
use windows::core::Result;

use super::device::{Gfx, Texture};
use super::image::Image;

/// Lines of the wallpaper kept. It is only ever seen through a lens: more would be memory for nothing. The other side
/// follows the shape of the screen, so that an ultra-wide one is not blurrier than its neighbour.
const LINES: u32 = 720;
/// Lines of the reduced copy, for wide blurs, and of the blurred one.
const MID: u32 = 360;
const SOFT: u32 = 180;
const THUMB: usize = 48;

pub struct Backdrop {
    pub sharp: Texture,
    pub mid: Texture,
    pub soft: Texture,
    scratch: Texture,
    /// Short side of the whole monitor, in pixels of `soft`: what the width of the blur is a share of.
    short: f32,
    /// Luminance of the picture on a coarse grid, to pick a text colour that can be read on it.
    lum: Vec<f32>,
}

impl Backdrop {
    pub fn resolution(screen: (u32, u32)) -> (u32, u32) {
        let (w, h) = (screen.0.max(1), screen.1.max(1));
        let side = w.min(h);
        let k = |v: u32| if side > LINES { (v as u64 * LINES as u64 / side as u64) as u32 } else { v };
        (k(w), k(h))
    }

    pub fn from_image(gfx: &Gfx, img: &Image, frost: f32) -> Result<Self> {
        let sharp = gfx.texture(img.w, img.h, Some(&img.px), false)?;
        let me = Self::around(gfx, sharp, luminance(img))?;
        me.blur(gfx, frost, Rect::new(0.0, 0.0, 1.0, 1.0))?;
        Ok(me)
    }

    /// An empty backdrop for live capture, at full resolution.
    pub fn blank(gfx: &Gfx, w: u32, h: u32, like: Option<&Backdrop>) -> Result<Self> {
        let lum = like.map_or_else(|| vec![0.2; THUMB * THUMB], |b| b.lum.clone());
        Self::around(gfx, gfx.shared(w, h)?, lum)
    }

    /// Room for a part of what a monitor shows, as sharp as it is there. `short`: the short side of that monitor.
    pub fn part(gfx: &Gfx, w: u32, h: u32, short: u32) -> Result<Self> {
        Self::reduced(gfx, gfx.texture(w, h, None, true)?, Vec::new(), short)
    }

    fn around(gfx: &Gfx, sharp: Texture, lum: Vec<f32>) -> Result<Self> {
        let short = sharp.w.min(sharp.h);
        Self::reduced(gfx, sharp, lum, short)
    }

    fn reduced(gfx: &Gfx, sharp: Texture, lum: Vec<f32>, short: u32) -> Result<Self> {
        let small = |lines: u32| {
            let k = (short / lines).max(1);
            gfx.texture((sharp.w / k).max(1), (sharp.h / k).max(1), None, true)
        };
        Ok(Self {
            mid: small(MID)?,
            soft: small(SOFT)?,
            scratch: small(SOFT)?,
            short: short as f32 / (short / SOFT).max(1) as f32,
            sharp,
            lum,
        })
    }

    /// Room for a picture of `below` with something laid over it.
    pub fn like(gfx: &Gfx, below: &Backdrop) -> Result<Self> {
        Self::around(gfx, gfx.texture(below.sharp.w, below.sharp.h, None, true)?, below.lum.clone())
    }

    /// Becomes `below` with `above` in its corner, inside `area` (0..=1). `whole`: the size of the monitor that `below` is a picture
    /// of, in the pixels of `above`.
    pub fn compose(&self, gfx: &Gfx, below: &Backdrop, above: &Texture, whole: (f32, f32), frost: f32, area: Rect) -> Result<()> {
        gfx.lay(&below.sharp, &self.sharp, area, false)?;
        let (w, h) = (self.sharp.w as f32 / whole.0, self.sharp.h as f32 / whole.1);
        gfx.put_in(above, &self.sharp, [0.0, 0.0, above.w as f32 * w, above.h as f32 * h], area, true)?;
        self.blur(gfx, frost, area)
    }

    /// Recomputes the blurred picture inside `area` (0..=1).
    pub fn blur(&self, gfx: &Gfx, frost: f32, area: Rect) -> Result<()> {
        // From 1.8 to 6 % of the monitor's short side: about 19 to 65 px on a 1080p screen. This is what lies behind text: any
        // less, and the lines of a document underneath stay lines. Clearer glass looks at the sharper pictures instead.
        let sigma = (0.018 + 0.042 * (frost * 2.0 - 1.0).clamp(0.0, 1.0)) * self.short;
        let margin = 3.0 * sigma / self.soft.w as f32;
        let wide = area.inset_xy(-margin, -margin * self.soft.w as f32 / self.soft.h as f32);
        gfx.shrink(&self.sharp, &self.mid, wide)?;
        gfx.shrink(&self.mid, &self.soft, wide)?;
        gfx.blur(&self.soft, &self.scratch, [1.0 / self.soft.w as f32, 0.0], sigma, wide)?;
        gfx.blur(&self.scratch, &self.soft, [0.0, 1.0 / self.soft.h as f32], sigma, area)
    }

    /// Mean luminance inside `area` (0..=1).
    pub fn luminance(&self, area: Rect) -> f32 {
        let cell = |v: f32| ((v * THUMB as f32) as usize).min(THUMB - 1);
        let (mut sum, mut n) = (0.0, 0.0);
        for y in cell(area.y)..=cell(area.bottom()) {
            for x in cell(area.x)..=cell(area.right()) {
                sum += self.lum[y * THUMB + x];
                n += 1.0;
            }
        }
        sum / n
    }
}

fn luminance(img: &Image) -> Vec<f32> {
    use oedess_core::color::Color;
    let mut out = Vec::with_capacity(THUMB * THUMB);
    let step = |i: usize, n: u32| ((i as f32 + 0.5) / THUMB as f32 * n as f32) as usize;
    for y in 0..THUMB {
        for x in 0..THUMB {
            let p = &img.px[(step(y, img.h) * img.w as usize + step(x, img.w)) * 4..][..4];
            out.push(Color::rgba(p[2] as f32 / 255.0, p[1] as f32 / 255.0, p[0] as f32 / 255.0, 1.0).luminance());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shape_of_screen_keeps_its_proportions() {
        assert_eq!(Backdrop::resolution((1920, 1080)), (1280, 720));
        assert_eq!(Backdrop::resolution((3440, 1440)), (1720, 720));
        assert_eq!(Backdrop::resolution((5120, 1440)), (2560, 720));
        assert_eq!(Backdrop::resolution((1080, 1920)), (720, 1280));
        assert_eq!(Backdrop::resolution((800, 600)), (800, 600));
    }
}
