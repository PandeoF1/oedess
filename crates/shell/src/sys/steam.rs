//! Puts the glass theme of `extras/steaminrust` into SteamInRust, a client of Steam that Valve has no part in, and takes it out. We
//! neither contain nor fetch that client. Its window cannot be seen through: the theme brings the wallpaper, blurred.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Result;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::RECT;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
use windows::core::{PCWSTR, w};

use super::discord::running;
use super::firefox::{read, write};
use super::pictures::Source;
use super::{from_wide, wallpaper};
use crate::gfx::image::{self, Image};
use oedess_core::color::Color;
use oedess_core::steam::{ID, SLICES, before, choose, chosen, ground, made, theme};

/// Where SteamInRust is found, for the user to install.
pub const PAGE: &str = "https://github.com/madonchik123/SteamInRust/releases/latest";
const PROGRAM: &str = "steam-rs.exe";
/// What it goes back to when it is not known what was there before us: the look it starts with.
const FIRST: &str = "client";
/// Of the pictures. They are out of focus: the client stretches them without it being seen.
const WIDTH: u32 = 480;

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

    /// Writes the theme, unless it is already made of the same.
    fn put(&self, shade: Shade, of: &Source) -> Result<()> {
        let had = read(&self.sheet())?;
        let was = match read(&self.settings).ok().as_deref().and_then(chosen) {
            Some(id) if id != ID => id.to_owned(),
            _ => before(&had).unwrap_or(FIRST).to_owned(),
        };
        let new = theme(shade.dark, shade.accent, &was, &stamp(shade, of));
        let pictures = self.theme.join("images");
        if made(&had) != made(&new) || SLICES.iter().any(|s| !pictures.join(s.0).is_file()) {
            std::fs::create_dir_all(&pictures)?;
            draw(&pictures, of, shade.dark)?;
        }
        write(&self.sheet(), &had, &new)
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
        let pictures = self.theme.join("images");
        for (name, _) in SLICES {
            let _ = std::fs::remove_file(pictures.join(name));
        }
        // Only if they are empty.
        let _ = std::fs::remove_dir(pictures);
        let _ = std::fs::remove_dir(&self.theme);
        Ok(())
    }
}

/// Changes with anything the pictures are made of. The name of the wallpaper itself is nobody's business.
fn stamp(shade: Shade, of: &Source) -> String {
    let mut h = DefaultHasher::new();
    let written = of.path.as_ref().and_then(|p| p.metadata().ok()?.modified().ok());
    (env!("CARGO_PKG_VERSION"), shade.dark, format!("{of:?}"), written).hash(&mut h);
    format!("{:016x}", h.finish())
}

fn draw(folder: &Path, of: &Source, dark: bool) -> Result<()> {
    let (w, h) = of.size;
    let picture = of.path.as_ref().and_then(|p| image::load(p, of.screen, of.size, of.fit, of.background).ok());
    let [r, g, b] = of.background;
    let mut px = picture.map_or_else(|| [b, g, r, 255].repeat((w * h) as usize), |p| p.px);
    ground(&mut px, w as usize, h as usize, dark);
    let mut from = 0;
    for (name, end) in SLICES {
        let to = ((h as f32 * end) as u32).clamp(from + 1, h);
        let row = |y: u32| (y * w * 4) as usize;
        image::save_png(&Image { w, h: to - from, px: px[row(from)..row(to)].to_vec() }, &folder.join(name))?;
        from = to;
    }
    Ok(())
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

/// How things are, or nothing without Steam.
pub fn present() -> Option<State> {
    let home = home()?;
    if there(&home) {
        return Some(home.state());
    }
    told(w!("Software\\Valve\\Steam"), w!("SteamPath")).map(|_| State::Bare)
}

/// With the main screen, that starts at the origin.
fn source() -> Source {
    let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN).max(1), GetSystemMetrics(SM_CYSCREEN).max(1)) };
    let size = (WIDTH, (WIDTH * h as u32 / w as u32).clamp(SLICES.len() as u32 * 20, 4 * WIDTH));
    wallpaper::source(RECT { left: 0, top: 0, right: w, bottom: h }, size)
}

fn put(home: &Home, shade: Shade) -> bool {
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let done = home.put(shade, &source());
    if com {
        unsafe { CoUninitialize() };
    }
    done.inspect_err(|e| crate::log(&format!("the theme of SteamInRust: {e}"))).is_ok()
}

/// Our own look or the wallpaper may have changed. The client shows it the next time it starts.
pub fn follow(shade: Shade) {
    std::thread::spawn(move || home().filter(|h| h.state() == State::On).map(|h| put(&h, shade)));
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
    use crate::gfx::image::Fit;

    /// With the wallpaper of this PC, to be opened by the client with `--theme-dir`.
    #[test]
    #[ignore = "writes where OEDESS_SEEN says"]
    fn the_theme_to_look_at() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let to = PathBuf::from(std::env::var_os("OEDESS_SEEN").unwrap());
        for (dark, name) in [(true, "steam-dark"), (false, "steam-light")] {
            let home = Home { settings: to.join("none"), theme: to.join(name) };
            home.put(Shade { dark, accent: Color::hex(0x3d8bff) }, &source()).unwrap();
        }
    }

    #[test]
    fn the_theme_leaves_the_client_as_it_was() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let root = std::env::temp_dir().join(format!("oedess-steam-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let home = Home::new(&root);
        let shade = Shade { dark: true, accent: Color::hex(0xff7a45) };
        let of = |background| Source { path: None, screen: (1920, 1080), size: (480, 270), fit: Fit::Fill, background };

        // Never opened: the theme waits there to be chosen.
        home.put(shade, &of([200, 40, 40])).unwrap();
        assert!(home.choose(ID).is_none() && home.state() == State::Off);

        let mine = "{\n    \"prefs\": \"(skin:(id:\\\"oled\\\",accent:None),zoom:1.0,client_look_started:true)\",\n}";
        std::fs::create_dir_all(home.settings.parent().unwrap()).unwrap();
        std::fs::write(&home.settings, mine).unwrap();
        home.put(shade, &of([200, 40, 40])).unwrap();
        home.choose(ID).unwrap().unwrap();
        assert_eq!(home.state(), State::On);
        let pictures = home.theme.join("images");
        let heights: Vec<_> = SLICES.iter().map(|s| std::fs::read(pictures.join(s.0)).unwrap()[20..24].to_vec()).collect();
        assert_eq!(heights.iter().map(|h| u32::from_be_bytes(h[..].try_into().unwrap())).sum::<u32>(), 270);

        // Nothing new, nothing written; another wallpaper, other pictures, and it still knows what was there.
        let page = pictures.join("page.png");
        std::fs::write(&page, "ours").unwrap();
        home.put(shade, &of([200, 40, 40])).unwrap();
        assert_eq!(std::fs::read(&page).unwrap(), b"ours");
        home.put(shade, &of([40, 40, 200])).unwrap();
        assert_ne!(std::fs::read(&page).unwrap(), b"ours");

        home.take().unwrap();
        assert_eq!(std::fs::read_to_string(&home.settings).unwrap(), mine);
        assert!(!home.theme.exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
