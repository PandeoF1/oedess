//! The terminal and the files, seen from outside: they live in a process of their own, that starts with the first window and
//! ends with the last. Nothing of them weighs on the dock, and what runs in a terminal survives it.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Threading::{CreateEventW, EVENT_MODIFY_STATE, OpenEventW, ResetEvent, SetEvent, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use crate::model::Program;
use crate::window::{WM_ASKED, WM_LOOK, WM_POSE, WM_READY, WM_RELOAD};
use oedess_core::search;
use oedess_core::text::{Lang, S};

/// Stands before the kind of window wherever a program is expected.
pub const SCHEME: &str = "oedess:";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Terminal,
    Files,
    Music,
    Servers,
}

impl Kind {
    pub const ALL: [Self; 4] = [Self::Terminal, Self::Files, Self::Music, Self::Servers];

    pub fn key(self) -> &'static str {
        match self {
            Self::Terminal => "terminal",
            Self::Files => "files",
            Self::Music => "music",
            Self::Servers => "pterodactyl",
        }
    }

    pub fn from(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.key() == key)
    }

    /// What the dock and the search know it by.
    pub fn target(self) -> String {
        format!("{SCHEME}{}", self.key())
    }

    pub fn name(self, l: Lang) -> &'static str {
        match self {
            Self::Terminal => S::OwnTerminal,
            Self::Files => S::OwnFiles,
            Self::Music => S::OwnMusic,
            Self::Servers => S::Pterodactyl,
        }
        .get(l)
    }

    /// What else people call it, in both languages, ready to be searched.
    pub fn words(self) -> &'static [&'static str] {
        match self {
            Self::Terminal => {
                &["terminal", "console", "command prompt", "invite de commandes", "shell", "powershell", "cmd", "bash", "wsl"]
            }
            Self::Files => &["files", "folders", "explorer", "fichiers", "dossiers", "explorateur"],
            Self::Music => &["music", "songs", "playlists", "spotify", "musique", "chansons"],
            Self::Servers => &["pterodactyl", "game servers", "panel", "hosting", "serveurs", "hebergement"],
        }
    }

    /// Number of its picture in the executable. The first is the one of oedess itself.
    pub fn icon(self) -> u16 {
        self as u16 + 2
    }
}

pub fn of(target: &str) -> Option<Kind> {
    Kind::from(target.strip_prefix(SCHEME)?)
}

/// For the search. Whoever has no server does not look for that window.
pub fn programs(l: Lang, servers: bool) -> impl Iterator<Item = Program> {
    let all = Kind::ALL.into_iter().filter(move |k| *k != Kind::Servers || servers);
    all.map(move |k| Program { name: k.name(l).into(), target: k.target(), key: k.target(), folded: search::fold(k.name(l)) })
}

/// Names are asked for deep inside of the list of windows, that knows nothing of languages.
static FRENCH: AtomicBool = AtomicBool::new(false);

pub fn speak(l: Lang) {
    FRENCH.store(l == Lang::Fr, Relaxed);
}

pub fn language() -> Lang {
    if FRENCH.load(Relaxed) { Lang::Fr } else { Lang::En }
}

fn host() -> Option<HWND> {
    unsafe { FindWindowW(w!("oedess.suite"), None) }.ok()
}

/// Opens a window, on a folder when there is one.
pub fn open(kind: Kind, folder: &str) {
    // The click was ours: pass on the right to come to the front.
    let allow = |pid| drop(unsafe { AllowSetForegroundWindow(pid) });
    if let Some(h) = host() {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        allow(pid);
        if ask(h, kind, folder) {
            return;
        }
    }
    let Ok(exe) = std::env::current_exe() else { return };
    if let Ok(c) = std::process::Command::new(exe).args(["--open", kind.key(), folder]).spawn() {
        allow(c.id());
    }
}

