//! The notifications Windows keeps: who sent them, and what they say. Nothing of it is written down, nor leaves this computer.

use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, channel};

use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
use windows::UI::Notifications::{NotificationKinds, UserNotification};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
use windows::Win32::UI::Shell::{QUNS_ACCEPTS_NOTIFICATIONS, QUNS_APP, QUNS_QUIET_TIME, SHQueryUserNotificationState};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{GUID, HSTRING, PCWSTR, Result, h, s, w};

use super::wide;
use crate::model::Notice;

/// No more than one can go through.
const KEPT: usize = 40;

/// What the counter of the notification centre goes by. Windows only tells packaged applications that one has come: this signal,
/// which is not documented, reaches everyone.
const CHANGED: u64 = 0x0D83_063E_A3BC_1035;
/// Do not disturb: 0 is off.
const QUIET: u64 = 0x0D83_063E_A3BF_1C75;

type Heard = unsafe extern "system" fn(u64, u32, *const GUID, *const c_void, *const c_void, u32) -> i32;
type Subscribe = unsafe extern "system" fn(*mut *mut c_void, u64, u32, Heard, *const c_void, *const GUID, u32, u32) -> i32;
type Unsubscribe = unsafe extern "system" fn(*mut c_void) -> i32;
type Query = unsafe extern "system" fn(*const u64, *const GUID, *const c_void, *mut u32, *mut u32, *mut u32) -> i32;

static WINDOW: AtomicIsize = AtomicIsize::new(0);
static MESSAGE: AtomicIsize = AtomicIsize::new(0);

unsafe extern "system" fn heard(_: u64, _: u32, _: *const GUID, _: *const c_void, _: *const c_void, _: u32) -> i32 {
    let _ = unsafe { PostMessageW(Some(HWND(WINDOW.load(Relaxed) as _)), MESSAGE.load(Relaxed) as u32, WPARAM(0), LPARAM(0)) };
    0
}

/// Posts `message` to a window each time a notification comes or goes.
pub struct Watch(*mut c_void);

impl Watch {
    pub fn start(window: HWND, message: u32) -> Option<Self> {
        WINDOW.store(window.0 as isize, Relaxed);
        MESSAGE.store(message as isize, Relaxed);
        unsafe {
            let f = GetProcAddress(GetModuleHandleW(w!("ntdll")).ok()?, s!("RtlSubscribeWnfStateChangeNotification"))?;
            let f: Subscribe = std::mem::transmute(f);
            let mut it = std::ptr::null_mut();
            let done = f(&mut it, CHANGED, 0, heard, std::ptr::null(), std::ptr::null(), 0, 0);
            (done >= 0 && !it.is_null()).then_some(Self(it))
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let f = GetModuleHandleW(w!("ntdll")).ok().and_then(|m| GetProcAddress(m, s!("RtlUnsubscribeWnfStateChangeNotification")));
            if let Some(f) = f {
                std::mem::transmute::<unsafe extern "system" fn() -> isize, Unsubscribe>(f)(self.0);
            }
        }
    }
}

/// Whether the user asked Windows for silence, or Windows decided on it for a game or a presentation.
fn quiet() -> bool {
    unsafe {
        let Some(f) = GetModuleHandleW(w!("ntdll")).ok().and_then(|m| GetProcAddress(m, s!("NtQueryWnfStateData"))) else { return false };
        let f: Query = std::mem::transmute(f);
        let (mut stamp, mut value, mut size) = (0, 0u32, 4u32);
        f(&QUIET, std::ptr::null(), std::ptr::null(), &mut stamp, &mut value, &mut size) >= 0 && size == 4 && value != 0
    }
}

/// Whether bubbles are welcome now. `games`: even over what fills the screen.
pub fn welcome(games: bool) -> bool {
    let free = [QUNS_ACCEPTS_NOTIFICATIONS, QUNS_QUIET_TIME, QUNS_APP];
    let busy = unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| !free.contains(&s));
    // Windows asks for silence by itself during games.
    if busy { games } else { !quiet() }
}

/// Whether the settings of Windows let this program show bubbles.
pub fn may_show(target: &str) -> bool {
    let id = target.strip_prefix(super::apps::APPS_FOLDER).unwrap_or(target);
    let key = wide(format!("Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings\\{id}"));
    let (mut on, mut size) = (1u32, 4u32);
    unsafe {
        let into = Some((&raw mut on).cast());
        let _ = RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), w!("ShowBanner"), RRF_RT_REG_DWORD, None, into, Some(&mut size));
    }
    on != 0
}

