//! The Windows key, pressed and released alone; the keys that take a screenshot; and Alt+Tab.
//!
//! Combinations such as Win+R stay what they are, save Win+E when folders are ours. The hook has a thread of its own: Windows waits for its answer at every key
//! press, and a frame being drawn must never delay what the user types.
//!
//! Hooks are asked from the last one set to the first. Some games set one that makes the Windows key disappear, even while they
//! are minimised: ours is set again after them, see `renew`, and what it hears then never reaches Windows.

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::Relaxed};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::window::{WM_LAYOUT, WM_SHOT, WM_SWITCH};

/// A key that exists on no keyboard. Win+this is registered as the shortcut of the launcher: Windows sees a combination, keeps
/// the Start menu closed and lets us take the focus, as for any shortcut.
pub const PHANTOM: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
/// Another one, that nobody listens to: an Alt with nothing between its press and its release opens menus.
const MASK: VIRTUAL_KEY = VIRTUAL_KEY(0x97);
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
/// Win+E is ours.
static FOLDERS: AtomicBool = AtomicBool::new(false);
/// E is still down since then: the keyboard repeats itself.
static HELD: AtomicBool = AtomicBool::new(false);
/// The next Win+phantom stands for Win+E.
static WANTED: AtomicBool = AtomicBool::new(false);
/// The next phantom stands for the Windows key alone, that somebody else has made disappear.
static TAPPED: AtomicBool = AtomicBool::new(false);
/// Sent to the thread of the hook: see `renew`.
const RENEW: u32 = WM_APP + 1;
static OWNER: AtomicIsize = AtomicIsize::new(0);
/// Alt+Tab is ours, and is going on.
static SWITCH: AtomicBool = AtomicBool::new(false);
static TURNING: AtomicBool = AtomicBool::new(false);
/// Delete is still down: the keyboard repeats itself, and each time would be another window.
static CLOSING: AtomicBool = AtomicBool::new(false);
/// When the oldest unanswered `WM_SWITCH` was sent, 0 when there is none.
static ASKED: AtomicU32 = AtomicU32::new(0);

/// What a key does while windows are being switched. Sent as `WM_SWITCH`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Turn {
    Next,
    Previous,
    Left,
    Right,
    Up,
    Down,
    Cancel,
    Done,
    /// Closes the window that is chosen.
    Close,
}

impl Turn {
    pub fn from(n: usize) -> Option<Self> {
        use Turn::*;
        [Next, Previous, Left, Right, Up, Down, Cancel, Done, Close].get(n).copied()
    }
}

/// The application has seen the request: it is awake.
pub fn heard() {
    ASKED.store(0, Relaxed);
}

/// Whether the shortcut that has just come was Win+E.
pub fn folders() -> bool {
    WANTED.swap(false, Relaxed)
}

/// Whether the phantom key that has just come was the Windows key.
pub fn tapped() -> bool {
    TAPPED.swap(false, Relaxed)
}

/// The list has gone for another reason than the keyboard.
pub fn turned() {
    TURNING.store(false, Relaxed);
}

