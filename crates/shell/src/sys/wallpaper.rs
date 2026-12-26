use windows::Win32::Foundation::RECT;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::{DWPOS_CENTER, DWPOS_FIT, DWPOS_SPAN, DWPOS_STRETCH, DWPOS_TILE, DesktopWallpaper, IDesktopWallpaper};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result};

use super::pictures::Source;
use crate::gfx::image::Fit;

/// How to load what the desktop shows on the monitor covering `screen`.
pub fn source(screen: RECT, size: (u32, u32)) -> Source {
    let (w, h) = ((screen.right - screen.left) as u32, (screen.bottom - screen.top) as u32);
    let (path, fit, background) = current(screen).unwrap_or((String::new(), Fit::Fill, [24, 28, 34]));
    Source { path: (!path.is_empty()).then(|| path.into()), screen: (w, h), size, fit, background }
}

fn current(screen: RECT) -> Result<(String, Fit, [u8; 3])> {
    unsafe {
        let d: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
        let take = |id: PCWSTR| {
            let Ok(p) = d.GetWallpaper(id) else { return String::new() };
            let path = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0.cast()));
            path
        };
        let mut path = None;
        for i in 0..d.GetMonitorDevicePathCount()? {
            let id = d.GetMonitorDevicePathAt(i)?;
            let here = d.GetMonitorRECT(PCWSTR(id.0)).is_ok_and(|r| (r.left, r.top) == (screen.left, screen.top));
            if here {
                path = Some(take(PCWSTR(id.0)));
            }
            CoTaskMemFree(Some(id.0.cast()));
        }
        // A monitor Windows places elsewhere than we do: take the picture they all share.
        let path = path.unwrap_or_else(|| take(PCWSTR::null()));
        let fit = match d.GetPosition()? {
            DWPOS_CENTER | DWPOS_TILE => Fit::Center,
            DWPOS_FIT => Fit::Fit,
            DWPOS_STRETCH => Fit::Stretch,
            DWPOS_SPAN => {
                let m = |i| GetSystemMetrics(i);
                let (x, y) = (screen.left - m(SM_XVIRTUALSCREEN), screen.top - m(SM_YVIRTUALSCREEN));
                Fit::Span { at: (x as f32, y as f32), of: (m(SM_CXVIRTUALSCREEN) as f32, m(SM_CYVIRTUALSCREEN) as f32) }
            }
            _ => Fit::Fill,
        };
        let c = d.GetBackgroundColor()?.0;
        Ok((path, fit, [c as u8, (c >> 8) as u8, (c >> 16) as u8]))
    }
}