/// How long Windows leaves its bubbles on display, in seconds: a setting for those who need time to read.
pub fn duration() -> u32 {
    let mut s = 5u32;
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETMESSAGEDURATION, 0, Some((&raw mut s).cast()), Default::default());
    }
    s.clamp(5, 300)
}

/// Reads them all, the latest first, and posts `message` when done. Otherwise says why Windows does not let us.
pub fn read(window: HWND, message: u32) -> Receiver<std::result::Result<Vec<Notice>, String>> {
    let (tx, rx) = channel();
    let window = window.0 as isize;
    std::thread::spawn(move || {
        let _ = tx.send(apart(all).map_err(|e| e.to_string()).and_then(|v| v.ok_or_else(|| "access is off".into())));
        let _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(1), LPARAM(0)) };
    });
    rx
}

pub fn remove(ids: Vec<u32>) {
    std::thread::spawn(move || {
        apart(|| {
            let l = UserNotificationListener::Current()?;
            // Some may have gone by themselves.
            ids.iter().for_each(|id| drop(l.RemoveNotification(*id)));
            Ok(())
        })
    });
}

fn apart<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
        let done = f();
        RoUninitialize();
        done
    }
}

fn all() -> Result<Option<Vec<Notice>>> {
    let l = UserNotificationListener::Current()?;
    if l.GetAccessStatus()? != UserNotificationListenerAccessStatus::Allowed
        && l.RequestAccessAsync()?.join()? != UserNotificationListenerAccessStatus::Allowed
    {
        return Ok(None);
    }
    let now = unsafe { GetSystemTimeAsFileTime() };
    let now = (now.dwHighDateTime as i64) << 32 | now.dwLowDateTime as i64;
    let mut found: Vec<(i64, Notice)> = Vec::new();
    for n in l.GetNotificationsAsync(NotificationKinds::Toast)?.join()? {
        // One that cannot be read must not hide the others.
        if let Ok((at, mut one)) = one(&n) {
            one.age = ((now - at) / 600_000_000).clamp(0, 1 << 20) as u32;
            found.push((at, one));
        }
    }
    found.sort_by_key(|(at, n)| std::cmp::Reverse((*at, n.id)));
    Ok(Some(found.into_iter().take(KEPT).map(|f| f.1).collect()))
}

fn one(n: &UserNotification) -> Result<(i64, Notice)> {
    let app = n.AppInfo()?;
    let mut lines = Vec::new();
    for t in n.Notification()?.Visual()?.GetBinding(h!("ToastGeneric"))?.GetTextElements()? {
        lines.push(t.Text()?.to_string().trim().chars().take(400).collect::<String>());
    }
    lines.retain(|l| !l.is_empty());
    let title = if lines.is_empty() { String::new() } else { lines.remove(0) };
    let of = Notice {
        id: n.Id()?,
        target: format!("{}{}", super::apps::APPS_FOLDER, app.AppUserModelId()?),
        app: app.DisplayInfo()?.DisplayName()?.to_string(),
        title,
        text: lines.join(" "),
        ..Default::default()
    };
    Ok((n.CreationTime()?.UniversalTime, of))
}

/// The window in which Windows shows its bubbles. It stays there, out of sight, once there has been one.
fn stage() -> Option<HWND> {
    // It has no other name than this, in the language of Windows.
    const NAMES: [&HSTRING; 2] = [h!("New notification"), h!("Nouvelle notification")];
    NAMES.iter().find_map(|n| unsafe { FindWindowW(w!("Windows.UI.Core.CoreWindow"), *n) }.ok())
}

/// Whether one of the bubbles of Windows is on display.
pub fn staged() -> bool {
    let mut away = 1u32;
    stage().is_some_and(|h| unsafe {
        DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut away).cast(), 4).is_ok() && away == 0 && IsWindowVisible(h).as_bool()
    })
}

/// Makes the bubbles of Windows invisible and lets clicks through, or gives them back. They stay where they are.
pub fn veil(on: bool) {
    let Some(h) = stage() else { return };
    let with = (WS_EX_LAYERED | WS_EX_TRANSPARENT).0 as i32;
    unsafe {
        let style = GetWindowLongW(h, GWL_EXSTYLE);
        if on {
            SetWindowLongW(h, GWL_EXSTYLE, style | with);
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA);
        } else if style & with == with {
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
            SetWindowLongW(h, GWL_EXSTYLE, style & !with);
        }
    }
}