/// What to listen to: the lone Windows key, screenshots, which `owner` hears about as `WM_SHOT`, Alt+Tab, and Win+E.
pub fn listen(owner: HWND, tap: bool, shots: bool, switch: bool, folders: bool) {
    FOLDERS.store(folders, Relaxed);
    SWITCH.store(switch, Relaxed);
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
            let Ok(mut h) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), module, 0) else { return };
            let _ = tx.send(GetCurrentThreadId());
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).0 > 0 {
                // The new one first: nothing typed in between may get past us.
                if m.message == RENEW
                    && let Ok(new) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), module, 0)
                {
                    let _ = UnhookWindowsHookEx(std::mem::replace(&mut h, new));
                }
            }
            let _ = UnhookWindowsHookEx(h);
        });
        rx.recv().ok().map(Self)
    }

    /// Goes back before the hooks that other programs have set since.
    pub fn renew(&self) {
        let _ = unsafe { PostThreadMessageW(self.0, RENEW, WPARAM(0), LPARAM(0)) };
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

/// What a key stroke means for Alt+Tab: `None` when it is not part of it, `Some(None)` when it only has to disappear.
/// `held`: Alt, Control, Shift, Windows.
fn turn(on: bool, key: VIRTUAL_KEY, down: bool, [alt, ctrl, shift, win]: [bool; 4]) -> Option<Option<Turn>> {
    let tab = if shift { Turn::Previous } else { Turn::Next };
    match (on, key, down) {
        (false, VK_TAB, true) => (alt && !ctrl && !win).then_some(Some(tab)),
        (false, ..) => None,
        (_, VK_TAB, true) => Some(Some(tab)),
        (_, VK_TAB, false) => Some(None),
        (_, VK_LEFT, true) => Some(Some(Turn::Left)),
        (_, VK_RIGHT, true) => Some(Some(Turn::Right)),
        (_, VK_UP, true) => Some(Some(Turn::Up)),
        (_, VK_DOWN, true) => Some(Some(Turn::Down)),
        (_, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN, false) => Some(None),
        (_, VK_ESCAPE, true) => Some(Some(Turn::Cancel)),
        (_, VK_DELETE, true) => Some(Some(Turn::Close)),
        (_, VK_DELETE, false) => Some(None),
        (_, VK_LMENU | VK_RMENU | VK_MENU, false) => Some(Some(Turn::Done)),
        _ => None,
    }
}

/// Returns whether the key stroke is to disappear.
unsafe fn switching(key: VIRTUAL_KEY, down: bool, now: u32, held: impl Fn(VIRTUAL_KEY) -> bool) -> bool {
    let on = TURNING.load(Relaxed);
    if !on && (key != VK_TAB || !down) {
        return false;
    }
    let mods = [held(VK_MENU), held(VK_CONTROL), held(VK_SHIFT), held(VK_LWIN) || held(VK_RWIN)];
    let Some(t) = turn(on, key, down, mods) else { return false };
    let asked = ASKED.load(Relaxed);
    if asked != 0 && now.wrapping_sub(asked) > 1500 {
        // Nobody answers. Windows has a list of its own.
        TURNING.store(false, Relaxed);
        return false;
    }
    if key == VK_DELETE && CLOSING.swap(down, Relaxed) && down {
        return true;
    }
    let Some(t) = t else { return true };
    if asked == 0 {
        ASKED.store(now.max(1), Relaxed);
    }
    TURNING.store(!matches!(t, Turn::Cancel | Turn::Done), Relaxed);
    let _ = unsafe { PostMessageW(Some(HWND(OWNER.load(Relaxed) as _)), WM_SWITCH, WPARAM(t as usize), LPARAM(0)) };
    match t {
        // Alt+phantom is a shortcut of ours: with it comes the right to change the window in front.
        Turn::Done => send(&[(PHANTOM, false), (PHANTOM, true), (key, true)]),
        _ => {
            if !on {
                send(&[(MASK, false), (MASK, true)]);
            }
            true
        }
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
                let seen = || held(VK_LWIN) || held(VK_RWIN);
                // Pressed, whether or not Windows has heard of it.
                let win = || seen() || STATE.load(Relaxed) != UP;
                if SWITCH.load(Relaxed) && switching(key, down, k.time, held) {
                    return LRESULT(1);
                }
                if down && SHOTS.load(Relaxed) && (key == VK_SNAPSHOT || key == VK_S && held(VK_SHIFT) && win()) {
                    let _ = PostMessageW(Some(HWND(OWNER.load(Relaxed) as _)), WM_SHOT, WPARAM(0), LPARAM(0));
                }
                // Win+Space, Alt+Shift, Ctrl+Shift: Windows switches when they are released, and tells nobody but the window in front.
                let switches = matches!(key, VK_LWIN | VK_RWIN | VK_SPACE) && STATE.load(Relaxed) == USED
                    || matches!(key, VK_LSHIFT | VK_RSHIFT | VK_LMENU | VK_LCONTROL) && modifiers();
                if !down && switches {
                    let _ = PostMessageW(Some(HWND(OWNER.load(Relaxed) as _)), WM_LAYOUT, WPARAM(0), LPARAM(0));
                }
                if key == VK_E && !down {
                    HELD.store(false, Relaxed);
                } else if key == VK_E && FOLDERS.load(Relaxed) && win() && !modifiers() {
                    STATE.store(USED, Relaxed);
                    if !HELD.swap(true, Relaxed) {
                        WANTED.store(true, Relaxed);
                        // Win+phantom: Windows sees a combination, and gives us the right to come to the front.
                        send(&[(PHANTOM, false), (PHANTOM, true)]);
                    }
                    return LRESULT(1);
                }
                let state = STATE.load(Relaxed);
                let (state, tapped) = next(state, key, down, state == UP && down && modifiers());
                STATE.store(state, Relaxed);
                // The release goes out again after the phantom key. If that fails, the real one must pass: a Windows key that
                // stays down would be far worse than a Start menu.
                if tapped && TAP.load(Relaxed) {
                    if !held(key) {
                        // Its press got lost on the way to Windows. No combination can be made with it.
                        TAPPED.store(true, Relaxed);
                        knock();
                    } else if press(key) {
                        return LRESULT(1);
                    }
                }
            }
        }
        CallNextHookEx(None, code, wp, lp)
    }
}

