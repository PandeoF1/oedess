//! Application icons: one texture array with mip levels, so a whole dock is a single draw call at any size.
//!
//! The covers of records are larger, and have two arrays of their own, that only exist once there is one: those one chooses from,
//! and the one that plays.

use oedess_core::color::Color;
use oedess_core::icon::{self, IconShape};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Result;

use super::Gfx;

pub const SIDE: usize = 128;
/// Of a cover among others, and of the one that plays: what Spotify has.
pub const CARD: usize = 300;
pub const LARGE: usize = 640;
const MIPS: u32 = 5;

/// Its place, and in the two highest bits, which array it is in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct IconId(pub u16);

impl IconId {
    pub fn place(self) -> usize {
        (self.0 & 0x3fff) as usize
    }

    pub fn shelf(self) -> usize {
        (self.0 >> 14) as usize
    }
}

struct Shelf {
    side: usize,
    /// How many places to make at a time.
    few: usize,
    array: Option<(ID3D11Texture2D, ID3D11ShaderResourceView)>,
    slots: Vec<Option<IconShape>>,
}

pub struct Icons([Shelf; 3]);

impl Default for Icons {
    fn default() -> Self {
        Self([(SIDE, 24), (CARD, 8), (LARGE, 1)].map(|(side, few)| Shelf { side, few, array: None, slots: Vec::new() }))
    }
}

impl Icons {
    /// The icons, then both kinds of covers.
    pub fn views(&self) -> [Option<ID3D11ShaderResourceView>; 3] {
        std::array::from_fn(|i| self.0[i].array.as_ref().map(|a| a.1.clone()))
    }

    pub fn info(&self, id: IconId) -> Option<IconShape> {
        self.0.get(id.shelf())?.slots.get(id.place()).copied().flatten()
    }

    /// How many pixels wide it is.
    pub fn side(&self, id: IconId) -> usize {
        self.0[id.shelf()].side
    }

    pub fn remove(&mut self, id: IconId) {
        if let Some(s) = self.0[id.shelf()].slots.get_mut(id.place()) {
            *s = None;
        }
    }

    /// Adds a premultiplied BGRA picture, as wide as it is high: `SIDE`, `CARD` or `LARGE` pixels.
    pub fn insert(&mut self, gfx: &Gfx, px: &[u8]) -> Result<IconId> {
        let n = self.0.iter().position(|s| s.side * s.side * 4 == px.len()).expect("a picture of a size we know");
        Ok(IconId(self.0[n].insert(gfx, px)? as u16 | (n as u16) << 14))
    }

    /// Gives back the memory of a crowd that has left. Icons never move: only the empty end can go.
    pub fn shrink(&mut self, gfx: &Gfx) {
        self.0.iter_mut().for_each(|s| s.shrink(gfx));
    }
}

impl Shelf {
    fn insert(&mut self, gfx: &Gfx, px: &[u8]) -> Result<usize> {
        let slot = match self.slots.iter().position(Option::is_none) {
            Some(i) => i,
            None => {
                // Covers are heavy: a few more at a time. Icons come by the hundred.
                let n = self.slots.len();
                self.resize(gfx, if self.side == SIDE { (n * 2).max(self.few) } else { n + self.few })?;
                self.slots.iter().position(Option::is_none).unwrap()
            }
        };
        // A cover is all of a square.
        let whole = IconShape {
            full_bleed: true,
            crop: [0.0, 0.0, 1.0, 1.0],
            edge: Color::BLACK,
            lightness: 0.5,
            outline: (0.0, 0.0),
            levels: (0.0, 1.0),
            reach: 1.0,
            picture: true,
        };
        let shape = if self.side == SIDE { icon::analyze(px, SIDE) } else { whole };
        let side_of = |mip: u32| self.side >> mip;
        let (tex, _) = self.array.as_ref().unwrap();
        unsafe {
            // Mips are averaged here rather than on the GPU: it happens once per icon, and the array needs no render target.
            let mut level = px.to_vec();
            for mip in 0..MIPS {
                let side = side_of(mip);
                gfx.ctx.UpdateSubresource(tex, slot as u32 * MIPS + mip, None, level.as_ptr().cast(), side as u32 * 4, 0);
                level = halve(&level, side);
            }
        }
        self.slots[slot] = Some(shape);
        Ok(slot)
    }

    fn shrink(&mut self, gfx: &Gfx) {
        let used = self.slots.iter().rposition(Option::is_some).map_or(0, |i| i + 1);
        let want = used.next_multiple_of(self.few).max(self.few);
        if want * 2 <= self.slots.len() {
            let _ = self.resize(gfx, want);
        }
    }

    fn resize(&mut self, gfx: &Gfx, new: usize) -> Result<()> {
        let old = self.slots.len().min(new);
        let desc = D3D11_TEXTURE2D_DESC {
            Width: self.side as u32,
            Height: self.side as u32,
            MipLevels: MIPS,
            ArraySize: new as u32,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            ..Default::default()
        };
        unsafe {
            let (mut tex, mut srv) = (None, None);
            gfx.device.CreateTexture2D(&desc, None, Some(&mut tex))?;
            let tex: ID3D11Texture2D = tex.unwrap();
            if let Some((prev, _)) = &self.array {
                for sub in 0..old as u32 * MIPS {
                    gfx.ctx.CopySubresourceRegion(&tex, sub, 0, 0, 0, prev, sub, None);
                }
            }
            gfx.device.CreateShaderResourceView(&tex, None, Some(&mut srv))?;
            self.array = Some((tex, srv.unwrap()));
        }
        self.slots.resize(new, None);
        Ok(())
    }
}

fn halve(px: &[u8], side: usize) -> Vec<u8> {
    let half = side / 2;
    let mut out = Vec::with_capacity(half * half * 4);
    for y in 0..half {
        for x in 0..half {
            for c in 0..4 {
                let at = |dx: usize, dy: usize| px[((y * 2 + dy) * side + x * 2 + dx) * 4 + c] as u16;
                out.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
            }
        }
    }
    out
}
