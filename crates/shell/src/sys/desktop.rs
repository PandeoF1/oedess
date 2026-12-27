//! The desktop: the files on it, where they were put, and the menu Windows has for them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::os::windows::fs::MetadataExt;
use std::path::PathBuf;

use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, GUID, Interface, PCSTR, PCWSTR, Result, w};

use super::{config_dir, wide};
use crate::model::DeskFile;

/// Yours, then the one all accounts of the computer share.
pub fn folders() -> Vec<PathBuf> {
    let known = |id: &GUID| unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        s.map(PathBuf::from)
    };
    [&FOLDERID_Desktop, &FOLDERID_PublicDesktop].into_iter().filter_map(known).collect()
}

pub fn files() -> Vec<DeskFile> {
    let hidden = FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0;
    let mut out: Vec<(bool, DeskFile)> = Vec::new();
    for e in folders().iter().filter_map(|f| std::fs::read_dir(f).ok()).flatten().flatten() {
        let Ok(m) = e.metadata() else { continue };
        if m.file_attributes() & hidden != 0 {
            continue;
        }
        let path = e.path();
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let bare = matches!(ext.as_str(), "lnk" | "url") && m.is_file();
        let name = if bare { path.file_stem() } else { path.file_name() }.unwrap_or_default().to_string_lossy().into_owned();
        out.push((m.is_file(), DeskFile { path: path.to_string_lossy().into_owned(), name, folder: m.is_dir() }));
    }
    // Folders first, as Explorer does.
    out.sort_by_cached_key(|(file, f)| (*file, f.name.to_lowercase()));
    out.into_iter().map(|f| f.1).collect()
}

pub type Places = HashMap<String, (f32, f32)>;

fn store() -> PathBuf {
    config_dir().join("desktop.txt")
}

/// One line each: left, top, and what is there.
pub fn load_places() -> Places {
    let line = |l: &str| {
        let mut p = l.splitn(3, '\t');
        let (x, y) = (p.next()?.parse::<f32>().ok()?, p.next()?.parse::<f32>().ok()?);
        (x.is_finite() && y.is_finite()).then_some((p.next()?.to_owned(), (x, y)))
    };
    std::fs::read_to_string(store()).unwrap_or_default().lines().filter_map(line).collect()
}

pub fn save_places(places: &Places) {
    let mut all: Vec<_> = places.iter().collect();
    all.sort_by(|a, b| a.0.cmp(b.0));
    let text: String = all.into_iter().map(|(k, (x, y))| format!("{x:.0}\t{y:.0}\t{k}\n")).collect();
    let _ = std::fs::write(store(), text);
}

/// The list Explorer draws its own icons in.
fn list() -> Option<HWND> {
    unsafe {
        let within = |top: HWND| {
            let view = FindWindowExW(Some(top), None, w!("SHELLDLL_DefView"), PCWSTR::null()).ok()?;
            FindWindowExW(Some(view), None, w!("SysListView32"), PCWSTR::null()).ok()
        };
        if let Some(l) = FindWindowW(w!("Progman"), None).ok().and_then(within) {
            return Some(l);
        }
        // With an animated wallpaper, they live in another window.
        let mut prev = None;
        while let Ok(h) = FindWindowExW(None, prev, w!("WorkerW"), PCWSTR::null()) {
            if let Some(l) = within(h) {
                return Some(l);
            }
            prev = Some(h);
        }
        None
    }
}

/// Two sets of icons on top of each other would be one too many. This changes no setting: Explorer shows its own again as soon
/// as it starts over.
pub fn hide_explorers() {
    if let Some(l) = list() {
        let _ = unsafe { ShowWindowAsync(l, SW_HIDE) };
    }
}

/// Gives Explorer its icons back, unless the user has turned them off there.
pub fn show_explorers() {
    let mut off = 0u32;
    let mut size = 4;
    unsafe {
        let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced");
        let _ = RegGetValueW(HKEY_CURRENT_USER, key, w!("HideIcons"), RRF_RT_REG_DWORD, None, Some((&raw mut off).cast()), Some(&mut size));
        if let (0, Some(l)) = (off, list()) {
            let _ = ShowWindowAsync(l, SW_SHOWNA);
        }
    }
}

