//! Open windows, the applications they belong to, and the icons pinned to the dock.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf, Prefix};

use oedess_core::search;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, MAX_PATH};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_Link_Arguments, PKEY_Link_TargetParsingPath};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_NORMAL, GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile, STGM_READ};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Interface, PCWSTR, PWSTR, w};

use super::phone;
use super::{from_wide, prism, suite, wide};
use crate::model::Program;

pub const APPS_FOLDER: &str = "shell:AppsFolder\\";

#[derive(Clone, Debug)]
pub struct Win {
    pub hwnd: isize,
    /// Identifies the application: a lower-case path, or `shell:AppsFolder\...` for packaged ones.
    pub key: String,
}

/// Remembers which application a window belongs to: finding out means opening its process.
#[derive(Default)]
pub struct Windows {
    keys: HashMap<isize, String>,
    names: HashMap<String, String>,
}

pub fn title(hwnd: isize) -> String {
    let mut b = [0u16; 256];
    let n = unsafe { GetWindowTextW(HWND(hwnd as _), &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

impl Windows {
    /// Windows a user would recognise as such, front to back.
    pub fn list(&mut self) -> Vec<Win> {
        unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
            unsafe {
                if is_app_window(h) {
                    (*(l.0 as *mut Vec<isize>)).push(h.0 as isize);
                }
            }
            true.into()
        }
        let mut found: Vec<isize> = Vec::with_capacity(32);
        let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut found as *mut _ as isize)) };
        self.keys.retain(|h, _| found.contains(h));
        found
            .into_iter()
            .filter_map(|hwnd| {
                let key = match self.keys.get(&hwnd) {
                    Some(k) => k.clone(),
                    None => {
                        let k = app_of(HWND(hwnd as _))?;
                        self.keys.insert(hwnd, k.clone());
                        k
                    }
                };
                Some(Win { hwnd, key })
            })
            .collect()
    }

    pub fn name(&mut self, key: &str) -> String {
        self.names.entry(key.to_owned()).or_insert_with(|| display_name(key)).clone()
    }

    /// Finds out again: the rules have changed.
    pub fn forget(&mut self) {
        self.keys.clear();
    }

    pub fn set_name(&mut self, key: &str, name: String) {
        self.names.insert(key.to_owned(), name);
    }
}

/// The same rule Alt+Tab follows, more or less.
pub fn is_app_window(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() || GetWindowTextLengthW(h) == 0 {
            return false;
        }
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
        if !ex.contains(WS_EX_APPWINDOW)
            && (ex & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != WINDOW_EX_STYLE(0) || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()))
        {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        pid != std::process::id() && !cloaked(h)
    }
}

/// Suspended store applications and windows on other virtual desktops exist but are not shown.
pub fn cloaked(h: HWND) -> bool {
    let mut c = 0u32;
    unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&mut c as *mut u32).cast(), 4).is_ok() && c != 0 }
}

/// The process that started this one.
pub fn parent_of(pid: u32) -> Option<u32> {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all, &mut p).is_ok();
        while more && p.th32ProcessID != pid {
            more = Process32NextW(all, &mut p).is_ok();
        }
        let _ = windows::Win32::Foundation::CloseHandle(all);
        more.then_some(p.th32ParentProcessID)
    }
}

pub fn exe_of(pid: u32) -> Option<PathBuf> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        r.ok()?;
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..n as usize])))
    }
}

