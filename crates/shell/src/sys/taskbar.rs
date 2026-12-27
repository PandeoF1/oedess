//! Hiding the Windows taskbar, putting it back whatever happens, and reserving screen space.

use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::time::Duration;

use windows::Win32::Foundation::{COLORREF, CloseHandle, FILETIME, HWND, LPARAM, RECT};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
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

/// How long Explorer is left alone after it has started.
pub const STARTING: Duration = Duration::from_secs(10);

/// Whether the Explorer behind this taskbar has had the time to start.
pub fn settled(h: HWND) -> bool {
    // Asked for every message passed on: once true, it stays so for as long as the window lives.
    static KNOWN: AtomicIsize = AtomicIsize::new(0);
    if KNOWN.load(Relaxed) == h.0 as isize {
        return true;
    }
    let settled = unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return true };
        let [mut born, mut a, mut b, mut c] = [FILETIME::default(); 4];
        let known = GetProcessTimes(p, &mut born, &mut a, &mut b, &mut c).is_ok();
        let _ = CloseHandle(p);
        let at = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
        !known || at(GetSystemTimeAsFileTime()).saturating_sub(at(born)) as u128 > STARTING.as_nanos() / 100
    };
    if settled {
        KNOWN.store(h.0 as isize, Relaxed);
    }
    settled
}

/// Our window that stands in front of the taskbar to see the icons go by. See `tray`.
pub static IN_FRONT: AtomicIsize = AtomicIsize::new(0);

/// `SHAppBarMessage`, to Explorer itself. The request goes to the first window that looks like a taskbar, and part of it can only be
/// read by the process it was meant for: by way of our own window, Explorer agrees to everything and reserves nothing.
unsafe fn ask(message: u32, d: &mut APPBARDATA) -> usize {
    let ours = HWND(IN_FRONT.load(Relaxed) as _);
    let place = |after: HWND| unsafe {
        if !ours.is_invalid() {
            let _ = SetWindowPos(ours, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    };
    place(HWND_BOTTOM);
    let r = unsafe { SHAppBarMessage(message, d) };
    place(HWND_TOPMOST);
    r
}

fn data(hwnd: HWND) -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, ..Default::default() }
}

/// Hides the taskbars and returns the state to give back to [`show`].
pub fn hide() -> u32 {
    unsafe {
        let mut d = data(HWND::default());
        let state = ask(ABM_GETSTATE, &mut d) as u32;
        rehide();
        state
    }
}

/// In auto-hide mode the taskbar gives its strip of the screen back to the windows.
fn give_space_back() {
    let mut d = data(main_bar().unwrap_or_default());
    d.lParam = LPARAM(ABS_AUTOHIDE as isize);
    unsafe { ask(ABM_SETSTATE, &mut d) };
}

/// Explorer shows its taskbars for a second whenever the space left to windows changes, on every monitor: without colour, nobody
/// sees them flash.
unsafe fn fade(h: HWND, alpha: u8) {
    unsafe {
        let (mut now, mut how) = (255, LWA_ALPHA);
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let layered = ex as u32 & WS_EX_LAYERED.0 != 0;
        let known = layered && GetLayeredWindowAttributes(h, None, Some(&mut now), Some(&mut how)).is_ok() && how.contains(LWA_ALPHA);
        if known && now == alpha || !known && alpha == 255 {
            return;
        }
        if !layered {
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
        }
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), alpha, LWA_ALPHA);
    }
}

/// Explorer brings its taskbar back now and then; this sends it away again.
pub fn rehide() {
    unsafe {
        if ask(ABM_GETSTATE, &mut data(HWND::default())) as u32 & ABS_AUTOHIDE == 0 {
            give_space_back();
        }
        for h in bars() {
            fade(h, 0);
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
        ask(ABM_SETSTATE, &mut d);
        for h in bars() {
            fade(h, 255);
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
    super::caption::give_back();
    super::notices::veil(false);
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
        unsafe { ask(ABM_NEW, &mut d) };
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
            ask(ABM_QUERYPOS, &mut d);
            self.slice(&mut d.rc);
            ask(ABM_SETPOS, &mut d);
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
        unsafe { ask(ABM_REMOVE, &mut data(self.hwnd)) };
    }
}
