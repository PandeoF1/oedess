//! What the glass looks at: the monitor's picture, sharp and blurred.
//!
//! In hybrid mode it is the wallpaper, prepared once. In live mode `live.rs` keeps copying screen regions into `sharp` and
//! calls [`Backdrop::blur`] for the part that changed.

use oedess_core::geom::Rect;
use windows::core::Result;

use super::device::{Gfx, Texture};
use super::image::Image;

/// The wallpaper is only ever seen through a lens: more than this would be memory for nothing.
pub const MAX_WIDTH: u32 = 1280;
const THUMB: usize = 48;

pub struct Backdrop {
    pub sharp: Texture,
    pub soft: Texture,
    scratch: Texture,
    /// Luminance of the picture on a coarse grid, to pick a text colour that can be read on it.
    lum: Vec<f32>,
}

impl Backdrop {
    pub fn resolution(screen: (u32, u32)) -> (u32, u32) {
        let w = screen.0.min(MAX_WIDTH).max(1);
        (w, (screen.1 * w / screen.0.max(1)).max(1))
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
        Self::around(gfx, gfx.texture(w, h, None, false)?, lum)
    }

    fn around(gfx: &Gfx, sharp: Texture, lum: Vec<f32>) -> Result<Self> {
        let k = (sharp.w / 320).max(1);
        let (w, h) = ((sharp.w / k).max(1), (sharp.h / k).max(1));
        Ok(Self { soft: gfx.texture(w, h, None, true)?, scratch: gfx.texture(w, h, None, true)?, sharp, lum })
    }

    /// Recomputes the blurred picture inside `area` (0..=1).
    pub fn blur(&self, gfx: &Gfx, frost: f32, area: Rect) -> Result<()> {
        // Up to 1.7 % of the monitor's width: about 32 px on a 1080p screen.
        let sigma = (frost.clamp(0.0, 1.0) * 0.0167 * self.soft.w as f32).max(0.05);
        let margin = 3.0 * sigma / self.soft.w as f32;
        let wide = area.inset_xy(-margin, -margin * self.soft.w as f32 / self.soft.h as f32);
        let texel = (1.0 / self.sharp.w as f32, 1.0 / self.sharp.h as f32);
        gfx.blur(&self.sharp, &self.soft, [texel.0 * 1.5, texel.1 * 1.5], 1.0, wide)?;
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