fn app_of(h: HWND) -> Option<String> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if let Some(k) = suite::kind_of(h) {
            return Some(k.target());
        }
        let exe = exe_of(pid)?;
        // Store applications live inside a shared host process; the window itself says who it is.
        if exe.file_name().is_some_and(|n| n.eq_ignore_ascii_case("ApplicationFrameHost.exe")) {
            let store: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
            let id = store.GetValue(&PKEY_AppUserModel_ID).ok()?.to_string();
            return (!id.is_empty()).then(|| format!("{APPS_FOLDER}{id}"));
        }
        if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut buf = [0u16; 256];
            let mut n = buf.len() as u32;
            let r = GetApplicationUserModelId(p, &mut n, Some(PWSTR(buf.as_mut_ptr())));
            let _ = CloseHandle(p);
            if r.is_ok() {
                return Some(format!("{APPS_FOLDER}{}", from_wide(&buf)));
            }
        }
        let exe = served(&exe).unwrap_or(exe);
        let key = key_of(&newest(&exe).unwrap_or(exe));
        if is_host(&key)
            && let Some(game) = prism::of_process(pid)
        {
            return Some(game);
        }
        Some(key)
    }
}

/// The windows of Steam belong to `steamwebhelper.exe`, somewhere below `steam.exe`: the program is the one it helps. Started by
/// itself, the helper would do nothing.
fn served(exe: &Path) -> Option<PathBuf> {
    let stem = exe.file_stem()?.to_str()?.to_lowercase();
    let name = stem.strip_suffix("webhelper").filter(|n| !n.is_empty())?;
    exe.ancestors().skip(2).take(4).map(|d| d.join(format!("{name}.exe"))).find(|p| p.is_file())
}

/// Programs that run other programs: their own name and icon tell nothing about what is on the screen.
pub fn is_host(key: &str) -> bool {
    const HOSTS: [&str; 8] = ["java.exe", "javaw.exe", "python.exe", "pythonw.exe", "electron.exe", "node.exe", "mshta.exe", "love.exe"];
    key.rsplit('\\').next().is_some_and(|n| HOSTS.contains(&n))
}

/// What `Update.exe --processStart Discord.exe` starts. The updater may also bear the name of the program.
fn updated(updater: &Path, arguments: &str) -> Option<PathBuf> {
    let mut words = arguments.split_whitespace();
    words.find(|w| w.trim_start_matches('-').eq_ignore_ascii_case("processStart"))?;
    latest(updater.parent()?, words.next()?.trim_matches('"'))
}

/// The same program in its latest version, for those that keep each one in a folder `app-1.2.3`. An application stays the same
/// icon when it updates.
fn newest(exe: &Path) -> Option<PathBuf> {
    let folder = exe.parent()?;
    folder.file_name()?.to_str()?.strip_prefix("app-")?;
    latest(folder.parent()?, exe.file_name()?.to_str()?)
}

fn latest(dir: &Path, name: &str) -> Option<PathBuf> {
    let version =
        |p: &Path| -> Option<Vec<u32>> { p.file_name()?.to_str()?.strip_prefix("app-")?.split('.').map(|n| n.parse().ok()).collect() };
    let all = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path());
    let with = all.filter_map(|p| Some((version(&p)?, p.join(name)))).filter(|(_, exe)| exe.is_file());
    with.max().map(|(_, exe)| exe)
}

pub fn key_of(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}

