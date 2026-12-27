use windows::Storage::StorageFile;
use windows::System::UserProfile::LockScreen;
use windows::Win32::Foundation::RECT;
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
use windows::Win32::UI::Shell::{DWPOS_CENTER, DWPOS_FIT, DWPOS_SPAN, DWPOS_STRETCH, DWPOS_TILE, DesktopWallpaper, IDesktopWallpaper};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result};

use super::pictures::Source;
use crate::gfx::image::Fit;

/// How to load what the desktop shows on the monitor covering `screen`.
pub fn source(screen: RECT, size: (u32, u32)) -> Source {
    let (w, h) = ((screen.right - screen.left) as u32, (screen.bottom - screen.top) as u32);
    let (path, fit, background) = current(screen).unwrap_or((String::new(), Fit::Fill, [24, 28, 34]));
    Source { path: (!path.is_empty()).then(|| path.into()), screen: (w, h), size, fit, background }
}

/// Gives the lock screen of Windows the picture of the desktop. The lock screen itself stays that of Windows: it guards the
/// session, and nothing may stand in front of it.
pub fn lock_picture() {
    std::thread::spawn(|| {
        let set = || -> Result<()> {
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
            // The main screen always starts at the origin.
            let path = current(RECT::default())?.0;
            let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?;
            LockScreen::SetImageFileAsync(&file)?.join()?;
            Ok(())
        };
        // A plain color is not a picture. Either way, that page shows what the lock screen looks like now.
        if let Err(e) = set() {
            crate::log(&format!("lock screen: {e}"));
        }
        super::apps::open("ms-settings:lockscreen");
    });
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
