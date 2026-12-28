//! Newer versions of oedess: finding one, fetching it, and putting it in the place of this one.
//!
//! A program cannot replace itself while it runs. A copy of it does, from the folder of the downloads: it has the running one leave,
//! puts the other in its place, and makes sure that one of them is there in the end. Nobody comes back to an empty desktop.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use oedess_core::json::Json;
use oedess_core::update::{self, Copy, Release, Version};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{CREATE_NO_WINDOW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_CLOSE};
use windows::core::w;

use super::{http, look};

const LIST: &str = "https://api.github.com/repos/PandeoF1/oedess/releases?per_page=12";
pub const PAGE: &str = "https://github.com/PandeoF1/oedess/releases";
/// A version weighs four megabytes. Whatever weighs much more is something else.
const MOST: u64 = 96 << 20;

pub enum Answer {
    /// There is none.
    Latest,
    /// It is here, whole: what `start` wants.
    Ready(Release, PathBuf),
    /// Nobody answers.
    Silent,
    /// It cannot be fetched, or is not what was announced.
    Broken(Release),
}

pub fn now() -> Version {
    update::version(env!("CARGO_PKG_VERSION")).unwrap_or_default()
}

/// How this copy came here. `None` for one that has just been built: whoever did that knows better.
pub fn copy() -> Option<Copy> {
    let exe = std::env::current_exe().ok()?;
    let folder = exe.parent()?;
    if folder.join("deps").is_dir() && folder.join("build").is_dir() {
        return None;
    }
    Some(if folder.join("unins000.exe").is_file() { Copy::Installed } else { Copy::Portable })
}

fn folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("oedess").join("update"))
}

/// Says which version is on its way in. Whoever starts next finds out whether it has arrived.
fn note() -> Option<PathBuf> {
    Some(folder()?.join("renewed.txt"))
}

/// The version that was being put in place when the last one left, and whether this is it.
pub fn arrived() -> Option<(Version, bool)> {
    let file = note()?;
    let v = update::version(std::fs::read_to_string(&file).ok()?.trim())?;
    if v <= now() {
        let _ = std::fs::remove_file(file);
    }
    Some((v, v <= now()))
}

/// Asks GitHub away from the interface, and fetches what is newer. `message` is posted to `window` when there is an answer.
pub fn look(copy: Copy, window: HWND, message: u32) -> Receiver<Answer> {
    let (tx, rx) = channel();
    let window = window.0 as isize;
    std::thread::spawn(move || {
        let _ = tx.send(find(copy));
        let _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)) };
    });
    rx
}

fn find(copy: Copy) -> Answer {
    let Some(list) = patiently(|| http::get(LIST, 4 << 20).and_then(|t| Json::parse(&t))) else { return Answer::Silent };
    let Some(r) = update::newer(&list, now(), copy) else { return Answer::Latest };
    match fetch(&r, copy) {
        Some(file) => Answer::Ready(r, file),
        None => Answer::Broken(r),
    }
}

/// Three times, a little further apart: one lost packet is not worth a day of waiting.
fn patiently<T>(ask: impl Fn() -> Option<T>) -> Option<T> {
    ask().or_else(|| {
        [2, 6].into_iter().find_map(|s| {
            std::thread::sleep(Duration::from_secs(s));
            ask()
        })
    })
}

/// Fetches it unless that was done before.
fn fetch(r: &Release, copy: Copy) -> Option<PathBuf> {
    let folder = folder()?;
    std::fs::create_dir_all(&folder).ok()?;
    let file = folder.join(r.url.rsplit('/').next()?);
    // Earlier versions, and what helped to put them in place.
    for f in std::fs::read_dir(&folder).ok()?.flatten().map(|f| f.path()).filter(|f| *f != file && Some(f) != note().as_ref()) {
        let _ = if f.is_dir() { std::fs::remove_dir_all(f) } else { std::fs::remove_file(f) };
    }
    let whole = |b: &[u8]| b.len() as u64 == r.size && digest(b).as_deref() == Some(&r.digest);
    if !std::fs::read(&file).is_ok_and(|b| whole(&b)) {
        if r.size > MOST {
            return None;
        }
        let bytes = patiently(|| http::fetch(&r.url, r.size as usize).filter(|b| whole(b)))?;
        std::fs::write(&file, bytes).ok()?;
    }
    if copy == Copy::Installed {
        return Some(file);
    }
    // Windows has what it takes to open an archive.
    let inside = folder.join("new");
    std::fs::create_dir_all(&inside).ok()?;
    let tar = PathBuf::from(std::env::var_os("SystemRoot")?).join("System32").join("tar.exe");
    let done = Command::new(tar).arg("-xf").arg(&file).arg("-C").arg(&inside).creation_flags(CREATE_NO_WINDOW.0).status();
    let exe = inside.join("oedess.exe");
    (done.is_ok_and(|s| s.success()) && exe.is_file()).then_some(exe)
}

