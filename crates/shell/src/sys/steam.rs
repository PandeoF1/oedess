//! Puts the glass theme of `extras/steaminrust` into SteamInRust, a client of Steam that Valve has no part in, and takes it out. We
//! neither contain nor fetch that client. The theme leaves its pages clear, and Windows is asked to show what is behind them.

use std::io::Result;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{HWND, TRUE};
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::UI::Controls::MARGINS;
use windows::core::{PCWSTR, w};

use super::discord::running;
use super::firefox::{read, write};
use super::from_wide;
use oedess_core::color::Color;
use oedess_core::steam::{ID, before, choose, chosen, theme};

/// Where SteamInRust is found, for the user to install.
pub const PAGE: &str = "https://github.com/madonchik123/SteamInRust/releases/latest";
const PROGRAM: &str = "steam-rs.exe";
/// How the path of the program ends, for its windows to be known by.
pub const KEY: &str = "\\steam-rs.exe";
/// What it goes back to when it is not known what was there before us: the look it starts with.
const FIRST: &str = "client";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Steam alone, without that client.
    Bare,
    Off,
    On,
}

/// Why nothing has changed yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    /// The user has not yet read whose client it is.
    Warned,
    /// The client first. Its page is open.
    Missing,
    /// The theme is there, for the user to choose: the client is running, or has never been.
    Choose,
    /// The client is running, and would write over what we write.
    Running,
    Failed,
}

/// What our theme takes after.
#[derive(Clone, Copy, PartialEq)]
pub struct Shade {
    pub dark: bool,
    pub accent: Color,
}

/// Where the client keeps its things.
struct Home {
    settings: PathBuf,
    theme: PathBuf,
}

impl Home {
    fn new(roaming: &Path) -> Self {
        let own = roaming.join("SteamInRust");
        Self { settings: own.join("data\\app.ron"), theme: own.join("SteamInRust\\config\\themes").join(ID) }
    }

    fn sheet(&self) -> PathBuf {
        self.theme.join("theme.toml")
    }

    fn state(&self) -> State {
        let on = self.sheet().is_file() && read(&self.settings).is_ok_and(|s| chosen(&s) == Some(ID));
        if on { State::On } else { State::Off }
    }

    fn put(&self, shade: Shade) -> Result<()> {
        let had = read(&self.sheet())?;
        let was = match read(&self.settings).ok().as_deref().and_then(chosen) {
            Some(id) if id != ID => id.to_owned(),
            _ => before(&had).unwrap_or(FIRST).to_owned(),
        };
        std::fs::create_dir_all(&self.theme)?;
        write(&self.sheet(), &had, &theme(shade.dark, shade.accent, &was))
    }

    fn choose(&self, id: &str) -> Option<Result<()>> {
        let old = read(&self.settings).ok()?;
        Some(write(&self.settings, &old, &choose(&old, id)?))
    }

    fn take(&self) -> Result<()> {
        let had = read(&self.sheet())?;
        if self.state() == State::On {
            self.choose(before(&had).unwrap_or(FIRST)).unwrap_or(Ok(()))?;
        }
        write(&self.sheet(), &had, "")?;
        // Only if it is empty.
        let _ = std::fs::remove_dir(&self.theme);
        Ok(())
    }
}

fn home() -> Option<Home> {
    Some(Home::new(&PathBuf::from(std::env::var_os("APPDATA")?)))
}

fn told(key: PCWSTR, value: PCWSTR) -> Option<PathBuf> {
    let mut b = [0u16; 1024];
    let mut size = size_of_val(&b) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, value, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut size)) };
    r.is_ok().then(|| from_wide(&b).into())
}

