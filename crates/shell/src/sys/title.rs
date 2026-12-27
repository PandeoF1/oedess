//! A right click on the title bar of any window, for a menu of ours.
//!
//! Windows asks the hook about every movement of the mouse: it answers at once, on a thread of its own, and is taken away while
//! a game fills the screen. The window itself says what is under the pointer: tabs and buttons in a title bar keep their click.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::*;

use super::winkey;

/// The window that was clicked, until the application takes it.
static CLICKED: AtomicIsize = AtomicIsize::new(0);
/// The press was ours: so is the release.
static HELD: AtomicBool = AtomicBool::new(false);

pub fn take() -> Option<isize> {
    Some(CLICKED.swap(0, Relaxed)).filter(|h| *h != 0)
}

pub struct TitleHook(u32);

impl TitleHook {
    pub fn start() -> Option<Self> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            HELD.store(false, Relaxed);
            let module = GetModuleHandleW(None).ok().map(Into::into);
            let Ok(h) = SetWindowsHookExW(WH_MOUSE_LL, Some(hook), module, 0) else { return };
            let _ = tx.send(GetCurrentThreadId());
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).0 > 0 {}
            let _ = UnhookWindowsHookEx(h);
        });
        rx.recv().ok().map(Self)
    }
}

impl Drop for TitleHook {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.0, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match wp.0 as u32 {
            WM_RBUTTONDOWN if code == HC_ACTION as i32 => {
                let at = (*(lp.0 as *const MSLLHOOKSTRUCT)).pt;
                // With a key held, the menu of Windows is still there.
                let keys = [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN];
                let free = keys.iter().all(|k| GetAsyncKeyState(k.0 as i32) >= 0);
                if let Some(h) = free.then(|| titled(at)).flatten() {
                    CLICKED.store(h.0 as isize, Relaxed);
                    HELD.store(true, Relaxed);
                    return LRESULT(1);
                }
            }
            WM_RBUTTONUP if code == HC_ACTION as i32 && HELD.swap(false, Relaxed) => {
                // As a shortcut, with the right to come to the front.
                winkey::knock();
                return LRESULT(1);
            }
            _ => {}
        }
        CallNextHookEx(None, code, wp, lp)
    }
}

/// The window whose title bar this is.
unsafe fn titled(at: POINT) -> Option<HWND> {
    unsafe {
        let child = WindowFromPoint(at);
        let root = GetAncestor(child, GA_ROOT);
        let mut pid = 0;
        GetWindowThreadProcessId(root, Some(&mut pid));
        if root.is_invalid() || pid == GetCurrentProcessId() {
            return None;
        }
        // Some have a child for their title bar, others answer for the pictures above theirs.
        let title = |h: HWND| {
            let mut hit = 0;
            let place = (at.y as u32 & 0xffff) << 16 | at.x as u32 & 0xffff;
            let r = SendMessageTimeoutW(h, WM_NCHITTEST, WPARAM(0), LPARAM(place as i32 as isize), SMTO_ABORTIFHUNG, 60, Some(&mut hit));
            r.0 != 0 && hit as u32 == HTCAPTION
        };
        (title(root) || child != root && title(child)).then_some(root)
    }
}
