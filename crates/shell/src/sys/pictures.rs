//! Icons and wallpapers are read on a short-lived thread: the shell may take its time to answer, a frame may not.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

use windows::Win32::Foundation::{HWND, LPARAM, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY};
use windows::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DrawIconEx, HICON, PostMessageW};

use super::wide;
use crate::gfx::icons::SIDE;
use crate::gfx::image::{self, Fit, Image};
use crate::model::Program;

pub enum Job {
    Icon {
        key: String,
        target: String,
    },
    /// A picture for the monitors with these handles.
    Wallpaper {
        source: Source,
        screens: Vec<isize>,
    },
    /// The list of installed programs.
    Programs,
    /// Icon of an entry of the launcher.
    ProgramIcon(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    /// `None` when the desktop is a plain colour.
    pub path: Option<PathBuf>,
    pub screen: (u32, u32),
    pub size: (u32, u32),
    pub fit: Fit,
    pub background: [u8; 3],
}

pub enum Done {
    Icon { key: String, px: Vec<u8> },
    Wallpaper { image: Image, screens: Vec<isize> },
    Programs(Vec<Program>),
    ProgramIcon { target: String, px: Vec<u8> },
}

pub struct Loader {
    tx: Sender<Done>,
    pub rx: Receiver<Done>,
    window: isize,
    message: u32,
}

impl Loader {
    /// `message` is posted to `window` when results are waiting in `rx`.
    pub fn new(window: HWND, message: u32) -> Self {
        let (tx, rx) = channel();
        Self { tx, rx, window: window.0 as isize, message }
    }

    pub fn load(&self, jobs: Vec<Job>) {
        if jobs.is_empty() {
            return;
        }
        let (tx, window, message) = (self.tx.clone(), self.window, self.message);
        std::thread::spawn(move || unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            for job in jobs {
                let done = match job {
                    Job::Icon { key, target } => icon(&target).map(|px| Done::Icon { key, px }),
                    Job::Wallpaper { source: s, screens } => {
                        let image = s.path.and_then(|p| image::load(&p, s.screen, s.size, s.fit, s.background).ok());
                        Some(Done::Wallpaper { image: image.unwrap_or_else(|| plain(s.size, s.background)), screens })
                    }
                    Job::Programs => Some(Done::Programs(super::apps::installed())),
                    Job::ProgramIcon(target) => icon(&target).map(|px| Done::ProgramIcon { target, px }),
                };
                if let Some(d) = done
                    && tx.send(d).is_ok()
                {
                    let _ = PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0));
                }
            }
            if com {
                CoUninitialize();
            }
        });
    }
}

fn plain((w, h): (u32, u32), [r, g, b]: [u8; 3]) -> Image {
    Image { w, h, px: [b, g, r, 255].repeat((w * h) as usize) }
}

/// The best picture Windows has for a file, a shortcut or a packaged application.
fn icon(target: &str) -> Option<Vec<u8>> {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&wide(target), None).ok()?;
        let at = |side: i32, flags| {
            let bmp = f.GetImage(SIZE { cx: side, cy: side }, flags).ok()?;
            let r = from_bitmap(bmp);
            let _ = DeleteObject(bmp.into());
            r
        };
        // Ask for the largest size: scaling 256 down beats scaling 48 up.
        let px = at(256, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK)?;
        if adrift(&px) { at(48, SIIGBF_ICONONLY).or(Some(px)) } else { Some(px) }
    }
}

/// Old programs only have small icons. Asked for a large one, Windows leaves them in the middle of an empty square, with
/// sometimes a thin frame around it.
fn adrift(px: &[u8]) -> bool {
    let n = SIDE;
    let from_middle = |i: usize| (2 * i + 1).abs_diff(n);
    let ring = |x, y| (n * 3 / 8..n * 7 / 8).contains(&from_middle(x).max(from_middle(y)));
    let empty = |x: usize, y: usize| px[(y * n + x) * 4 + 3] < 24;
    (0..n).all(|y| (0..n).all(|x| !ring(x, y) || empty(x, y)))
}

