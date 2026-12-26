//! Notification icons of background applications.
//!
//! Applications look for a window of class `Shell_TrayWnd` and send it their icons. We put a window of that class in front
//! of the real one, note what goes by, and pass every message on: Explorer keeps working as if we were not there, and gets
//! everything back untouched when we leave.

use std::cell::RefCell;

use oedess_core::tray::{self as wire, Change};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use super::{pictures, taskbar};

pub struct Icon {
    window: u32,
    id: u32,
    guid: Option<[u8; 16]>,
    callback: u32,
    version: u32,
    hidden: bool,
    pub tip: String,
    pub pixels: Option<Vec<u8>>,
}

#[derive(Default)]
struct State {
    icons: Vec<Icon>,
    /// Where to announce changes.
    owner: isize,
    message: u32,
}

thread_local!(static STATE: RefCell<State> = RefCell::default());

pub struct Tray {
    hwnd: HWND,
}

impl Tray {
    pub fn new(owner: HWND, message: u32) -> Result<Self> {
        unsafe {
            STATE.with_borrow_mut(|s| *s = State { icons: Vec::new(), owner: owner.0 as isize, message });
            let instance = GetModuleHandleW(None)?.into();
            let class =
                WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: w!("Shell_TrayWnd"), ..Default::default() };
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                w!("Shell_TrayWnd"),
                None,
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                None,
            )?;
            // Icons arrive as WM_COPYDATA, including from programs with fewer rights than us.
            let _ = ChangeWindowMessageFilterEx(hwnd, WM_COPYDATA, MSGFLT_ALLOW, None);
            let me = Self { hwnd };
            me.raise();
            // Well-behaved applications answer this by adding their icon again, which is how we learn about the existing ones.
            let _ = SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0));
            Ok(me)
        }
    }

    /// `FindWindow` returns the frontmost match: stay in front.
    pub fn raise(&self) {
        let _ = unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
    }

    /// Visits the icons to show, dropping those whose application has died without cleaning up.
    pub fn with_icons<R>(&self, f: impl FnOnce(&mut Vec<Icon>) -> R) -> R {
        STATE.with_borrow_mut(|s| {
            s.icons.retain(|i| unsafe { IsWindow(Some(HWND(i.window as usize as _))) }.as_bool());
            f(&mut s.icons)
        })
    }

    /// Clicks the `index`-th visible icon on behalf of the user.
    pub fn click(&self, index: usize, right: bool) {
        STATE.with_borrow(|s| {
            let Some(i) = s.icons.iter().filter(|i| i.visible()).nth(index) else { return };
            let h = HWND(i.window as usize as _);
            unsafe {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                let _ = AllowSetForegroundWindow(pid);
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                let post = |event: u32| {
                    // Version 4 icons get the position and the event packed the new way.
                    let (wp, lp) = if i.version >= 4 {
                        ((p.x as usize & 0xffff) | (p.y as usize & 0xffff) << 16, (event | i.id << 16) as isize)
                    } else {
                        (i.id as usize, event as isize)
                    };
                    let _ = PostMessageW(Some(h), i.callback, WPARAM(wp), LPARAM(lp));
                };
                if right {
                    post(WM_RBUTTONDOWN);
                    post(WM_RBUTTONUP);
                    if i.version >= 3 {
                        post(WM_CONTEXTMENU);
                    }
                } else {
                    post(WM_LBUTTONDOWN);
                    post(WM_LBUTTONUP);
                    if i.version >= 3 {
                        post(WM_USER); // NIN_SELECT
                    }
                }
            }
        })
    }
}

impl Icon {
    pub fn visible(&self) -> bool {
        !self.hidden && self.pixels.is_some()
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    thread_local!(static CREATED: u32 = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
    unsafe {
        match m {
            // Explorer announcing itself, or us: no need to tell it.
            _ if m == CREATED.with(|c| *c) => LRESULT(0),
            WM_COPYDATA => {
                let c = &*(lp.0 as *const COPYDATASTRUCT);
                // 1 = Shell_NotifyIcon; the others are appbar requests and icon lookups, which are none of our business.
                if c.dwData == 1 && !c.lpData.is_null() {
                    note(std::slice::from_raw_parts(c.lpData.cast(), c.cbData as usize));
                }
                forward(m, wp, lp)
            }
            // Private messages the shell exchanges with its taskbar.
            WM_USER..0x8000 | 0xC000..=0xFFFF => forward(m, wp, lp),
            _ => DefWindowProcW(h, m, wp, lp),
        }
    }
}

unsafe fn forward(m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(real) = taskbar::main_bar() else { return LRESULT(1) };
    let mut out = 0;
    // Bounded: a busy Explorer must not freeze the dock.
    unsafe { SendMessageTimeoutW(real, m, wp, lp, SMTO_ABORTIFHUNG, 1000, Some(&mut out)) };
    LRESULT(out as isize)
}

fn note(data: &[u8]) {
    let Some(n) = wire::parse(data) else { return };
    // Read the pixels before borrowing: drawing an icon may pump messages.
    let pixels = n.icon.filter(|i| *i != 0).and_then(|i| pictures::from_hicon(HICON(i as usize as _), 32));
    STATE.with(|s| {
        let Ok(mut s) = s.try_borrow_mut() else { return };
        let same = |i: &Icon| if n.guid.is_some() { i.guid == n.guid } else { (i.window, i.id) == (n.window, n.id) };
        let at = s.icons.iter().position(same);
        match (n.change, at) {
            (Change::Delete, Some(i)) => drop(s.icons.remove(i)),
            (Change::Delete, None) => return,
            (Change::SetVersion, Some(i)) => s.icons[i].version = n.version,
            (Change::SetVersion, None) => return,
            (_, at) => {
                let i = at.unwrap_or_else(|| {
                    s.icons.push(Icon {
                        window: n.window,
                        id: n.id,
                        guid: n.guid,
                        callback: 0,
                        version: 0,
                        hidden: false,
                        tip: String::new(),
                        pixels: None,
                    });
                    s.icons.len() - 1
                });
                let icon = &mut s.icons[i];
                icon.callback = n.callback.unwrap_or(icon.callback);
                icon.hidden = n.hidden.unwrap_or(icon.hidden);
                if let Some(t) = n.tip {
                    icon.tip = t;
                }
                if pixels.is_some() {
                    icon.pixels = pixels;
                }
            }
        }
        let _ = unsafe { PostMessageW(Some(HWND(s.owner as _)), s.message, WPARAM(0), LPARAM(0)) };
    });
}
