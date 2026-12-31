//! Whether one is on a call: Windows writes down which program is using the microphone, and says when that changes.
//!
//! Nothing is heard here, and nothing is asked of the program itself.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{HSTRING, PCWSTR, w};

use super::audio::{Audio, Voice};
use super::config_dir;

const USES: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\microphone");

/// Programs one talks to others through, and their names. A browser may be one, or only listen to what one dictates.
const CALLERS: [(&str, &str); 16] = [
    ("discord", "Discord"),
    ("discordptb", "Discord PTB"),
    ("discordcanary", "Discord Canary"),
    ("vesktop", "Vesktop"),
    ("ms-teams", "Teams"),
    ("teams", "Teams"),
    ("zoom", "Zoom"),
    ("slack", "Slack"),
    ("whatsapp", "WhatsApp"),
    ("whatsapp.root", "WhatsApp"),
    ("telegram", "Telegram"),
    ("signal", "Signal"),
    ("skype", "Skype"),
    ("element", "Element"),
    ("ts3client_win64", "TeamSpeak"),
    ("teamspeak", "TeamSpeak"),
];

pub fn name(exe: &Path) -> Option<&'static str> {
    let stem = exe.file_stem()?.to_string_lossy().to_lowercase();
    CALLERS.iter().find(|c| c.0 == stem).map(|c| c.1)
}

/// Sends `message` to `window` each time a program starts or stops using the microphone. For as long as we run: it sleeps until then.
pub fn watch(window: HWND, message: u32) {
    let window = window.0 as isize;
    std::thread::spawn(move || unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, USES, None, KEY_NOTIFY, &mut key).is_err() {
            return;
        }
        let what = REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET;
        while RegNotifyChangeKeyValue(key, true, what, None, false).is_ok() {
            if PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)).is_err() {
                break;
            }
            // It writes several things at once.
            std::thread::sleep(Duration::from_millis(200));
        }
        let _ = RegCloseKey(key);
    });
}

/// Since when a classic program has been using the microphone.
fn since(exe: &Path) -> Option<Instant> {
    let key = format!("{}\\NonPackaged\\{}", unsafe { USES.to_string() }.ok()?, exe.to_string_lossy().replace('\\', "#"));
    let number = |value: PCWSTR| {
        let (mut v, mut size) = (0u64, 8u32);
        let r = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(&key), value, RRF_RT_REG_QWORD, None, Some((&raw mut v).cast()), Some(&mut size))
        };
        r.is_ok().then_some(v)
    };
    // Still at it.
    number(w!("LastUsedTimeStop")).filter(|v| *v == 0)?;
    // In tenths of a microsecond since 1601.
    let from = number(w!("LastUsedTimeStart"))?.checked_sub(116_444_736_000_000_000)? / 10_000;
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).ok()?.as_millis() as u64;
    Instant::now().checked_sub(Duration::from_millis(now.checked_sub(from)?))
}

pub struct Caller {
    pub exe: PathBuf,
    pub name: &'static str,
    pub since: Instant,
    /// What it hears of us.
    pub ear: Voice,
}

/// The one that has been at it the longest.
pub fn now(a: &Audio) -> Option<Caller> {
    let all = a.users(true).into_iter().filter_map(|(exe, ear)| {
        let (name, since) = (name(&exe)?, since(&exe).unwrap_or_else(Instant::now));
        Some(Caller { exe, name, since, ear })
    });
    all.min_by_key(|c| c.since)
}

/// What one hears of it.
pub fn mouth(a: &Audio, exe: &Path) -> Option<Voice> {
    a.users(false).into_iter().find(|u| u.0 == exe).map(|u| u.1)
}

/// Windows remembers a microphone that was cut, call after call: so do we, to give it back whatever happens in between.
fn note() -> PathBuf {
    config_dir().join("muted.txt")
}

pub fn remember(exe: Option<&Path>) {
    let _ = match exe {
        Some(e) => std::fs::write(note(), e.to_string_lossy().as_bytes()),
        None => std::fs::remove_file(note()),
    };
}

pub fn forgotten(exe: &Path) -> bool {
    // Discord changes its folder with each version.
    std::fs::read_to_string(note()).is_ok_and(|s| Path::new(s.trim()).file_name() == exe.file_name())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_those_one_calls_with_count() {
        assert_eq!(name(Path::new("C:\\Users\\x\\AppData\\Local\\Discord\\app-1.0.9200\\Discord.exe")), Some("Discord"));
        assert_eq!(name(Path::new("C:\\Program Files\\Mozilla Firefox\\firefox.exe")), None);
        assert_eq!(name(Path::new("")), None);
    }

    #[test]
    fn a_microphone_that_was_cut_is_not_forgotten() {
        let _ = std::fs::create_dir_all(config_dir());
        let at = |v: &str| PathBuf::from(format!("C:\\Discord\\app-{v}\\Discord.exe"));
        remember(Some(&at("1")));
        assert!(forgotten(&at("2")) && !forgotten(Path::new("C:\\Zoom\\Zoom.exe")));
        remember(None);
        assert!(!forgotten(&at("1")));
    }

    /// `cargo test who_is_on_a_call -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn who_is_on_a_call() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let a = Audio::new(HWND::default(), 0).unwrap();
        let from = Instant::now();
        let (hear, speak) = (a.users(true).len(), a.users(false).len());
        println!("{hear} listen, {speak} speak, in {:?}", from.elapsed());
        println!("call: {:?}", now(&a).map(|c| (c.name, c.since.elapsed(), c.ear.muted())));
    }
}
