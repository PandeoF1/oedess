//! Notification icons of background applications.
//!
//! Applications look for a window of class `Shell_TrayWnd` and send it their icons. We put a window of that class in front
//! of the real one, note what goes by, and pass every message on: Explorer keeps working as if we were not there, and gets
//! everything back untouched when we leave.

use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;

use oedess_core::icon;
use oedess_core::tray::{self as wire, Change};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use super::{apps, pictures, taskbar};
use crate::gfx::icons::SIDE;

pub struct Icon {
    /// Ours, never used twice.
    pub key: u32,
    /// File name of the program, in lower case and without its extension.
    pub program: String,
    /// Part of Windows itself.
    pub system: bool,
    window: u32,
    id: u32,
    guid: Option<[u8; 16]>,
    callback: u32,
    version: u32,
    hidden: bool,
    pub tip: String,
    drawn: bool,
    /// Its picture, when it has changed since it was last taken.
    pub fresh: Option<Vec<u8>>,
    /// See `TrayIcon::fine`.
    pub fine: bool,
    /// See `icon::is_battery`.
    pub battery: bool,
    /// The program, and how many more times its own picture is worth comparing.
    exe: String,
    tries: u8,
    print: u64,
    /// Where it was last clicked, in pixels.
    place: Option<[i32; 4]>,
}

#[derive(Default)]
struct State {
    icons: Vec<Icon>,
    /// Where to announce changes.
    owner: isize,
    message: u32,
    keys: u32,
    clicked: Option<(u32, Instant)>,
}

thread_local!(static STATE: RefCell<State> = RefCell::default());

pub struct Tray {
    hwnd: HWND,
}

impl Tray {
    pub fn new(owner: HWND, message: u32) -> Result<Self> {
        unsafe {
            STATE.with_borrow_mut(|s| *s = State { owner: owner.0 as isize, message, ..State::default() });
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
            taskbar::IN_FRONT.store(hwnd.0 as isize, Relaxed);
            me.raise();
            me.ask_again();
            Ok(me)
        }
    }

    /// `FindWindow` returns the frontmost match: stay in front.
    pub fn raise(&self) {
        let _ = unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
    }

    /// Well-behaved applications answer this by adding their icon again, which is how we learn about the existing ones.
    pub fn ask_again(&self) {
        let _ = unsafe { SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0)) };
    }

    pub fn with_icons<R>(&self, f: impl FnOnce(&mut Vec<Icon>) -> R) -> R {
        STATE.with_borrow_mut(|s| f(&mut s.icons))
    }

    /// Forgets the icons of applications that died without cleaning up. Says whether there were any.
    pub fn reap(&self) -> bool {
        self.with_icons(|icons| {
            let n = icons.len();
            icons.retain(|i| unsafe { IsWindow(Some(HWND(i.window as usize as _))) }.as_bool());
            icons.len() != n
        })
    }

    /// Clicks an icon on behalf of the user. `place` is where it is, in pixels; `exact` when it is there itself.
    pub fn click(&self, key: u32, right: bool, place: Option<[i32; 4]>, exact: bool) {
        STATE.with_borrow_mut(|s| {
            let twice =
                s.clicked.take().is_some_and(|(k, t)| k == key && t.elapsed().as_millis() < unsafe { GetDoubleClickTime() } as u128);
            if !right && !twice {
                s.clicked = Some((key, Instant::now()));
            }
            let Some(i) = s.icons.iter_mut().find(|i| i.key == key) else { return };
            i.place = place.or(i.place);
            let h = HWND(i.window as usize as _);
            unsafe {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                let _ = AllowSetForegroundWindow(pid);
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                // Clicked from the keyboard or by a screen reader: the pointer is elsewhere.
                if let (Some([l, t, r, b]), true) = (i.place, exact)
                    && !(l..=r).contains(&p.x) | !(t..=b).contains(&p.y)
                {
                    p = POINT { x: (l + r) / 2, y: (t + b) / 2 };
                }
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
                    post(if twice { WM_LBUTTONDBLCLK } else { WM_LBUTTONDOWN });
                    post(WM_LBUTTONUP);
                    if i.version >= 3 && !twice {
                        post(WM_USER); // NIN_SELECT
                    }
                }
            }
        })
    }
}