fn display_name(key: &str) -> String {
    if let Some(id) = prism::id_of(key) {
        return prism::title(id);
    }
    if let Some(k) = suite::of(key) {
        return k.name(suite::language()).into();
    }
    if key.starts_with(APPS_FOLDER) {
        return shell_name(key).unwrap_or_else(|| key[APPS_FOLDER.len()..].to_owned());
    }
    if let Some(d) = description(key) {
        return d;
    }
    let stem = Path::new(key).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut c = stem.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn item(target: &str) -> Option<IShellItem> {
    unsafe { SHCreateItemFromParsingName(&wide(target), None).ok() }
}

/// Text allocated by the shell.
unsafe fn taken(p: PWSTR) -> Option<String> {
    unsafe {
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        s.filter(|s| !s.is_empty())
    }
}

fn shell_name(key: &str) -> Option<String> {
    unsafe { taken(item(key)?.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?) }
}

/// The executable behind an entry of the applications folder; packaged ones have none.
fn link_program(i: &IShellItem) -> Option<PathBuf> {
    unsafe {
        let p = i.cast::<IShellItem2>().ok()?.GetString(&PKEY_Link_TargetParsingPath).ok()?;
        taken(p).filter(|p| p.to_ascii_lowercase().ends_with(".exe")).map(PathBuf::from)
    }
}

fn link_arguments(i: &IShellItem) -> String {
    let read = || unsafe { taken(i.cast::<IShellItem2>().ok()?.GetString(&PKEY_Link_Arguments).ok()?) };
    read().unwrap_or_default()
}

/// What the windows of a program in the Start menu go by. Its link may lead to an updater, that starts the latest version. An
/// executable that is told what to be, as web pages made applications are, would pass for the plain one: those go by themselves.
fn goes_by(exe: &Path, arguments: &str, target: &str) -> String {
    let kept = || exe.parent().filter(|d| d.join("Update.exe").is_file()).and_then(|d| latest(d, exe.file_name()?.to_str()?));
    match updated(exe, arguments).or_else(kept) {
        Some(p) => key_of(&p),
        None if arguments.trim().is_empty() => key_of(exe),
        None => target.to_owned(),
    }
}

/// Whether a program was removed and left its shortcut behind. One on a disk that is not plugged in may come back, and asking
/// the network would take too long.
fn gone(exe: &Path) -> bool {
    let Some(Component::Prefix(p)) = exe.components().next() else { return false };
    let Prefix::Disk(letter) = p.kind() else { return false };
    matches!(exe.try_exists(), Ok(false)) && Path::new(&format!("{}:\\", letter as char)).exists()
}

/// Whether the shell shows this item with the picture of any program at all.
pub fn faceless(target: &str) -> bool {
    let index = |path: PCWSTR, flags| unsafe {
        let mut i = SHFILEINFOW::default();
        let size = size_of::<SHFILEINFOW>() as u32;
        (SHGetFileInfoW(path, FILE_ATTRIBUTE_NORMAL, Some(&mut i), size, SHGFI_SYSICONINDEX | flags) != 0).then_some(i.iIcon)
    };
    let Some(item) = item(target) else { return false };
    let Ok(list) = (unsafe { SHGetIDListFromObject(&item) }) else { return false };
    let own = index(PCWSTR(list.cast()), SHGFI_PIDL);
    unsafe { CoTaskMemFree(Some(list.cast())) };
    own.is_some() && own == index(w!("any.exe"), SHGFI_USEFILEATTRIBUTES)
}

/// Files that may hold the icon of an item, best first: what its shortcut in the Start menu says, then the program itself.
pub fn icon_places(target: &str) -> Vec<(String, i32)> {
    let mut out = Vec::new();
    let mut links = Vec::new();
    if target.to_ascii_lowercase().ends_with(".lnk") {
        links.push(PathBuf::from(target));
    } else if let Some(name) = shell_name(target) {
        for root in ["ProgramData", "APPDATA"].iter().filter_map(std::env::var_os) {
            let root = PathBuf::from(root).join("Microsoft\\Windows\\Start Menu\\Programs");
            let folders = std::fs::read_dir(&root).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.is_dir());
            let file = format!("{name}.lnk");
            links.extend(std::iter::once(root.clone()).chain(folders).map(|f| f.join(&file)).filter(|p| p.is_file()));
        }
    }
    for l in links {
        out.extend(link_icon(&l));
        out.extend(shortcut_target(&l).map(|p| (p.to_string_lossy().into_owned(), 0)));
    }
    let program = item(target).and_then(|i| unsafe { taken(i.cast::<IShellItem2>().ok()?.GetString(&PKEY_Link_TargetParsingPath).ok()?) });
    out.extend(program.map(|p| (p, 0)));
    out
}

fn link_icon(lnk: &Path) -> Option<(String, i32)> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(&wide(lnk), STGM_READ).ok()?;
        let (mut b, mut i) = ([0u16; MAX_PATH as usize], 0);
        link.GetIconLocation(&mut b, &mut i).ok()?;
        let file = from_wide(&b);
        (!file.is_empty()).then(|| (expand(&file), i))
    }
}