fn press(win: VIRTUAL_KEY) -> bool {
    send(&[(PHANTOM, false), (PHANTOM, true), (win, true)])
}

/// The shortcut of the launcher, as if the Windows key had just been tapped.
pub fn tap() {
    send(&[(VK_LWIN, false), (PHANTOM, false), (PHANTOM, true), (VK_LWIN, true)]);
}

/// The phantom key alone: a shortcut of ours that no hand can type.
pub fn knock() {
    send(&[(PHANTOM, false), (PHANTOM, true)]);
}

/// Types these keys: which one, and whether it goes up.
fn send(keys: &[(VIRTUAL_KEY, bool)]) -> bool {
    let key = |&(k, up): &(VIRTUAL_KEY, bool)| {
        let extended = if matches!(k, VK_LWIN | VK_RWIN | VK_RMENU) { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
        let dw_flags = if up { KEYEVENTF_KEYUP | extended } else { extended };
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, dwFlags: dw_flags, dwExtraInfo: OURS, ..Default::default() } },
        }
    };
    let all: Vec<INPUT> = keys.iter().map(key).collect();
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
    fn alt_tab_starts_with_alt_and_ends_with_it() {
        let alt = [true, false, false, false];
        assert_eq!(turn(false, VK_TAB, true, alt), Some(Some(Turn::Next)));
        assert_eq!(turn(false, VK_TAB, true, [true, false, true, false]), Some(Some(Turn::Previous)));
        // Tab alone, Ctrl+Alt+Tab, Win+Tab, and Alt let go while nothing is going on.
        for held in [[false; 4], [true, true, false, false], [false, false, false, true]] {
            assert_eq!(turn(false, VK_TAB, true, held), None);
        }
        assert_eq!(turn(false, VK_LMENU, false, alt), None);
        assert_eq!(turn(true, VK_TAB, false, alt), Some(None));
        assert_eq!(turn(true, VK_ESCAPE, true, alt), Some(Some(Turn::Cancel)));
        assert_eq!(turn(true, VK_LMENU, false, alt), Some(Some(Turn::Done)));
        assert_eq!((turn(true, VK_DELETE, true, alt), turn(false, VK_DELETE, true, alt)), (Some(Some(Turn::Close)), None));
        assert_eq!(turn(true, VK_A, true, alt), None);
        assert!((0..9).all(|n| Turn::from(n).unwrap() as usize == n) && Turn::from(9).is_none());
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
