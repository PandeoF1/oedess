//! Hiding the Windows taskbar, putting it back whatever happens, and reserving screen space.

use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const CLASSES: [PCWSTR; 2] = [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")];

/// The real taskbars, leaving out the stand-in that `tray.rs` creates with the same class name.
fn bars() -> Vec<HWND> {
    let mut out = Vec::new();
    for class in CLASSES {
        let mut prev = None;
        while let Ok(h) = unsafe { FindWindowExW(None, prev, class, PCWSTR::null()) } {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            if pid != std::process::id() {
                out.push(h);
            }
            prev = Some(h);
        }
    }
    out
}

pub fn main_bar() -> Option<HWND> {
    bars().into_iter().next()
}

fn data(hwnd: HWND) -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, ..Default::default() }
}

/// Hides the taskbars and returns the state to give back to [`show`].
pub fn hide() -> u32 {
    unsafe {
        let mut d = data(HWND::default());
        let state = SHAppBarMessage(ABM_GETSTATE, &mut d) as u32;
        rehide();
        state
    }
}

/// In auto-hide mode the taskbar gives its strip of the screen back to the windows.
pub fn give_space_back() {
    let mut d = data(main_bar().unwrap_or_default());
    d.lParam = LPARAM(ABS_AUTOHIDE as isize);
    unsafe { SHAppBarMessage(ABM_SETSTATE, &mut d) };
}

/// Explorer brings its taskbar back now and then; this sends it away again.
pub fn rehide() {
    unsafe {
        if SHAppBarMessage(ABM_GETSTATE, &mut data(HWND::default())) as u32 & ABS_AUTOHIDE == 0 {
            give_space_back();
        }
        for h in bars() {
            if IsWindowVisible(h).as_bool() {
                let _ = ShowWindowAsync(h, SW_HIDE);
            }
        }
    }
}

pub fn show(state: u32) {
    unsafe {
        let mut d = data(main_bar().unwrap_or_default());
        d.lParam = LPARAM(state as isize);
        SHAppBarMessage(ABM_SETSTATE, &mut d);
        for h in bars() {
            let _ = ShowWindowAsync(h, SW_SHOWNA);
        }
    }
}

/// Starts a second, idle copy of this program whose only job is to put the taskbar back if we die without doing it.
pub fn start_guard(state: u32) {
    use std::os::windows::process::CommandExt;
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe)
            .args(["--guard", &std::process::id().to_string(), &state.to_string()])
            .creation_flags(CREATE_NO_WINDOW.0 | DETACHED_PROCESS.0)
            .spawn();
    }
}

/// Body of the guard process.
pub fn guard(pid: u32, state: u32) {
    wait_for(pid);
    show(state);
    super::desktop::show_explorers();
    super::displays::give_back();
}

/// Blocks until process `pid` has ended.
pub fn wait_for(pid: u32) {
    unsafe {
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(p, INFINITE);
        }
    }
}

/// A strip of screen that maximised windows leave free.
pub struct Strip {
    hwnd: HWND,
    edge: u32,
    pub thickness: i32,
}

pub const NOTIFY: u32 = WM_APP + 1;

impl Strip {
    pub fn new(hwnd: HWND, edge: u32) -> Self {
        let mut d = data(hwnd);
        d.uCallbackMessage = NOTIFY;
        unsafe { SHAppBarMessage(ABM_NEW, &mut d) };
        Self { hwnd, edge, thickness: 0 }
    }

    /// Reserves `thickness` pixels of `monitor`.
    pub fn reserve(&mut self, monitor: RECT, thickness: i32) {
        self.thickness = thickness;
        let mut d = data(self.hwnd);
        d.uEdge = self.edge;
        d.rc = monitor;
        unsafe {
            // The system may push us away from another bar; keep the thickness either way.
            self.slice(&mut d.rc);
            SHAppBarMessage(ABM_QUERYPOS, &mut d);
            self.slice(&mut d.rc);
            SHAppBarMessage(ABM_SETPOS, &mut d);
        }
    }
}

impl Strip {
    pub fn edge(&self) -> u32 {
        self.edge
    }

    /// Keeps only the strip along the edge.
    fn slice(&self, r: &mut RECT) {
        match self.edge {
            ABE_TOP => r.bottom = r.top + self.thickness,
            ABE_LEFT => r.right = r.left + self.thickness,
            ABE_RIGHT => r.left = r.right - self.thickness,
            _ => r.top = r.bottom - self.thickness,
        }
    }
}

impl Drop for Strip {
    fn drop(&mut self) {
        unsafe { SHAppBarMessage(ABM_REMOVE, &mut data(self.hwnd)) };
    }
}
