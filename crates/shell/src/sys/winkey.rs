//! The Windows key, pressed and released alone; and the keys that take a screenshot.
//!
//! Combinations such as Win+E stay what they are. The hook has a thread of its own: Windows waits for its answer at every key
//! press, and a frame being drawn must never delay what the user types.

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::Relaxed};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::window::{WM_LAYOUT, WM_SHOT};

/// A key that exists on no keyboard. Win+this is registered as the shortcut of the launcher: Windows sees a combination, keeps
/// the Start menu closed and lets us take the focus, as for any shortcut.
pub const PHANTOM: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
/// Marks our own key strokes.
const OURS: usize = 0x6f65_6465;

/// Not pressed.
const UP: u32 = 0;
/// Pressed, and already part of a combination.
const USED: u32 = 1;
/// One of these, or the code of the key while it is held alone.
static STATE: AtomicU32 = AtomicU32::new(UP);

static TAP: AtomicBool = AtomicBool::new(false);
static SHOTS: AtomicBool = AtomicBool::new(false);
static OWNER: AtomicIsize = AtomicIsize::new(0);

/// What to listen to: the lone Windows key, and screenshots, which `owner` hears about as `WM_SHOT`.
pub fn listen(owner: HWND, tap: bool, shots: bool) {
    OWNER.store(owner.0 as isize, Relaxed);
    TAP.store(tap, Relaxed);
    SHOTS.store(shots, Relaxed);
}

pub struct WinKey(u32);

impl WinKey {
    pub fn start() -> Option<Self> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            STATE.store(UP, Relaxed);
            let module = GetModuleHandleW(None).ok().map(Into::into);
            let Ok(h) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), module, 0) else { return };
            let _ = tx.send(GetCurrentThreadId());
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).0 > 0 {}
            let _ = UnhookWindowsHookEx(h);
        });
        rx.recv().ok().map(Self)
    }
}

impl Drop for WinKey {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.0, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

/// What to do about a key stroke: the new state, and whether the Windows key was tapped.
fn next(state: u32, key: VIRTUAL_KEY, down: bool, modifiers: bool) -> (u32, bool) {
    let win = key == VK_LWIN || key == VK_RWIN;
    match (win, down) {
        (true, true) if state == UP => (if modifiers { USED } else { key.0 as u32 }, false),
        // Held down: the keyboard repeats itself.
        (true, true) if state == key.0 as u32 => (state, false),
        (true, true) => (USED, false),
        (true, false) => (UP, state == key.0 as u32),
        (false, true) if state != UP => (USED, false),
        (false, _) => (state, false),
    }
}

unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
            if k.dwExtraInfo != OURS {
                let down = matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                let held = |k: VIRTUAL_KEY| GetAsyncKeyState(k.0 as i32) < 0;
                let modifiers = || held(VK_CONTROL) || held(VK_SHIFT) || held(VK_MENU);
                let key = VIRTUAL_KEY(k.vkCode as u16);
                let win = || held(VK_LWIN) || held(VK_RWIN);
                if down && SHOTS.load(Relaxed) && (key == VK_SNAPSHOT || key == VK_S && held(VK_SHIFT) && win()) {
                    let _ = PostMessageW(Some(HWND(OWNER.load(Relaxed) as _)), WM_SHOT, WPARAM(0), LPARAM(0));
                }
                // Win+Space, Alt+Shift, Ctrl+Shift: Windows switches when they are released, and tells nobody but the window in front.
                let switches = matches!(key, VK_LWIN | VK_RWIN | VK_SPACE) && STATE.load(Relaxed) == USED
                    || matches!(key, VK_LSHIFT | VK_RSHIFT | VK_LMENU | VK_LCONTROL) && modifiers();
                if !down && switches {
                    let _ = PostMessageW(Some(HWND(OWNER.load(Relaxed) as _)), WM_LAYOUT, WPARAM(0), LPARAM(0));
                }
                let state = STATE.load(Relaxed);
                let (state, tapped) = next(state, key, down, state == UP && down && modifiers());
                STATE.store(state, Relaxed);
                // The release goes out again after the phantom key. If that fails, the real one must pass: a Windows key that
                // stays down would be far worse than a Start menu.
                if tapped && TAP.load(Relaxed) && press(key) {
                    return LRESULT(1);
                }
            }
        }
        CallNextHookEx(None, code, wp, lp)
    }
}

fn press(win: VIRTUAL_KEY) -> bool {
    let key = |k: VIRTUAL_KEY, up: bool| {
        let extended = if k == win { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
        let dw_flags = if up { KEYEVENTF_KEYUP | extended } else { extended };
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, dwFlags: dw_flags, dwExtraInfo: OURS, ..Default::default() } },
        }
    };
    let all = [key(PHANTOM, false), key(PHANTOM, true), key(win, true)];
    unsafe { SendInput(&all, size_of::<INPUT>() as i32) == all.len() as u32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn taps(keys: &[(VIRTUAL_KEY, bool)], modifiers: bool) -> usize {
        let mut state = UP;
        let mut n = 0;
        for (k, down) in keys {
            let r = next(state, *k, *down, modifiers);
            state = r.0;
            n += r.1 as usize;
        }
        assert_eq!(state, UP);
        n
    }

    #[test]
    fn only_a_lone_press_counts() {
        assert_eq!(taps(&[(VK_LWIN, true), (VK_LWIN, true), (VK_LWIN, false), (VK_RWIN, true), (VK_RWIN, false)], false), 2);
        assert_eq!(taps(&[(VK_LWIN, true), (VK_E, true), (VK_E, false), (VK_LWIN, false)], false), 0);
        assert_eq!(taps(&[(VK_LWIN, true), (VK_LWIN, false)], true), 0);
        assert_eq!(taps(&[(VK_LWIN, true), (VK_RWIN, true), (VK_LWIN, false)], false), 0);
        // Released after the Windows key: a fast typist.
        assert_eq!(taps(&[(VK_E, true), (VK_LWIN, true), (VK_E, false), (VK_LWIN, false)], false), 1);
    }
}