/// Everything the Start menu knows, by name.
pub fn installed() -> Vec<Program> {
    let mut out: Vec<Program> = Vec::new();
    unsafe {
        let Some(folder) = item("shell:AppsFolder") else { return out };
        let Ok(all) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return out };
        loop {
            let (mut next, mut n) = ([None], 0);
            if all.Next(&mut next, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            let Some(i) = next[0].take() else { break };
            let name = i.GetDisplayName(SIGDN_NORMALDISPLAY).ok().and_then(|p| taken(p));
            let id = i.GetDisplayName(SIGDN_PARENTRELATIVEPARSING).ok().and_then(|p| taken(p));
            let (Some(name), Some(id)) = (name, id) else { continue };
            let folded = search::fold(&name);
            // Web pages, manuals and uninstallers that installers drop next to the program.
            let lower = id.to_ascii_lowercase();
            let clutter = lower.starts_with("http")
                || [".chm", ".url", ".txt", ".html", ".htm", ".pdf", ".rtf"].iter().any(|e| lower.ends_with(e))
                || ["uninstall", "desinstaller"].iter().any(|w| folded.contains(w));
            if clutter || out.iter().any(|p| p.name == name) {
                continue;
            }
            let (exe, target) = (link_program(&i), format!("{APPS_FOLDER}{id}"));
            if !exe.as_deref().is_some_and(gone) {
                let key = exe.map_or_else(|| target.clone(), |p| goes_by(&p, &link_arguments(&i), &target));
                out.push(Program { name, target, key, folded });
            }
        }
    }
    out.sort_by(|a, b| a.folded.cmp(&b.folded));
    out
}

/// "File description" from the version resource: what the Task Manager calls the program.
fn description(path: &str) -> Option<String> {
    unsafe {
        let p = wide(path);
        let size = GetFileVersionInfoSizeW(&p, None);
        if size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        GetFileVersionInfoW(&p, None, size, buf.as_mut_ptr().cast()).ok()?;
        let query = |sub: &str| {
            let (mut ptr, mut len) = (std::ptr::null_mut(), 0u32);
            VerQueryValueW(buf.as_ptr().cast(), &wide(sub), &mut ptr, &mut len).as_bool().then_some((ptr, len))
        };
        let (t, n) = query("\\VarFileInfo\\Translation")?;
        if n < 4 {
            return None;
        }
        let t = std::slice::from_raw_parts(t.cast::<u16>(), 2);
        let (s, n) = query(&format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", t[0], t[1]))?;
        let s = from_wide(std::slice::from_raw_parts(s.cast::<u16>(), n as usize));
        let s = s.trim();
        (!s.is_empty()).then(|| s.to_owned())
    }
}

#[derive(Clone, Debug)]
pub struct Pin {
    pub key: String,
    /// What to open: may be a shortcut, which carries arguments the executable alone would lose.
    pub target: String,
    pub name: Option<String>,
}

/// Turns a line of `dock.pinned` into something that can be matched with windows and launched.
pub fn resolve(entry: &str) -> Option<Pin> {
    if let Some(id) = prism::id_of(entry) {
        return prism::place(id).map(|_| Pin { key: entry.to_owned(), target: entry.to_owned(), name: Some(prism::title(id)) });
    }
    if let Some(k) = suite::of(entry) {
        return Some(Pin { key: k.target(), target: k.target(), name: None });
    }
    if entry.to_ascii_lowercase().starts_with(&APPS_FOLDER.to_ascii_lowercase()) {
        let target = format!("{APPS_FOLDER}{}", &entry[APPS_FOLDER.len()..]);
        // A classic program listed there still shows windows that belong to its executable.
        let key = item(&target).and_then(|i| link_program(&i)).map(|p| key_of(&p)).unwrap_or_else(|| target.clone());
        return Some(Pin { name: shell_name(&target), key, target });
    }
    let path = PathBuf::from(expand(entry));
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
        let exe = shortcut_target(&path)?;
        return Some(Pin {
            key: key_of(&exe),
            target: path.to_string_lossy().into_owned(),
            name: path.file_stem().map(|s| s.to_string_lossy().into_owned()),
        });
    }
    // Pinned while an older version of it was running.
    let path = newest(&path).unwrap_or(path);
    path.exists().then(|| Pin { key: key_of(&path), target: path.to_string_lossy().into_owned(), name: None })
}

