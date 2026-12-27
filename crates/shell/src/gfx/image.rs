//! Pictures on disk, through the system's own codecs.

use std::path::Path;

use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::{HSTRING, Result};

use super::Gfx;

/// Premultiplied BGRA, tightly packed.
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fit {
    /// Cover the area, cropping what sticks out.
    Fill,
    /// Show everything, with bars.
    Fit,
    Stretch,
    /// Original size, centred.
    Center,
    /// One picture across all monitors: where this one is within them, and their total size.
    Span {
        at: (f32, f32),
        of: (f32, f32),
    },
}

fn factory() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// Decodes `path` the way the desktop shows it on a `screen`-sized monitor, at `w` x `h` resolution.
pub fn load(path: &Path, screen: (u32, u32), (w, h): (u32, u32), fit: Fit, background: [u8; 3]) -> Result<Image> {
    unsafe {
        let f = factory()?;
        let decoder = f.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        render(&f, &decoder.GetFrame(0)?, screen, (w, h), fit, background)
    }
}

unsafe fn render(
    f: &IWICImagingFactory,
    frame: &IWICBitmapFrameDecode,
    screen: (u32, u32),
    (w, h): (u32, u32),
    fit: Fit,
    background: [u8; 3],
) -> Result<Image> {
    unsafe {
        let (mut iw, mut ih) = (0, 0);
        frame.GetSize(&mut iw, &mut ih)?;
        let (src, dst) = place((iw as f32, ih as f32), (screen.0 as f32, screen.1 as f32), (w as f32, h as f32), fit);

        let clip = f.CreateBitmapClipper()?;
        clip.Initialize(frame, &WICRect { X: src[0], Y: src[1], Width: src[2], Height: src[3] })?;
        let scale = f.CreateBitmapScaler()?;
        scale.Initialize(&clip, dst[2] as u32, dst[3] as u32, WICBitmapInterpolationModeFant)?;
        let conv = f.CreateFormatConverter()?;
        conv.Initialize(&scale, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;

        let [r, g, b] = background;
        if dst == [0, 0, w as i32, h as i32] {
            let mut px = vec![0; (w * h * 4) as usize];
            conv.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
            return Ok(Image { w, h, px });
        }
        let mut part = vec![0; (dst[2] * dst[3] * 4) as usize];
        conv.CopyPixels(std::ptr::null(), dst[2] as u32 * 4, &mut part)?;
        let mut px = [b, g, r, 255].repeat((w * h) as usize);
        for y in 0..dst[3] as usize {
            let row = &part[y * dst[2] as usize * 4..][..dst[2] as usize * 4];
            let at = ((y + dst[1] as usize) * w as usize + dst[0] as usize) * 4;
            px[at..at + row.len()].copy_from_slice(row);
        }
        Ok(Image { w, h, px })
    }
}

/// Decodes a picture held in memory into a square.
pub fn decode(bytes: &[u8], side: u32) -> Result<Image> {
    unsafe {
        let f = factory()?;
        let stream = f.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let frame = f.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        render(&f, &frame, (side, side), (side, side), Fit::Fill, [0; 3])
    }
}

/// Source crop in the picture and destination in the output, both x, y, w, h.
fn place(img: (f32, f32), screen: (f32, f32), out: (f32, f32), fit: Fit) -> ([i32; 4], [i32; 4]) {
    if let Fit::Span { at, of } = fit {
        let k = (of.0 / img.0).max(of.1 / img.1);
        let axis = |i: f32, o: f32, a: f32, s: f32| {
            let size = (s / k).round().clamp(1.0, i);
            (((i - o / k) * 0.5 + a / k).round().clamp(0.0, i - size) as i32, size as i32)
        };
        let ((x, w), (y, h)) = (axis(img.0, of.0, at.0, screen.0), axis(img.1, of.1, at.1, screen.1));
        return ([x, y, w, h], [0, 0, out.0 as i32, out.1 as i32]);
    }
    let (kx, ky) = (screen.0 / img.0, screen.1 / img.1);
    let (sx, sy) = match fit {
        Fit::Fill => (kx.max(ky), kx.max(ky)),
        Fit::Fit => (kx.min(ky), kx.min(ky)),
        Fit::Stretch => (kx, ky),
        Fit::Center | Fit::Span { .. } => (1.0, 1.0),
    };
    // Per axis: what part of the picture is visible, and where it lands.
    let axis = |i: f32, s: f32, k: f32, o: f32| {
        let shown = (s / k).round().min(i).max(1.0);
        let size = (shown * k / s * o).round().clamp(1.0, o);
        (((i - shown) * 0.5) as i32, shown as i32, ((o - size) * 0.5) as i32, size as i32)
    };
    let (x, w, dx, dw) = axis(img.0, screen.0, sx, out.0);
    let (y, h, dy, dh) = axis(img.1, screen.1, sy, out.1);
    ([x, y, w.max(1), h.max(1)], [dx, dy, dw, dh])
}

/// Copies a texture back into memory.
pub fn read_back(gfx: &Gfx, tex: &ID3D11Texture2D) -> Result<Image> {
    unsafe {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        tex.GetDesc(&mut desc);
        let (w, h) = (desc.Width, desc.Height);
        desc.Usage = D3D11_USAGE_STAGING;
        desc.BindFlags = 0;
        desc.MiscFlags = 0;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        let mut copy = None;
        gfx.device.CreateTexture2D(&desc, None, Some(&mut copy))?;
        let copy = copy.unwrap();
        gfx.ctx.CopyResource(&copy, tex);
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        gfx.ctx.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h as usize {
            px.extend_from_slice(std::slice::from_raw_parts(map.pData.cast::<u8>().add(y * map.RowPitch as usize), w as usize * 4));
        }
        gfx.ctx.Unmap(&copy, 0);
        Ok(Image { w, h, px })
    }
}

/// Writes an opaque PNG.
pub fn save_png(img: &Image, path: &Path) -> Result<()> {
    let px: Vec<u8> = img.px.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    unsafe {
        let f = factory()?;
        let stream = f.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)?;
        let enc = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        enc.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.unwrap();
        frame.Initialize(None)?;
        frame.SetSize(img.w, img.h)?;
        let mut format = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut format)?;
        frame.WritePixels(img.h, img.w * 3, &px)?;
        frame.Commit()?;
        enc.Commit()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_crops_the_long_side() {
        let (src, dst) = place((4000.0, 1000.0), (1920.0, 1080.0), (1280.0, 720.0), Fit::Fill);
        assert_eq!(dst, [0, 0, 1280, 720]);
        assert_eq!((src[1], src[3]), (0, 1000));
        assert!((src[2] - 1777).abs() <= 1 && (src[0] - 1111).abs() <= 1);
    }

    #[test]
    fn a_spanned_picture_continues_on_the_next_screen() {
        let of = (3840.0, 1080.0);
        let part = |x| place((3840.0, 2160.0), (1920.0, 1080.0), (1280.0, 720.0), Fit::Span { at: (x, 0.0), of }).0;
        assert_eq!((part(0.0), part(1920.0)), ([0, 540, 1920, 1080], [1920, 540, 1920, 1080]));
    }

    #[test]
    fn fit_adds_bars_and_center_keeps_the_size() {
        let (src, dst) = place((1000.0, 1000.0), (2000.0, 1000.0), (1000.0, 500.0), Fit::Fit);
        assert_eq!((src, dst), ([0, 0, 1000, 1000], [250, 0, 500, 500]));
        let (_, dst) = place((200.0, 100.0), (2000.0, 1000.0), (1000.0, 500.0), Fit::Center);
        assert_eq!(dst, [450, 225, 100, 50]);
    }
}
