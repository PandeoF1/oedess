//! The title bar of a maximised window, merged into the bar right above it, which shows the same name.
//!
//! Only the title bars that Windows draws: applications with one of their own put tabs and buttons there. The window is marked, so
//! that its title bar can be given back even by another copy of oedess, after a crash.

use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, w};

const MARK: PCWSTR = w!("oedess.caption");

fn style(h: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(h, GWL_STYLE) as u32 }
}

fn marked(h: HWND) -> bool {
    !unsafe { GetPropW(h, MARK) }.is_invalid()
}

/// Whether we hold the title bar of this window. One that has gone full screen since then has given up its frame as well.
pub fn gone(h: HWND) -> bool {
    let s = style(h);
    s & WS_CAPTION.0 != WS_CAPTION.0 && s & WS_THICKFRAME.0 != 0 && marked(h)
}

fn zoomed(h: HWND) -> bool {
    unsafe { IsZoomed(h).as_bool() && !IsIconic(h).as_bool() }
}

/// Whether Windows draws a title bar at the top of this window.
fn drawn(h: HWND) -> bool {
    let whole = WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0;
    if style(h) & whole != whole {
        return false;
    }
    let (mut r, mut p) = (RECT::default(), POINT::default());
    unsafe {
        let dpi = GetDpiForWindow(h);
        let title = GetSystemMetricsForDpi(SM_CYCAPTION, dpi);
        GetWindowRect(h, &mut r).is_ok() && ClientToScreen(h, &mut p).as_bool() && p.y - r.top >= frame(dpi) + title
    }
}

/// Whether Windows has made it cover our bar: it does so when the space left to windows changes. With its title bar back, it can be
/// put in its place again.
fn strays(h: HWND) -> bool {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r).is_ok() && r.top < room(h).top - frame(GetDpiForWindow(h)) - 2 }
}

/// The part of its monitor that windows may use.
fn room(h: HWND) -> RECT {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut i) };
    i.rcWork
}

/// Thickness of the border around a resizable window, off the screen while it is maximised.
fn frame(dpi: u32) -> i32 {
    unsafe { GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) }
}

/// What is to be done about a window: take its title bar, or give it back.
pub fn due(h: HWND, wanted: bool) -> Option<bool> {
    let take = wanted && zoomed(h);
    if gone(h) { (!take || strays(h)).then_some(false) } else { (take && drawn(h)).then_some(true) }
}

/// Does what `due` said. On a thread of its own: Windows waits for the answer of each window.
pub fn settle(jobs: Vec<(isize, bool)>) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if jobs.is_empty() || BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    std::thread::spawn(move || {
        for (h, take) in jobs {
            let h = HWND(h as _);
            // Things may have changed on the way.
            if due(h, take) == Some(take) {
                if take { self::take(h) } else { give(h) }
            }
        }
        BUSY.store(false, Ordering::Release);
    });
}

fn take(h: HWND) {
    unsafe {
        // A program that does not answer would keep us waiting; one that runs as an administrator refuses the mark.
        if IsHungAppWindow(h).as_bool() || SetPropW(h, MARK, Some(HANDLE(1 as _))).is_err() {
            return;
        }
        SetWindowLongPtrW(h, GWL_STYLE, (style(h) & !WS_CAPTION.0) as isize);
        // Without a title bar, Windows would let it cover the whole monitor.
        let mut r = room(h);
        let still = if r.right > r.left { SET_WINDOW_POS_FLAGS(0) } else { SWP_NOMOVE | SWP_NOSIZE };
        // The frame is a little thinner than it was.
        let _ = AdjustWindowRectExForDpi(&mut r, WINDOW_STYLE(style(h)), false, WINDOW_EX_STYLE(0), GetDpiForWindow(h));
        redraw(h, [r.left, r.top, r.right - r.left, r.bottom - r.top], still);
    }
}

fn give(h: HWND) {
    unsafe {
        if IsHungAppWindow(h).as_bool() {
            return;
        }
        SetWindowLongPtrW(h, GWL_STYLE, (style(h) | WS_CAPTION.0) as isize);
        let _ = RemovePropW(h, MARK);
        redraw(h, [0; 4], SWP_NOMOVE | SWP_NOSIZE);
    }
}

unsafe fn redraw(h: HWND, [x, y, w, hh]: [i32; 4], still: SET_WINDOW_POS_FLAGS) {
    let how = still | SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    let _ = unsafe { SetWindowPos(h, None, x, y, w, hh, how) };
}

/// Every window gets its title bar back.
pub fn give_back() {
    unsafe extern "system" fn each(h: HWND, _: LPARAM) -> BOOL {
        if gone(h) {
            give(h);
        }
        true.into()
    }
    let _ = unsafe { EnumWindows(Some(each), LPARAM(0)) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn wait() {
        let mut m = MSG::default();
        for _ in 0..30 {
            while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&m) };
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Shows a window for a few seconds: by hand only.
    #[test]
    #[ignore]
    fn a_title_bar_goes_and_comes_back() {
        unsafe {
            let how = WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_MAXIMIZE;
            let h = CreateWindowExW(WS_EX_NOACTIVATE, w!("STATIC"), w!("caption test"), how, -1700, 700, 600, 400, None, None, None, None);
            let h = h.unwrap();
            let _ = ShowWindow(h, SW_MAXIMIZE);
            wait();
            let inside = || {
                let (mut r, mut p) = (RECT::default(), POINT::default());
                let _ = (GetClientRect(h, &mut r), ClientToScreen(h, &mut p));
                [p.x, p.y, p.x + r.right, p.y + r.bottom]
            };
            let work = room(h);
            let before = inside();
            assert_eq!(due(h, true), Some(true));
            take(h);
            wait();
            assert!(gone(h) && zoomed(h) && due(h, true).is_none());
            assert_eq!(inside(), [work.left, work.top, work.right, work.bottom]);
            // Minimised, then back.
            let _ = ShowWindow(h, SW_MINIMIZE);
            wait();
            assert_eq!(due(h, true), Some(false));
            give(h);
            let _ = ShowWindow(h, SW_RESTORE);
            wait();
            assert!(!gone(h) && zoomed(h));
            assert_eq!(inside(), before);
            take(h);
            wait();
            // Restored to its own size.
            let _ = ShowWindow(h, SW_RESTORE);
            wait();
            assert_eq!(due(h, true), Some(false));
            give(h);
            wait();
            assert!(due(h, true).is_none() && !gone(h) && style(h) & WS_CAPTION.0 == WS_CAPTION.0);
            let _ = DestroyWindow(h);
        }
    }
}