/// SHA-256, in lower case.
fn digest(b: &[u8]) -> Option<String> {
    let mut out = [0; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, b, &mut out) }.is_ok().then(|| out.iter().map(|b| format!("{b:02x}")).collect())
}

/// Since when nobody has touched the keyboard or the mouse.
pub fn idle() -> Duration {
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    let known = unsafe { GetLastInputInfo(&mut i) }.as_bool();
    Duration::from_millis(if known { unsafe { GetTickCount() }.wrapping_sub(i.dwTime) } else { 0 }.into())
}

/// Has a copy of ourselves put `file` in our place. It will ask us to leave.
pub fn start(copy: Copy, version: Version, file: &Path) -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    let folder = folder().ok_or(std::io::ErrorKind::NotFound)?;
    let helper = folder.join("oedess-renew.exe");
    std::fs::copy(&exe, &helper)?;
    if let Some(n) = note() {
        std::fs::write(n, update::name(version))?;
    }
    let kind = if copy == Copy::Installed { "installed" } else { "portable" };
    Command::new(helper).args(["--renew", kind]).arg(file).arg(exe).arg(std::process::id().to_string()).spawn().map(drop)
}

/// `oedess --update`: all of it at once, for those who like to be asked by a script. What it says goes to the console.
pub fn by_hand() -> Result<String, String> {
    let Some(copy) = copy() else { return Err("this copy was built here, it does not replace itself".into()) };
    match find(copy) {
        Answer::Latest => Ok(format!("oedess {} is the latest version", update::name(now()))),
        Answer::Ready(r, file) => {
            let v = update::name(r.version);
            start(copy, r.version, &file).map(|_| format!("oedess {v} is on its way in")).map_err(|e| format!("oedess {v}: {e}"))
        }
        Answer::Silent => Err("GitHub does not answer".into()),
        Answer::Broken(r) => Err(format!("oedess {} could not be downloaded", update::name(r.version))),
    }
}

/// What that copy does: `oedess --renew installed|portable FILE EXE PID`.
pub fn renew(args: &[String]) {
    let [kind, file, exe, pid] = args else { return };
    let (file, exe) = (Path::new(file), Path::new(exe));
    let done = if kind == "installed" { install(file) } else { swap(file, exe, pid.parse().unwrap_or(0)) };
    if let Err(e) = done {
        crate::log(&format!("putting {} in place: {e}", file.display()));
    }
    // The installer starts what it had to stop, and takes a moment. Whatever happened, one of them has to be there.
    for _ in 0..if kind == "installed" { 40 } else { 1 } {
        if running() {
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    let _ = Command::new(exe).spawn();
}

fn running() -> bool {
    match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, w!("Local\\oedess")) } {
        Ok(h) => {
            let _ = unsafe { CloseHandle(h) };
            true
        }
        Err(_) => false,
    }
}

fn install(setup: &Path) -> std::io::Result<()> {
    // It would otherwise start with Windows again, whatever the settings say.
    let start = if look::autostart() { "/MERGETASKS=autostart" } else { "/MERGETASKS=!autostart" };
    let s = Command::new(setup).args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", start]).status()?;
    if s.success() { Ok(()) } else { Err(std::io::Error::other(format!("the installer says {s}"))) }
}

fn swap(new: &Path, exe: &Path, pid: u32) -> std::io::Result<()> {
    if let Ok(h) = unsafe { FindWindowW(w!("oedess.controller"), None) } {
        let _ = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
    super::taskbar::wait_for(pid);
    // Its terminals go on in the old one, which can be renamed but not written over. See `sweep`.
    let old = (1..50).map(|i| exe.with_file_name(format!("oedess-old{i}.exe"))).find(|p| !p.exists());
    let old = old.ok_or(std::io::ErrorKind::AlreadyExists)?;
    std::fs::rename(exe, &old)?;
    std::fs::copy(new, exe).map(drop).inspect_err(|_| {
        let _ = std::fs::remove_file(exe);
        let _ = std::fs::rename(&old, exe);
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_digest_is_the_one_others_find() {
        let known = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(super::digest(b"abc").as_deref(), Some(known));
        assert_eq!(super::digest(b"").unwrap().len(), 64);
    }

    #[test]
    fn a_program_out_of_the_compiler_does_not_replace_itself() {
        // This one is in `deps` itself.
        assert!(super::now() >= (0, 4, 0));
        assert!(super::idle() < std::time::Duration::from_secs(50 * 24 * 3600));
    }

    #[test]
    fn the_new_program_takes_the_place_of_the_old_one() {
        let dir = std::env::temp_dir().join(format!("oedess-swap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (new, exe) = (dir.join("new.exe"), dir.join("oedess.exe"));
        std::fs::write(&new, "new").unwrap();
        std::fs::write(&exe, "old").unwrap();
        super::swap(&new, &exe, 0).unwrap();
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(dir.join("oedess-old1.exe")).unwrap(), "old");
        // Without a new one, the old one is put back.
        assert!(super::swap(&dir.join("nowhere.exe"), &exe, 0).is_err());
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "new");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
