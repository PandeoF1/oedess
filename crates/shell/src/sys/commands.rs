//! What menus do: keystrokes, window placement, system shortcuts.

use oedess_core::tiling::{Area, carry, tile};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{IShellDispatch4, Shell, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use super::apps;
use crate::model::{SystemOp, WindowOp};

/// Presses `keys` in order, then releases them in reverse.
pub fn press(keys: &[u16]) {
    let event = |&vk: &u16, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() },
        },
    };
    let all: Vec<INPUT> = keys.iter().map(|k| event(k, false)).chain(keys.iter().rev().map(|k| event(k, true))).collect();
    unsafe { SendInput(&all, size_of::<INPUT>() as i32) };
}

/// Opens a part of Windows by its address: some games make the Windows key disappear, and every shortcut with it. `keys` are for
/// a Windows that does not know the address.
fn reach(address: PCWSTR, keys: &[u16]) {
    let done = unsafe { ShellExecuteW(None, w!("open"), address, None, None, SW_SHOWNORMAL) };
    if done.0 as isize <= 32 {
        press(keys);
    }
}

fn show_desktop() {
    let ask = || unsafe { CoCreateInstance::<_, IShellDispatch4>(&Shell, None, CLSCTX_ALL)?.ToggleDesktop() };
    if ask().is_err() {
        press(&[VK_LWIN.0, b'D' as u16]);
    }
}

pub fn is_on_top(hwnd: isize) -> bool {
    unsafe { GetWindowLongPtrW(HWND(hwnd as _), GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
}

pub fn window(op: WindowOp, hwnd: isize) {
    let h = HWND(hwnd as _);
    unsafe {
        match op {
            WindowOp::ShowDesktop => show_desktop(),
            _ if !IsWindow(Some(h)).as_bool() => (),
            WindowOp::Minimize => apps::minimize(hwnd),
            WindowOp::Close => apps::close(hwnd),
            WindowOp::Maximize => {
                let _ = ShowWindowAsync(h, if IsZoomed(h).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
            }
            WindowOp::OnTop => {
                let after = if is_on_top(hwnd) { HWND_NOTOPMOST } else { HWND_TOPMOST };
                let _ = SetWindowPos(h, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
            }
            WindowOp::Tile(t) => {
                if let Some((a, _)) = area(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)) {
                    restore(h);
                    settle(h, tile(a, t));
                }
            }
            WindowOp::NextScreen => next_screen(h),
        }
    }
}

/// Part of a monitor that windows may use, and the whole of it.
fn area(m: HMONITOR) -> Option<(Area, Area)> {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let r = |r: RECT| [r.left, r.top, r.right, r.bottom];
    unsafe { GetMonitorInfoW(m, &mut i) }.as_bool().then(|| (r(i.rcWork), r(i.rcMonitor)))
}

unsafe fn restore(h: HWND) {
    unsafe {
        if IsZoomed(h).as_bool() || IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
    }
}

/// Outer rectangle, and the part one can see. Windows have an invisible resize border around them.
unsafe fn borders(h: HWND) -> (RECT, RECT) {
    unsafe {
        let (mut outer, mut seen) = (RECT::default(), RECT::default());
        let _ = GetWindowRect(h, &mut outer);
        let size = size_of::<RECT>() as u32;
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, (&mut seen as *mut RECT).cast(), size).is_err() {
            seen = outer;
        }
        (outer, seen)
    }
}

/// Makes the visible part of a window fill `a`: without compensating the border, neighbours would not touch.
unsafe fn settle(h: HWND, [l, t, r, b]: Area) {
    unsafe {
        let (outer, seen) = borders(h);
        let (x, y) = (l - (seen.left - outer.left), t - (seen.top - outer.top));
        let (w, hh) = (r + (outer.right - seen.right) - x, b + (outer.bottom - seen.bottom) - y);
        let _ = SetWindowPos(h, None, x, y, w, hh, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
    }
}

unsafe fn next_screen(h: HWND) {
    unsafe {
        let all: Vec<HMONITOR> = {
            let mut all = crate::screen::places();
            all.sort_by_key(|p| (p.rect.left, p.rect.top));
            all.iter().map(|p| HMONITOR(p.monitor as _)).collect()
        };
        let here = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        let i = all.iter().position(|m| *m == here).unwrap_or(0);
        let (Some((from, _)), Some((to, _))) = (area(here), area(all[(i + 1) % all.len()])) else { return };
        let full = IsZoomed(h).as_bool();
        restore(h);
        let r = borders(h).1;
        settle(h, carry([r.left, r.top, r.right, r.bottom], from, to));
        if full {
            let _ = ShowWindowAsync(h, SW_MAXIMIZE);
        }
    }
}

pub fn system(op: SystemOp) {
    let shutdown = |args| unsafe {
        ShellExecuteW(None, None, w!("shutdown.exe"), args, None, SW_HIDE);
    };
    match op {
        SystemOp::Settings => apps::open("ms-settings:"),
        SystemOp::SoundSettings => apps::open("ms-settings:sound"),
        SystemOp::BluetoothSettings => apps::open("ms-settings:bluetooth"),
        SystemOp::PhoneLink => apps::open("ms-phone:"),
        SystemOp::PhoneSettings => apps::open("ms-settings:mobile-devices"),
        SystemOp::PadSettings => drop(std::process::Command::new("control.exe").arg("joy.cpl").spawn()),
        SystemOp::WallpaperSettings => apps::open("ms-settings:personalization-background"),
        SystemOp::LockPicture => super::wallpaper::lock_picture(),
        SystemOp::DisplaySettings => apps::open("ms-settings:display"),
        SystemOp::NetworkSettings => apps::open("ms-settings:network-status"),
        // The list of networks, with its password prompt.
        SystemOp::WifiSettings => apps::open("ms-availablenetworks:"),
        SystemOp::PowerSettings => apps::open("ms-settings:powersleep"),
        SystemOp::TaskManager | SystemOp::WindowsTaskManager => apps::open("taskmgr.exe"),
        SystemOp::QuickSettings => reach(w!("ms-actioncenter:controlcenter/&showFooter=true"), &[VK_LWIN.0, b'A' as u16]),
        SystemOp::Notifications => reach(w!("ms-actioncenter:"), &[VK_LWIN.0, b'N' as u16]),
        SystemOp::Displays => reach(w!("DisplaySwitch.exe"), &[VK_LWIN.0, b'P' as u16]),
        SystemOp::Screenshot => reach(w!("ms-screenclip:"), &[VK_LWIN.0, VK_SHIFT.0, b'S' as u16]),
        SystemOp::LocationSettings => apps::open("ms-settings:privacy-location"),
        SystemOp::LanguageSettings => apps::open("ms-settings:regionlanguage"),
        SystemOp::About => apps::open("ms-settings:about"),
        SystemOp::Lock => drop(unsafe { LockWorkStation() }),
        SystemOp::Sleep => drop(std::thread::spawn(|| unsafe { SetSuspendState(false, false, false) })),
        SystemOp::SignOut => shutdown(w!("/l")),
        SystemOp::Restart => shutdown(w!("/r /t 0")),
        SystemOp::ShutDown => shutdown(w!("/s /hybrid /t 0")),
    }
}
