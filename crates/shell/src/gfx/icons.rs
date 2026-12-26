//! Application icons: one texture array with mip levels, so a whole dock is a single draw call at any size.

use oedess_core::icon::{self, IconShape};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Result;

use super::Gfx;

pub const SIDE: usize = 128;
const MIPS: u32 = 5;
const FEW: usize = 24;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct IconId(pub u16);

#[derive(Default)]
pub struct Icons {
    array: Option<(ID3D11Texture2D, ID3D11ShaderResourceView)>,
    slots: Vec<Option<IconShape>>,
}

impl Icons {
    pub fn srv(&self) -> Option<ID3D11ShaderResourceView> {
        self.array.as_ref().map(|a| a.1.clone())
    }

    pub fn info(&self, id: IconId) -> Option<IconShape> {
        self.slots.get(id.0 as usize).copied().flatten()
    }

    pub fn remove(&mut self, id: IconId) {
        if let Some(s) = self.slots.get_mut(id.0 as usize) {
            *s = None;
        }
    }

    /// Adds a premultiplied BGRA picture of `SIDE` x `SIDE` pixels.
    pub fn insert(&mut self, gfx: &Gfx, px: &[u8]) -> Result<IconId> {
        assert_eq!(px.len(), SIDE * SIDE * 4);
        let slot = match self.slots.iter().position(Option::is_none) {
            Some(i) => i,
            None => {
                self.resize(gfx, (self.slots.len() * 2).max(FEW))?;
                self.slots.iter().position(Option::is_none).unwrap()
            }
        };
        let shape = icon::analyze(px, SIDE);
        let (tex, _) = self.array.as_ref().unwrap();
        unsafe {
            // Mips are averaged here rather than on the GPU: it happens once per icon, and the array needs no render target.
            let mut level = px.to_vec();
            for mip in 0..MIPS {
                let side = SIDE >> mip;
                gfx.ctx.UpdateSubresource(tex, slot as u32 * MIPS + mip, None, level.as_ptr().cast(), side as u32 * 4, 0);
                level = halve(&level, side);
            }
        }
        self.slots[slot] = Some(shape);
        Ok(IconId(slot as u16))
    }

    /// Gives back the memory of a crowd that has left. Icons never move: only the empty end can go.
    pub fn shrink(&mut self, gfx: &Gfx) {
        let used = self.slots.iter().rposition(Option::is_some).map_or(0, |i| i + 1);
        let want = used.next_multiple_of(FEW).max(FEW);
        if want * 2 <= self.slots.len() {
            let _ = self.resize(gfx, want);
        }
    }

    fn resize(&mut self, gfx: &Gfx, new: usize) -> Result<()> {
        let old = self.slots.len().min(new);
        let desc = D3D11_TEXTURE2D_DESC {
            Width: SIDE as u32,
            Height: SIDE as u32,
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