fn expand(s: &str) -> String {
    use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
    let mut b = [0u16; 1024];
    let n = unsafe { ExpandEnvironmentStringsW(&wide(s), Some(&mut b)) };
    if n == 0 || n as usize > b.len() { s.to_owned() } else { from_wide(&b) }
}

fn shortcut_target(lnk: &Path) -> Option<PathBuf> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(&wide(lnk), STGM_READ).ok()?;
        let mut b = [0u16; MAX_PATH as usize];
        link.GetPath(&mut b, std::ptr::null_mut(), 0).ok()?;
        let s = from_wide(&b);
        let exe = (!s.is_empty()).then(|| PathBuf::from(s))?;
        // Discord, Slack and others point to their updater, which starts the latest version.
        let mut b = [0u16; 512];
        let _ = link.GetArguments(&mut b);
        Some(updated(&exe, &from_wide(&b)).unwrap_or(exe))
    }
}

/// First start: begin with what the user already keeps on the Windows taskbar.
pub fn import_pins() -> Vec<String> {
    let dir = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default())
        .join("Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar");
    let mut pins: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")))
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    pins.sort_by_key(|p| p.to_lowercase());
    let explorer = expand("%SystemRoot%\\explorer.exe");
    if !pins.iter().any(|p| resolve(p).is_some_and(|p| p.key == explorer.to_lowercase())) {
        pins.insert(0, explorer);
    }
    pins
}

pub fn open(target: &str) {
    if let Some(id) = prism::id_of(target) {
        return prism::launch(id);
    }
    if let Some(k) = suite::of(target) {
        return suite::open(k, "");
    }
    unsafe {
        ShellExecuteW(None, w!("open"), &wide(target), None, None, SW_SHOWNORMAL);
    }
}

/// Opens a file from its own folder, in a copy of oedess that ends right after: whatever other programs plug into the shell is
/// loaded there, and leaves with it.
pub fn open_aside(target: &str, folder: &str) {
    let Ok(exe) = std::env::current_exe() else { return };
    if let Ok(c) = std::process::Command::new(exe).args(["--run", target, folder]).spawn() {
        let _ = unsafe { AllowSetForegroundWindow(c.id()) };
    }
}

/// Body of that copy.
pub fn run(target: &str, folder: &str) -> windows::core::Result<()> {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        if let Some(id) = target.strip_prefix(phone::SCHEME) {
            return phone::open(id, folder == phone::PHOTOS);
        }
        let (file, dir) = (wide(target), wide(folder));
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            // The process ends as soon as this returns.
            fMask: SEE_MASK_NOASYNC,
            lpFile: PCWSTR(file.as_ptr()),
            lpDirectory: PCWSTR(dir.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        ShellExecuteExW(&mut i)
    }
}

pub fn focus(hwnd: isize) {
    let h = HWND(hwnd as _);
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindowAsync(h, SW_RESTORE);
        }
        super::suite::ready(h);
        let _ = SetForegroundWindow(h);
    }
}

pub fn minimize(hwnd: isize) {
    let _ = unsafe { ShowWindowAsync(HWND(hwnd as _), SW_MINIMIZE) };
}

/// Asks politely: the application may still offer to save.
pub fn close(hwnd: isize) {
    let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), WM_CLOSE, Default::default(), Default::default()) };
}

/// None when the recycle bin cannot be read, otherwise whether it holds something.
pub fn trash_full() -> bool {
    let mut i = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe { SHQueryRecycleBinW(None, &mut i).is_ok() && i.i64NumItems > 0 }
}

