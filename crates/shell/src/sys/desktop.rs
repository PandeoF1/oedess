//! The desktop: the files on it, where they were put, and the menu Windows has for them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::os::windows::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, IServiceProvider};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Error, GUID, Interface, PCSTR, PCWSTR, Result, w};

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

/// Where something was put.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Put {
    /// Left and top, on that monitor. `None`: wherever there is room.
    pub at: Option<(f32, f32)>,
    /// See `displays::identity`. Empty for the main monitor, whichever it is.
    pub screen: String,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Places {
    pub of: HashMap<String, Put>,
    /// What Explorer had on the other monitors has been taken over. That happens once.
    pub taken: bool,
}

const TAKEN: &str = "# taken over from Explorer";

fn store() -> PathBuf {
    config_dir().join("desktop.txt")
}

pub fn load_places() -> Places {
    read_places(&std::fs::read_to_string(store()).unwrap_or_default())
}

pub fn save_places(places: &Places) {
    let _ = std::fs::write(store(), write_places(places));
}

/// One line each: left, top, what is there, and the monitor unless it is the main one.
fn read_places(text: &str) -> Places {
    let line = |l: &str| {
        let mut p = l.split('\t');
        let (x, y, key) = (p.next()?, p.next()?, p.next()?);
        let screen = p.next().unwrap_or_default().to_owned();
        let number = |v: &str| v.parse::<f32>().ok().filter(|v| v.is_finite());
        let at = number(x).zip(number(y));
        (at.is_some() || x == "-" && !screen.is_empty()).then(|| (key.to_owned(), Put { at, screen }))
    };
    Places { of: text.lines().filter_map(line).collect(), taken: text.lines().any(|l| l == TAKEN) }
}

fn write_places(places: &Places) -> String {
    let mut all: Vec<_> = places.of.iter().collect();
    all.sort_by(|a, b| a.0.cmp(b.0));
    let mut text = if places.taken { format!("{TAKEN}\n") } else { String::new() };
    for (k, p) in all {
        text += &p.at.map_or("-\t-".into(), |(x, y)| format!("{x:.0}\t{y:.0}"));
        text += &format!("\t{k}");
        if !p.screen.is_empty() {
            text += &format!("\t{}", p.screen);
        }
        text.push('\n');
    }
    text
}

/// A file, and the top left corner of its icon in pixels of the desktop.
pub type Lying = (String, POINT);

/// Asks Explorer where its own icons are, shown or not. It may take its time: not for the thread that draws.
pub fn ask_explorer(window: HWND, message: u32) -> Receiver<Option<Vec<Lying>>> {
    let (tx, rx) = channel();
    let window = window.0 as isize;
    std::thread::spawn(move || {
        let _ = tx.send(explorers().ok());
        let _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)) };
    });
    rx
}

fn explorers() -> Result<Vec<Lying>> {
    unsafe {
        let _ = OleInitialize(None);
        let list = list().ok_or_else(|| Error::from(E_FAIL))?;
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let mut h = 0;
        let desk =
            windows.FindWindowSW(&VARIANT::from(CSIDL_DESKTOP as i32), &VARIANT::default(), SWC_DESKTOP, &mut h, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = desk.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        let view: IFolderView2 = browser.QueryActiveShellView()?.cast()?;
        let mut out = Vec::new();
        for i in 0..view.ItemCount(SVGIO_ALLVIEW)? {
            // The bin and its kind are no files.
            let Ok(name) = view.GetItem::<IShellItem>(i).and_then(|f| f.GetDisplayName(SIGDN_FILESYSPATH)) else { continue };
            let path = name.to_string();
            CoTaskMemFree(Some(name.0.cast()));
            let Ok(item) = view.Item(i) else { continue };
            let at = view.GetItemPosition(item);
            CoTaskMemFree(Some(item.cast()));
            if let (Ok(path), Ok(mut p)) = (path, at) {
                let _ = ClientToScreen(list, &mut p);
                out.push((path, p));
            }
        }
        Ok(out)
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_kept_with_their_monitor() {
        // The way it was written until now.
        let old = read_places("12\t40\tC:\\a b.txt\nnan\t1\tx\n\n5\t6\n-\t-\tC:\\lost\n");
        assert_eq!(old.of.len(), 1);
        assert_eq!(old.of["C:\\a b.txt"], Put { at: Some((12.0, 40.0)), screen: String::new() });
        assert!(!old.taken);
        let mut new = Places { taken: true, ..old };
        new.of.insert("C:\\b".into(), Put { at: Some((1.0, 2.0)), screen: "DISPLAY#X#1".into() });
        new.of.insert("C:\\c".into(), Put { at: None, screen: "DISPLAY#X#1".into() });
        assert_eq!(read_places(&write_places(&new)), new);
    }

    /// Only reads, but needs a desktop with Explorer on it.
    #[test]
    #[ignore]
    fn explorer_says_where_its_icons_are() {
        let all = explorers().unwrap();
        for s in crate::screen::places() {
            let on = all.iter().filter(|(_, p)| p.x >= s.rect.left && p.x < s.rect.right && p.y >= s.rect.top && p.y < s.rect.bottom);
            println!("{} main={} files={}", crate::sys::displays::identity(s.monitor), s.primary, on.count());
        }
        println!("{} files", all.len());
    }
}