/// The properties of a file, from another copy of oedess.
pub fn properties(path: &str) {
    let Ok(exe) = std::env::current_exe() else { return };
    if let Ok(c) = std::process::Command::new(exe).args(["--properties", path]).spawn() {
        let _ = unsafe { AllowSetForegroundWindow(c.id()) };
    }
}

/// Shows the menu of a file from another copy of oedess: it loads whatever other programs plug into the shell. Without a path,
/// that of the desktop itself.
pub fn menu(path: &str) {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    let Ok(exe) = std::env::current_exe() else { return };
    if let Ok(c) = std::process::Command::new(exe).args(["--menu", path, &p.x.to_string(), &p.y.to_string()]).spawn() {
        // The click was ours: pass on the right to come to the front.
        let _ = unsafe { AllowSetForegroundWindow(c.id()) };
    }
}

thread_local!(static SHOWN: RefCell<Option<IContextMenu>> = const { RefCell::new(None) });

/// Some entries, "Send to" for one, are filled in and drawn by whoever added them.
unsafe extern "system" fn menu_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if matches!(m, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR)
        && let Some(c) = SHOWN.with(|s| s.borrow().clone())
    {
        unsafe {
            if let Ok(c) = c.cast::<IContextMenu3>() {
                let mut r = LRESULT(0);
                let _ = c.HandleMenuMsg2(m, wp, lp, Some(&mut r));
                return r;
            }
            if let Ok(c) = c.cast::<IContextMenu2>() {
                let _ = c.HandleMenuMsg(m, wp, lp);
                return LRESULT(0);
            }
        }
    }
    unsafe { DefWindowProcW(h, m, wp, lp) }
}

/// Body of that other copy.
pub fn run_menu(path: &str, x: i32, y: i32) -> Result<()> {
    unsafe {
        let _ = OleInitialize(None);
        // Menus follow the dark theme only for programs that ask, through a door Windows never documented.
        if let Ok(ux) = LoadLibraryW(w!("uxtheme.dll"))
            && let Some(f) = GetProcAddress(ux, PCSTR(135 as _))
        {
            type Prefer = unsafe extern "system" fn(i32) -> i32;
            std::mem::transmute::<unsafe extern "system" fn() -> isize, Prefer>(f)(1);
        }
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW { lpfnWndProc: Some(menu_proc), hInstance: instance, lpszClassName: w!("oedess.menu"), ..Default::default() };
        RegisterClassW(&class);
        let owner =
            CreateWindowExW(WS_EX_TOOLWINDOW, w!("oedess.menu"), PCWSTR::null(), WS_POPUP, x, y, 0, 0, None, None, Some(instance), None)?;
        let _ = SetForegroundWindow(owner);

        let c: IContextMenu = if path.is_empty() {
            SHGetDesktopFolder()?.CreateViewObject(owner)?
        } else {
            let item: IShellItem = SHCreateItemFromParsingName(&wide(path), None)?;
            item.BindToHandler(None, &BHID_SFUIObject)?
        };
        let m = CreatePopupMenu()?;
        c.QueryContextMenu(m, 0, 1, 0x7fff, CMF_NORMAL).ok()?;
        SHOWN.with(|s| *s.borrow_mut() = Some(c.clone()));
        let picked = TrackPopupMenuEx(m, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, x, y, owner, None).0;
        SHOWN.with(|s| s.borrow_mut().take());
        if picked > 0 {
            let verb = (picked - 1) as usize;
            let i = CMINVOKECOMMANDINFO {
                cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
                hwnd: owner,
                lpVerb: PCSTR(verb as _),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            let _ = c.InvokeCommand(&i);
            linger();
        }
        let _ = DestroyMenu(m);
    }
    Ok(())
}

/// The properties of a file, or the progress of a deletion, are windows of this process: stay as long as they do.
pub(super) unsafe fn linger() {
    unsafe extern "system" fn each(h: HWND, found: LPARAM) -> BOOL {
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == GetCurrentProcessId() && IsWindowVisible(h).as_bool() {
                *(found.0 as *mut bool) = true;
            }
        }
        true.into()
    }
    let mut quiet = 0;
    while quiet < 15 {
        unsafe {
            MsgWaitForMultipleObjects(None, false, 100, QS_ALLINPUT);
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            let mut open = false;
            let _ = EnumWindows(Some(each), LPARAM(&raw mut open as isize));
            quiet = if open { 0 } else { quiet + 1 };
        }
    }
}
