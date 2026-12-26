//! What menus do: keystrokes, window placement, system shortcuts.

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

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

pub fn window(op: WindowOp, hwnd: isize) {
    let h = HWND(hwnd as _);
    unsafe {
        match op {
            WindowOp::ShowDesktop => press(&[VK_LWIN.0, b'D' as u16]),
            _ if !IsWindow(Some(h)).as_bool() => (),
            WindowOp::Minimize => apps::minimize(hwnd),
            WindowOp::Close => apps::close(hwnd),
            WindowOp::Maximize => {
                let _ = ShowWindowAsync(h, if IsZoomed(h).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
            }
            WindowOp::OnTop => {
                let on = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
                let after = if on { HWND_NOTOPMOST } else { HWND_TOPMOST };
                let _ = SetWindowPos(h, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
            }
            WindowOp::Left | WindowOp::Right => half(h, op == WindowOp::Left),
        }
    }
}

unsafe fn half(h: HWND, left: bool) {
    unsafe {
        if IsZoomed(h).as_bool() || IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() {
            return;
        }
        // Windows have an invisible resize border; without compensating it, halves would not touch.
        let (mut outer, mut seen) = (RECT::default(), RECT::default());
        let _ = GetWindowRect(h, &mut outer);
        let size = size_of::<RECT>() as u32;
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, (&mut seen as *mut RECT).cast(), size).is_err() {
            seen = outer;
        }
        let a = m.rcWork;
        let mid = (a.left + a.right) / 2;
        let (l, r) = if left { (a.left, mid) } else { (mid, a.right) };
        let (x, y) = (l - (seen.left - outer.left), a.top - (seen.top - outer.top));
        let (w, hh) = (r + (outer.right - seen.right) - x, a.bottom + (outer.bottom - seen.bottom) - y);
        let _ = SetWindowPos(h, None, x, y, w, hh, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
    }
}

pub fn system(op: SystemOp) {
    let win = |c: u16| press(&[VK_LWIN.0, c]);
    let shutdown = |args| unsafe {
        ShellExecuteW(None, None, w!("shutdown.exe"), args, None, SW_HIDE);
    };
    match op {
        SystemOp::Settings => apps::open("ms-settings:"),
        SystemOp::SoundSettings => apps::open("ms-settings:sound"),
        SystemOp::NetworkSettings => apps::open("ms-settings:network-status"),
        SystemOp::PowerSettings => apps::open("ms-settings:powersleep"),
        SystemOp::TaskManager => apps::open("taskmgr.exe"),
        SystemOp::Search => win(b'S' as u16),
        SystemOp::QuickSettings => win(b'A' as u16),
        SystemOp::Calendar => win(b'N' as u16),
        SystemOp::NextInput => win(VK_SPACE.0),
        SystemOp::Lock => drop(unsafe { LockWorkStation() }),
        SystemOp::Sleep => drop(std::thread::spawn(|| unsafe { SetSuspendState(false, false, false) })),
        SystemOp::Restart => shutdown(w!("/r /t 0")),
        SystemOp::ShutDown => shutdown(w!("/s /hybrid /t 0")),
    }
}