/// Installed, or unpacked somewhere and opened once.
fn there(home: &Home) -> bool {
    let usual = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Programs\\SteamInRust"));
    let told = told(w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\SteamInRust"), w!("InstallLocation"));
    told.into_iter().chain(usual).any(|p| p.join(PROGRAM).is_file()) || home.settings.is_file()
}

fn put(home: &Home, shade: Shade) -> bool {
    home.put(shade).inspect_err(|e| crate::log(&format!("the theme of SteamInRust: {e}"))).is_ok()
}

/// How things are, or nothing without Steam. Our own look may have changed since: the client shows it the next time it starts.
pub fn present(shade: Shade) -> Option<State> {
    let home = home()?;
    if !there(&home) {
        return told(w!("Software\\Valve\\Steam"), w!("SteamPath")).map(|_| State::Bare);
    }
    let state = home.state();
    if state == State::On {
        put(&home, shade);
    }
    Some(state)
}

/// Has Windows show what is behind a window of the client, blurred, wherever it paints nothing.
pub fn clear(window: isize, dark: bool) {
    let h = HWND(window as _);
    unsafe {
        // An empty region: what the client leaves clear is, without a blur of its own.
        let none = CreateRectRgn(0, 0, -1, -1);
        let seen = DWM_BLURBEHIND { dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION, fEnable: TRUE, hRgnBlur: none, ..Default::default() };
        // From the bottom: from the top, Windows would draw its own buttons under those of the client.
        let all = MARGINS { cyBottomHeight: 20_000, ..Default::default() };
        let done = DwmEnableBlurBehindWindow(h, &seen).and_then(|()| DwmExtendFrameIntoClientArea(h, &all));
        let _ = DeleteObject(none.into());
        let (dark, kind) = (i32::from(dark), DWMSBT_TRANSIENTWINDOW);
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4);
        let done = done.and_then(|()| DwmSetWindowAttribute(h, DWMWA_SYSTEMBACKDROP_TYPE, (&raw const kind).cast(), 4));
        if let Err(e) = done {
            crate::log(&format!("the glass of SteamInRust: {e}"));
        }
    }
}

/// Puts the theme on, or says what stands in the way.
pub fn dress(shade: Shade) -> Option<Wait> {
    let home = home()?;
    if !there(&home) {
        return Some(Wait::Missing);
    }
    if !put(&home, shade) {
        return Some(Wait::Failed);
    }
    if running(PROGRAM) {
        return Some(Wait::Choose);
    }
    match home.choose(ID) {
        Some(Ok(())) => None,
        Some(Err(e)) => {
            crate::log(&format!("the theme of SteamInRust: {e}"));
            Some(Wait::Failed)
        }
        None => Some(Wait::Choose),
    }
}

pub fn undress() -> Option<Wait> {
    if running(PROGRAM) {
        return Some(Wait::Running);
    }
    let e = home()?.take().err()?;
    crate::log(&format!("the theme of SteamInRust: {e}"));
    Some(Wait::Failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On the window of a client opened with `--theme-dir`: `OEDESS_SEEN` says where the theme goes, `OEDESS_WINDOW` which window.
    #[test]
    #[ignore = "changes a window of another program"]
    fn the_glass_to_look_at() {
        let told = |k| std::env::var(k).unwrap();
        let dark = told("OEDESS_DARK") == "1";
        let home = Home { settings: "none".into(), theme: told("OEDESS_SEEN").into() };
        home.put(Shade { dark, accent: Color::hex(0x3d8bff) }).unwrap();
        if let Ok(w) = told("OEDESS_WINDOW").parse() {
            clear(w, dark);
        }
    }

    #[test]
    fn the_theme_leaves_the_client_as_it_was() {
        let root = std::env::temp_dir().join(format!("oedess-steam-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let home = Home::new(&root);
        let shade = Shade { dark: true, accent: Color::hex(0xff7a45) };

        // Never opened: the theme waits there to be chosen.
        home.put(shade).unwrap();
        assert!(home.choose(ID).is_none() && home.state() == State::Off);

        let mine = "{\n    \"prefs\": \"(skin:(id:\\\"oled\\\",accent:None),zoom:1.0,client_look_started:true)\",\n}";
        std::fs::create_dir_all(home.settings.parent().unwrap()).unwrap();
        std::fs::write(&home.settings, mine).unwrap();
        home.put(shade).unwrap();
        home.choose(ID).unwrap().unwrap();
        assert_eq!(home.state(), State::On);
        // Another look of ours, and it still knows what was there.
        home.put(Shade { dark: false, ..shade }).unwrap();
        let sheet = std::fs::read_to_string(home.sheet()).unwrap();
        assert!(sheet.starts_with("# before: oled\n") && sheet.contains("dark = false"));

        home.take().unwrap();
        assert_eq!(std::fs::read_to_string(&home.settings).unwrap(), mine);
        assert!(!home.theme.exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