unsafe fn from_bitmap(bmp: HBITMAP) -> Option<Vec<u8>> {
    unsafe {
        let mut b = BITMAP::default();
        if GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some((&mut b as *mut BITMAP).cast())) == 0 {
            return None;
        }
        let (w, h) = (b.bmWidth, b.bmHeight.abs());
        let mut px = vec![0u8; (w * h * 4) as usize];
        let mut info = header(w, h);
        let dc = GetDC(None);
        let n = GetDIBits(dc, bmp, 0, h as u32, Some(px.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        (n == h).then(|| resize(&fix_alpha(px), w as usize, h as usize))
    }
}

/// Pixels of a notification icon. The handle stays owned by its application.
pub fn from_hicon(icon: HICON, side: i32) -> Option<Vec<u8>> {
    unsafe {
        let dc = CreateCompatibleDC(None);
        let info = header(side, side);
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok();
        let out = bmp.and_then(|bmp| {
            let old = SelectObject(dc, bmp.into());
            let ok = DrawIconEx(dc, 0, 0, icon, side, side, 0, None, DI_NORMAL).is_ok();
            let _ = GdiFlush();
            let px = std::slice::from_raw_parts(bits.cast::<u8>(), (side * side * 4) as usize).to_vec();
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
            ok.then(|| resize(&fix_alpha(px), side as usize, side as usize))
        });
        let _ = DeleteDC(dc);
        out
    }
}

fn header(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Some old icons come without any alpha at all; others are not premultiplied.
fn fix_alpha(mut px: Vec<u8>) -> Vec<u8> {
    if px.chunks_exact(4).all(|p| p[3] == 0) {
        for p in px.chunks_exact_mut(4) {
            p[3] = if p[0] | p[1] | p[2] != 0 { 255 } else { 0 };
        }
    } else if px.chunks_exact(4).any(|p| p[..3].iter().any(|c| *c > p[3])) {
        for p in px.chunks_exact_mut(4) {
            for c in 0..3 {
                p[c] = (p[c] as u16 * p[3] as u16 / 255) as u8;
            }
        }
    }
    px
}

/// Area-weighted resampling to `SIDE` x `SIDE`, centred when the source is not square.
fn resize(src: &[u8], w: usize, h: usize) -> Vec<u8> {
    let side = w.max(h);
    let (ox, oy) = ((side - w) as f32 * 0.5, (side - h) as f32 * 0.5);
    let k = side as f32 / SIDE as f32;
    let at = |x: isize, y: isize, c: usize| {
        if x < 0 || y < 0 || x >= w as isize || y >= h as isize { 0.0 } else { src[(y as usize * w + x as usize) * 4 + c] as f32 }
    };
    let taps = (k.ceil() as usize).max(1);
    let mut out = Vec::with_capacity(SIDE * SIDE * 4);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let mut sum = [0.0f32; 4];
            for j in 0..taps {
                for i in 0..taps {
                    // Bilinear samples spread evenly over the footprint of the output pixel.
                    let sx = (x as f32 + (i as f32 + 0.5) / taps as f32) * k - ox - 0.5;
                    let sy = (y as f32 + (j as f32 + 0.5) / taps as f32) * k - oy - 0.5;
                    let (fx, fy) = (sx - sx.floor(), sy - sy.floor());
                    let (ix, iy) = (sx.floor() as isize, sy.floor() as isize);
                    for (c, s) in sum.iter_mut().enumerate() {
                        let top = at(ix, iy, c) * (1.0 - fx) + at(ix + 1, iy, c) * fx;
                        let bottom = at(ix, iy + 1, c) * (1.0 - fx) + at(ix + 1, iy + 1, c) * fx;
                        *s += top * (1.0 - fy) + bottom * fy;
                    }
                }
            }
            out.extend(sum.map(|s| (s / (taps * taps) as f32 + 0.5) as u8));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resizing_keeps_flat_colours_and_centres() {
        for side in [16usize, 100, 128, 256] {
            let out = resize(&[10u8, 20, 30, 255].repeat(side * side), side, side);
            let mid = (SIDE / 2 * SIDE + SIDE / 2) * 4;
            assert_eq!(out.len(), SIDE * SIDE * 4);
            assert_eq!(&out[mid..mid + 4], &[10, 20, 30, 255], "{side}");
        }
        let wide = resize(&[255u8; 4].repeat(64 * 32), 64, 32);
        assert_eq!(wide[3], 0);
        assert_eq!(wide[(SIDE / 2 * SIDE) * 4 + 7], 255);
    }

    #[test]
    fn missing_alpha_is_rebuilt() {
        assert_eq!(fix_alpha(vec![1, 2, 3, 0, 0, 0, 0, 0]), [1, 2, 3, 255, 0, 0, 0, 0]);
        assert_eq!(fix_alpha(vec![200, 0, 0, 128]), [100, 0, 0, 128]);
    }

    #[test]
    fn small_icons_lost_in_a_large_square_are_noticed() {
        let n = SIDE;
        let square = |inner: usize, frame: bool| {
            let mut px = vec![0u8; n * n * 4];
            for (i, p) in px.chunks_exact_mut(4).enumerate() {
                let far = (2 * (i % n) + 1).abs_diff(n).max((2 * (i / n) + 1).abs_diff(n));
                if far < inner || frame && far + 2 >= n {
                    p.fill(255);
                }
            }
            px
        };
        assert!(adrift(&square(n / 5, false)) && adrift(&square(n / 5, true)));
        assert!(!adrift(&square(n * 3 / 4, false)) && !adrift(&square(n, false)));
    }
}