impl Icon {
    pub fn visible(&self) -> bool {
        !self.hidden && self.drawn
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        taskbar::IN_FRONT.store(0, Relaxed);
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
                // 1 = Shell_NotifyIcon, 3 = Shell_NotifyIconGetRect; the appbar requests are none of our business.
                if !c.lpData.is_null() {
                    let data = std::slice::from_raw_parts(c.lpData.cast(), c.cbData as usize);
                    match c.dwData {
                        1 => note(data),
                        3 => {
                            if let Some((x, y)) = locate(data) {
                                return LRESULT(((x as u32 & 0xffff) | (y as u32 & 0xffff) << 16) as isize);
                            }
                        }
                        _ => {}
                    }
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
    // An Explorer that is still starting does not survive some of these, and would start over again and again. The applications
    // are asked for their icons once more when it is ready: see `ask_again`.
    let Some(real) = taskbar::main_bar().filter(|h| taskbar::settled(*h)) else { return LRESULT(1) };
    let mut out = 0;
    // Bounded: a busy Explorer must not freeze the dock.
    unsafe { SendMessageTimeoutW(real, m, wp, lp, SMTO_ABORTIFHUNG, 1000, Some(&mut out)) };
    LRESULT(out as isize)
}

/// The place or the size of an icon the user has clicked in our bar. Explorer would answer with a place on its hidden taskbar.
fn locate(data: &[u8]) -> Option<(i32, i32)> {
    let w = wire::whereabouts(data)?;
    STATE.with(|s| {
        let s = s.try_borrow().ok()?;
        let same = |i: &&Icon| if w.guid.is_some() { i.guid == w.guid } else { (i.window, i.id) == (w.window, w.id) };
        let [l, t, r, b] = s.icons.iter().find(same)?.place?;
        Some(if w.size { (r - l, b - t) } else { (l, t) })
    })
}

/// The program a window belongs to, and whether it is a part of Windows.
fn owner_of(window: u32) -> (String, bool, String) {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(HWND(window as usize as _), Some(&mut pid)) };
    let Some(path) = apps::exe_of(pid) else { return Default::default() };
    // A dot would mean something else in the configuration file.
    let name = path.file_stem().map(|s| s.to_string_lossy().to_lowercase().replace('.', "_")).unwrap_or_default();
    let windows = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()).to_lowercase() + "\\";
    let path = path.to_string_lossy().into_owned();
    (name, path.to_lowercase().starts_with(&windows), path)
}

fn note(data: &[u8]) {
    let Some(n) = wire::parse(data) else { return };
    // Read the pixels before borrowing: drawing an icon may pump messages.
    let handle = n.icon.filter(|i| *i != 0).map(|i| HICON(i as usize as _));
    let pixels = handle.and_then(|i| pictures::of_icon(i, true));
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
                    let (program, system, exe) = owner_of(n.window);
                    s.keys += 1;
                    let key = s.keys;
                    s.icons.push(Icon {
                        key,
                        program,
                        system,
                        window: n.window,
                        id: n.id,
                        guid: n.guid,
                        callback: 0,
                        version: 0,
                        hidden: false,
                        tip: String::new(),
                        drawn: false,
                        fresh: None,
                        fine: false,
                        battery: false,
                        exe,
                        tries: 6,
                        print: 0,
                        place: None,
                    });
                    s.icons.len() - 1
                });
                let icon = &mut s.icons[i];
                icon.callback = n.callback.unwrap_or(icon.callback);
                icon.hidden = n.hidden.unwrap_or(icon.hidden);
                if let Some(t) = n.tip {
                    icon.tip = t;
                }
                if let Some(px) = pixels {
                    let mut h = DefaultHasher::new();
                    px.hash(&mut h);
                    let print = h.finish();
                    // Many send the same picture again and again.
                    if !icon.drawn || icon.print != print {
                        let program = || if icon.tries > 0 && !icon.system { pictures::finer(&px, &icon.exe) } else { None };
                        let finer = if icon.tries > 0 { handle.and_then(pictures::from_origin).or_else(program) } else { None };
                        icon.tries = icon.tries.saturating_sub(1);
                        icon.battery = icon::is_battery(&px, SIDE);
                        let best = finer.as_ref().unwrap_or(&px);
                        let alone = if icon.system { None } else { icon::emblem(best, SIDE) };
                        icon.fine = finer.is_some() || alone.is_some();
                        (icon.drawn, icon.print, icon.fresh) = (true, print, alone.or(finer).or(Some(px)));
                    }
                }
            }
        }
        let _ = unsafe { PostMessageW(Some(HWND(s.owner as _)), s.message, WPARAM(0), LPARAM(0)) };
    });
}
