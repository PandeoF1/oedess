//! The Minecraft instances of Prism Launcher, as if each were a program: found in the launcher, and with an icon of its own in
//! the dock.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use oedess_core::prism::{self, Instance};
use oedess_core::search;
use windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessCommandLineInformation};
use windows::Win32::Foundation::{CloseHandle, UNICODE_STRING};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::w;

use super::{from_wide, wide};
use crate::gfx::icons::SIDE;
use crate::gfx::image::{self, Fit};
use crate::model::Program;

/// Stands before the name of an instance wherever a program is expected.
pub const SCHEME: &str = "prism:";

static ON: AtomicBool = AtomicBool::new(false);

pub fn enable(on: bool) {
    ON.store(on, Relaxed);
}

pub fn id_of(target: &str) -> Option<&str> {
    target.strip_prefix(SCHEME)
}

/// Where it keeps everything, if it is there at all.
fn home() -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os("APPDATA")?).join("PrismLauncher");
    p.join("prismlauncher.cfg").is_file().then_some(p)
}

pub fn present() -> bool {
    home().is_some()
}

/// A folder the user may have moved.
fn folder(key: &str, usual: &str) -> Option<PathBuf> {
    let home = home()?;
    let config = std::fs::read_to_string(home.join("prismlauncher.cfg")).unwrap_or_default();
    Some(home.join(prism::value(&config, key).filter(|v| !v.is_empty()).unwrap_or_else(|| usual.to_owned())))
}

/// The folder of an instance. The name may come from a file anybody can write: it must not lead anywhere else.
pub fn place(id: &str) -> Option<PathBuf> {
    let plain = !id.is_empty() && id != "." && id != ".." && !id.contains(['/', '\\', ':', '"']);
    let p = folder("InstanceDir", "instances").filter(|_| plain)?.join(id);
    p.join("instance.cfg").is_file().then_some(p)
}

fn read(id: &str) -> Option<Instance> {
    let p = place(id)?;
    let text = |name| std::fs::read_to_string(p.join(name)).unwrap_or_default();
    Some(Instance::read(id, &text("instance.cfg"), &text("mmc-pack.json")))
}

/// All of them, the latest played first.
pub fn programs() -> Vec<Program> {
    let entries = folder("InstanceDir", "instances").and_then(|p| std::fs::read_dir(p).ok());
    let names = entries.into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok());
    let mut all: Vec<Instance> = names.filter_map(|n| read(&n)).collect();
    all.sort_by_key(|i| std::cmp::Reverse(i.played));
    let program = |i: Instance| {
        let target = format!("{SCHEME}{}", i.id);
        Program { folded: search::fold(&i.words()), key: target.clone(), target, name: i.name }
    };
    all.into_iter().map(program).collect()
}

/// Its name for the dock and the bar.
pub fn title(id: &str) -> String {
    read(id).map_or_else(|| id.to_owned(), |i| i.title())
}

/// The picture chosen for it, or the one of the game.
pub fn icon(id: &str) -> Option<Vec<u8>> {
    let load = |p: &Path| {
        let side = SIDE as u32;
        image::load(p, (side, side), (side, side), Fit::Fill, [0; 3]).ok().map(|i| i.px)
    };
    let own = || {
        let key = read(id)?.icon;
        let files = std::fs::read_dir(folder("IconsDir", "icons")?).ok()?.flatten().map(|e| e.path());
        let mut named = files.filter(|p| p.file_stem().is_some_and(|s| !key.is_empty() && s.eq_ignore_ascii_case(&key)));
        named.find_map(|p| load(&p))
    };
    own().or_else(|| load(game_icon().as_deref()?))
}

/// The large icon of Minecraft: its window only has the small one.
fn game_icon() -> Option<PathBuf> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    let find = || {
        let assets = home()?.join("assets");
        let mut all: Vec<_> = std::fs::read_dir(assets.join("indexes")).ok()?.flatten().map(|e| e.path()).collect();
        all.sort_by_key(|p| std::cmp::Reverse(p.metadata().and_then(|m| m.modified()).ok()));
        let pictures = all.iter().filter_map(|p| prism::picture(&std::fs::read_to_string(p).ok()?));
        pictures.map(|p| assets.join("objects").join(p)).find(|p| p.is_file())
    };
    FOUND.get_or_init(find).clone()
}

fn program() -> Option<PathBuf> {
    let mut b = [0u16; 1024];
    let mut size = size_of_val(&b) as u32;
    let key = w!("Software\\Classes\\prismlauncher\\shell\\open\\command");
    let _ = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, None, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut size)) };
    let command = from_wide(&b);
    let told = command.split('"').nth(1).map(PathBuf::from);
    let usual = || Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Programs\\PrismLauncher\\prismlauncher.exe"));
    told.into_iter().chain(usual()).find(|p| p.is_file())
}

/// Starts an instance. When the launcher is already open, it is the one that gets the order.
pub fn launch(id: &str) {
    let (Some(_), Some(exe)) = (place(id), program()) else { return crate::log(&format!("no Prism instance called {id}")) };
    unsafe {
        ShellExecuteW(None, w!("open"), &wide(&exe), &wide(format!("--launch \"{id}\"")), None, SW_SHOWNORMAL);
    }
}

/// The instance a process of Java runs, as a target.
pub fn of_process(pid: u32) -> Option<String> {
    if !ON.load(Relaxed) {
        return None;
    }
    let root = folder("InstanceDir", "instances")?;
    let id = prism::started(&command_line(pid)?, &root.to_string_lossy())?;
    place(&id).map(|_| format!("{SCHEME}{id}"))
}

fn command_line(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        // At most 32767 characters, after the structure that points to them.
        let mut buf = vec![0u64; (32768 * 2 + size_of::<UNICODE_STRING>()).div_ceil(8)];
        let size = (buf.len() * 8) as u32;
        let r = NtQueryInformationProcess(p, ProcessCommandLineInformation, buf.as_mut_ptr().cast(), size, &mut 0);
        let _ = CloseHandle(p);
        r.is_ok().then(|| {
            let s = &*buf.as_ptr().cast::<UNICODE_STRING>();
            String::from_utf16_lossy(std::slice::from_raw_parts(s.Buffer.0, s.Length as usize / 2))
        })
    }
}
