#![cfg_attr(not(test), windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("oedess only runs on Windows 11.");
}

#[cfg(windows)]
mod access;
#[cfg(windows)]
mod app;
#[cfg(windows)]
mod behind;
#[cfg(windows)]
mod gfx;
#[cfg(windows)]
mod live;
#[cfg(windows)]
mod model;
#[cfg(windows)]
mod paint;
#[cfg(windows)]
mod preview;
#[cfg(windows)]
mod screen;
#[cfg(windows)]
mod suite;
#[cfg(windows)]
mod sys;
#[cfg(windows)]
mod trace;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod views;
#[cfg(windows)]
mod window;

#[cfg(windows)]
pub use imp::*;

#[cfg(windows)]
mod imp {
    use std::io::Write;

    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, LPARAM, WPARAM};
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, FindWindowW, PostMessageW, WM_APP, WM_CLOSE};
    use windows::core::w;

    use crate::{app, preview, suite, sys};

    pub const OPEN_SETTINGS: u32 = WM_APP + 20;
    /// See `trace`. `wparam`: whether to write it down, or only to start over.
    pub const REPORT: u32 = WM_APP + 24;

    const HELP: &str = "oedess - a liquid glass dock and menu bar for Windows 11

  oedess                     start; when already running, open the settings
  oedess --quit              stop, and put the Windows taskbar back
  oedess --open terminal     a terminal made of glass; a folder may follow
  oedess --open files        a file window; a folder may follow
  oedess --open music        Spotify in a window of glass
  oedess --update            look for a newer version on GitHub, and put it in place
  oedess --restore           put the Windows taskbar back, nothing else
  oedess --preview FILE.png  draw the interface into a picture
                             [--style onde|cupertino|ilots] [--scene desktop|menu|control|launcher|settings|...]
                             [--size WxH] [--edge bottom|left|right] [--widgets on]
                             [--theme dark|light] [--icons tile|natural|mono|tinted] [--scale N]
  oedess --help";

    pub fn log_file() -> Option<std::path::PathBuf> {
        Some(std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("oedess").join("oedess.log"))
    }

    /// Appends to `%LOCALAPPDATA%\\oedess\\oedess.log`. Used for problems only, so the file stays tiny.
    pub fn log(message: &str) {
        // What a test provokes is no problem of whoever uses this computer.
        if cfg!(test) {
            return eprintln!("{message}");
        }
        let Some(file) = log_file() else { return };
        let _ = file.parent().map(std::fs::create_dir_all);
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
            let _ = writeln!(f, "{message}");
        }
    }

    pub fn main() {
        let args: Vec<String> = std::env::args().skip(1).collect();
        // With more rights than ours: nothing else happens there.
        let done = match args.first().map(String::as_str) {
            Some("--heat") => Some(sys::thermometer::serve().is_ok()),
            Some("--heat-on") => Some(args.get(1).is_some_and(|sid| sys::thermometer::install(sid))),
            Some("--heat-off") => Some(sys::thermometer::remove()),
            _ => None,
        };
        if let Some(done) = done {
            std::process::exit(!done as i32);
        }
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        if !args.is_empty() {
            // A windowed program has no console of its own; borrow the one it was started from.
            let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
        }
        let running = || unsafe { FindWindowW(w!("oedess.controller"), None).ok() };
        match args.first().map(String::as_str) {
            None => start(),
            Some("--guard") => {
                if let (Some(pid), Some(state)) = (args.get(1).and_then(|a| a.parse().ok()), args.get(2).and_then(|a| a.parse().ok())) {
                    sys::taskbar::guard(pid, state);
                }
            }
            Some("--clerk") => sys::pictures::clerk(),
            Some("--update") => match sys::update::by_hand() {
                Ok(s) => println!("{s}"),
                Err(e) => {
                    eprintln!("oedess: {e}");
                    std::process::exit(1);
                }
            },
            Some("--find") => sys::update::errand(&args[1..]),
            // From a copy of this program, to put another in its place.
            Some("--renew") => sys::update::renew(&args[1..]),
            Some("--after") => {
                sys::taskbar::wait_for(args.get(1).and_then(|a| a.parse().ok()).unwrap_or(0));
                start();
            }
            Some("--quit") => match running() {
                Some(h) => drop(unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) }),
                None => eprintln!("oedess is not running"),
            },
            Some("--restore") => {
                sys::caption::give_back();
                sys::taskbar::show(0);
                sys::desktop::show_explorers();
                sys::displays::give_back();
            }
            // The menu of a file: path, and where on the screen.
            Some("--menu") => {
                let n = |i: usize| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(0);
                if let Some(Err(e)) = args.get(1).map(|p| sys::desktop::run_menu(p, n(2), n(3))) {
                    log(&format!("the menu of a file: {e}"));
                }
            }
            Some("--properties") => {
                if let Some(Err(e)) = args.get(1).map(|p| sys::files::run_properties(p)) {
                    log(&format!("the properties of a file: {e}"));
                }
            }
            // A file, from the folder it is in.
            Some("--run") => {
                if let (Some(file), Some(folder)) = (args.get(1), args.get(2))
                    && let Err(e) = sys::apps::run(file, folder)
                {
                    log(&format!("opening a file: {e}"));
                }
            }
            // A terminal or a file window, in a process that only holds those.
            Some("--open") => {
                let kind = args.get(1).and_then(|k| sys::suite::Kind::from(k)).unwrap_or(sys::suite::Kind::Files);
                std::panic::set_hook(Box::new(|p| log(&format!("windows: {p}"))));
                if let Err(e) = suite::run(kind, args.get(2).map_or("", |f| f)) {
                    log(&format!("windows: {e}"));
                    std::process::exit(1);
                }
            }
            Some("--preview") => {
                if let Err(e) = preview::run(&args[1..]) {
                    eprintln!("oedess: {e}");
                    std::process::exit(1);
                }
            }
            Some("--help" | "-h") => println!("{HELP}"),
            Some(other) => {
                eprintln!("oedess: unknown option {other}\n\n{HELP}");
                std::process::exit(2);
            }
        }
    }

    /// An update leaves the executable under another name when a terminal is still running in it.
    fn sweep() {
        let folder = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.to_owned()));
        for f in folder.and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten() {
            let name = f.file_name().to_string_lossy().into_owned();
            if name.starts_with("oedess-old") && name.ends_with(".exe") {
                let _ = std::fs::remove_file(f.path());
            }
        }
    }

    fn start() {
        unsafe {
            let _mutex = CreateMutexW(None, false, w!("Local\\oedess"));
            if GetLastError() == ERROR_ALREADY_EXISTS {
                if let Ok(h) = FindWindowW(w!("oedess.controller"), None) {
                    let _ = AllowSetForegroundWindow(windows::Win32::UI::WindowsAndMessaging::ASFW_ANY);
                    let _ = PostMessageW(Some(h), OPEN_SETTINGS, WPARAM(0), LPARAM(0));
                }
                return;
            }
        }
        std::panic::set_hook(Box::new(|p| log(&format!("{p}"))));
        sweep();
        let began = std::time::Instant::now();
        if let Err(e) = app::App::new().and_then(app::App::run) {
            log(&format!("stopped: {e}"));
            // A lost graphics device (driver update, GPU reset) invalidates everything we hold. Starting over is both the
            // simplest and the most reliable cure; the minimum run time keeps a broken driver from causing a loop.
            if began.elapsed().as_secs() > 20
                && let Ok(exe) = std::env::current_exe()
            {
                let _ = std::process::Command::new(exe).args(["--after", &std::process::id().to_string()]).spawn();
            }
            std::process::exit(1);
        }
    }
}
