//! Everything that talks to Windows outside of drawing.

pub mod about;
pub mod agenda;
pub mod apps;
pub mod audio;
pub mod bluetooth;
pub mod brightness;
pub mod call;
pub mod caption;
pub mod clipboard;
pub mod commands;
pub mod desktop;
pub mod discord;
pub mod displays;
pub mod files;
pub mod finder;
pub mod firefox;
pub mod gpu;
pub mod heat;
pub mod helper;
pub mod http;
pub mod look;
pub mod menus;
pub mod net;
pub mod notices;
pub mod outlook;
pub mod own;
pub mod pads;
pub mod phone;
pub mod pictures;
pub mod places;
pub mod player;
pub mod prism;
pub mod pterodactyl;
pub mod pty;
pub mod quiet;
pub mod spotify;
pub mod stats;
pub mod steam;
pub mod suite;
pub mod taskbar;
pub mod thermometer;
pub mod title;
pub mod transport;
pub mod tray;
pub mod update;
pub mod wallpaper;
pub mod weather;
pub mod winkey;
pub mod wlan;

use windows::core::HSTRING;

/// Text up to the first NUL.
pub fn from_wide(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}

pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> HSTRING {
    HSTRING::from(s.as_ref())
}

/// `%APPDATA%\oedess`
pub fn config_dir() -> std::path::PathBuf {
    own("APPDATA")
}

/// `%LOCALAPPDATA%\oedess`: what is worth nothing on another computer.
pub fn local_dir() -> std::path::PathBuf {
    own("LOCALAPPDATA")
}

/// The tests have folders of their own: those of whoever runs them are none of their business.
fn own(folder: &str) -> std::path::PathBuf {
    if cfg!(test) {
        static HOME: std::sync::LazyLock<std::path::PathBuf> = std::sync::LazyLock::new(|| {
            let home = std::env::temp_dir().join(format!("oedess-home-{}", std::process::id()));
            // Windows gives the same numbers again: what an earlier run left there is not ours.
            let _ = std::fs::remove_dir_all(&home);
            home
        });
        return HOME.join(folder);
    }
    std::path::PathBuf::from(std::env::var_os(folder).unwrap_or_default()).join("oedess")
}