/// Hands a request to the process that is already there. Returns whether it took it.
pub fn ask(h: HWND, kind: Kind, folder: &str) -> bool {
    let text: Vec<u16> = format!("{}\t{folder}", kind.key()).encode_utf16().collect();
    let d = COPYDATASTRUCT { dwData: WM_ASKED as usize, cbData: text.len() as u32 * 2, lpData: text.as_ptr() as *mut _ };
    let mut r = 0;
    let lp = LPARAM(&raw const d as isize);
    unsafe { SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), lp, SMTO_ABORTIFHUNG, 2000, Some(&mut r)).0 != 0 && r != 0 }
}

/// Shows the settings of oedess. Nothing, when only one of our windows was started.
pub fn settings() {
    if let Ok(h) = unsafe { FindWindowW(w!("oedess.controller"), None) } {
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(h, Some(&mut pid));
            let _ = AllowSetForegroundWindow(pid);
            let _ = PostMessageW(Some(h), crate::OPEN_SETTINGS, WPARAM(0), LPARAM(0));
        }
    }
}

/// The settings have changed.
pub fn reload() {
    if let Some(h) = host() {
        let _ = unsafe { PostMessageW(Some(h), WM_RELOAD, WPARAM(0), LPARAM(0)) };
    }
}

/// What lies behind all windows is not what it was.
pub fn look() {
    if let Some(h) = host() {
        let _ = unsafe { PostMessageW(Some(h), WM_LOOK, WPARAM(0), LPARAM(0)) };
    }
}

const DRAWN: PCWSTR = w!("Local\\oedess-ready");

/// Has one of our windows drawn as it will be in front, before it goes there: Windows shows at once what a window holds, and what was
/// behind it so far is not what will be. Not posted and forgotten, but not waited for any longer than a hand would notice.
pub fn ready(h: HWND) {
    unsafe {
        if kind_of(h).is_none() || !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || h == GetForegroundWindow() {
            return;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let (Some(to), true) = (host(), pid != std::process::id()) else { return };
        let Ok(drawn) = CreateEventW(None, false, false, DRAWN) else { return };
        let _ = ResetEvent(drawn);
        if PostMessageW(Some(to), WM_READY, WPARAM(h.0 as usize), LPARAM(0)).is_ok() {
            WaitForSingleObject(drawn, 90);
        }
        let _ = CloseHandle(drawn);
    }
}

/// The answer to it.
pub fn is_ready() {
    unsafe {
        if let Ok(e) = OpenEventW(EVENT_MODIFY_STATE, false, DRAWN) {
            let _ = SetEvent(e);
            let _ = CloseHandle(e);
        }
    }
}

/// While it lasts, the glass of our windows shows the wallpaper, not the windows behind: in a small picture of a window, another one
/// has no business.
pub struct Pose(());

impl Pose {
    pub fn new() -> Self {
        pose(true);
        Self(())
    }
}

impl Drop for Pose {
    fn drop(&mut self) {
        pose(false);
    }
}

fn pose(on: bool) {
    if let Some(h) = host() {
        let _ = unsafe { PostMessageW(Some(h), WM_POSE, WPARAM(on as usize), LPARAM(0)) };
    }
}

/// Oedess goes: the music that goes on behind a closed window would have nobody left to stop it.
pub fn hush() {
    unsafe extern "system" fn each(h: HWND, _: LPARAM) -> windows::core::BOOL {
        if kind_of(h) == Some(Kind::Music) && !unsafe { IsWindowVisible(h) }.as_bool() {
            let _ = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        true.into()
    }
    let _ = unsafe { EnumWindows(Some(each), LPARAM(0)) };
}

/// Marks a window, for the dock to know what it is.
pub fn mark(h: HWND, kind: Kind) {
    let _ = unsafe { SetPropW(h, w!("oedess.kind"), Some(HANDLE((kind as usize + 1) as _))) };
}

pub fn unmark(h: HWND) {
    let _ = unsafe { RemovePropW(h, w!("oedess.kind")) };
}

/// What a window of oedess in another process is.
pub fn kind_of(h: HWND) -> Option<Kind> {
    let n = unsafe { GetPropW(h, w!("oedess.kind")) }.0 as usize;
    Kind::ALL.get(n.checked_sub(1)?).copied()
}