pub fn empty_trash() {
    // The confirmation already happened in the menu.
    std::thread::spawn(|| unsafe {
        let _ = SHEmptyRecycleBinW(None, None, SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_and_its_window_share_the_same_key() {
        let exe = std::env::current_exe().unwrap();
        assert_eq!(resolve(&exe.to_string_lossy()).unwrap().key, key_of(&exe_of(std::process::id()).unwrap()));
        assert!(resolve("C:\\nowhere\\nothing.exe").is_none());
    }

    #[test]
    fn a_helper_stands_for_the_program_it_helps() {
        let root = std::env::temp_dir().join(format!("oedess-served-{}", std::process::id()));
        let deep = root.join("bin").join("cef");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(root.join("steam.exe"), b"").unwrap();
        assert_eq!(served(&deep.join("SteamWebHelper.exe")), Some(root.join("steam.exe")));
        assert_eq!(served(&deep.join("otherwebhelper.exe")), None);
        assert_eq!(served(&deep.join("steam.exe")), None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_program_that_was_removed_is_told_from_one_on_an_absent_disk() {
        assert!(!gone(&std::env::current_exe().unwrap()));
        assert!(gone(&std::env::temp_dir().join("oedess-nowhere\\nothing.exe")));
        assert!(!gone(Path::new("\\\\server\\share\\nothing.exe")));
        let absent = (b'D'..=b'Z').map(|l| format!("{}:\\", l as char)).find(|r| !Path::new(r).exists());
        assert!(absent.is_none_or(|r| !gone(&Path::new(&r).join("nothing.exe"))));
    }

    #[test]
    fn packaged_ids_are_normalised() {
        let p = resolve("SHELL:appsfolder\\Vendor.App_1!Main").unwrap();
        assert_eq!(p.key, "shell:AppsFolder\\Vendor.App_1!Main");
    }

    #[test]
    fn programs_go_by_what_their_windows_show() {
        let d = std::env::temp_dir().join(format!("oedess-goes-by-{}", std::process::id()));
        std::fs::create_dir_all(d.join("app-1.0.9")).unwrap();
        std::fs::create_dir_all(d.join("app-1.0.10")).unwrap();
        for f in ["Update.exe", "Chat.exe", "app-1.0.9/Chat.exe", "app-1.0.10/Chat.exe"] {
            std::fs::write(d.join(f), "").unwrap();
        }
        let latest = key_of(&d.join("app-1.0.10").join("Chat.exe"));
        assert_eq!(goes_by(&d.join("Chat.exe"), "", "t"), latest);
        assert_eq!(goes_by(&d.join("Update.exe"), "--processStart Chat.exe", "t"), latest);
        std::fs::remove_dir_all(&d).unwrap();
        let web = Path::new(r"C:\Web\Browser.exe");
        assert_eq!((goes_by(web, "", "t").as_str(), goes_by(web, "-page x", "t").as_str()), (r"c:\web\browser.exe", "t"));
    }

    #[test]
    fn a_program_that_updates_itself_is_found_in_its_latest_version() {
        let dir = std::env::temp_dir().join(format!("oedess-test-{}", std::process::id()));
        for v in ["app-1.0.9", "app-1.0.10", "app-1.0.11"] {
            std::fs::create_dir_all(dir.join(v)).unwrap();
        }
        // The last one is still being unpacked.
        for v in ["app-1.0.9", "app-1.0.10"] {
            std::fs::write(dir.join(v).join("Chat.exe"), "").unwrap();
        }
        let want = Some(dir.join("app-1.0.10").join("Chat.exe"));
        assert_eq!(updated(&dir.join("Update.exe"), "--processStart Chat.exe"), want);
        assert_eq!(newest(&dir.join("app-1.0.9").join("Chat.exe")), want);
        assert_eq!(updated(&dir.join("Chat.exe"), "--processStart Chat.exe"), want);
        assert_eq!(updated(&dir.join("Update.exe"), "--uninstall"), None);
        assert_eq!(newest(Path::new("C:\\Windows\\notepad.exe")), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
