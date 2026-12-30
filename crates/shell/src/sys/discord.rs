//! Puts the glass theme of `extras/discord` into Discord, by way of Vencord, and takes it out. Neither of the two is ours: the first is
//! left alone, and the second is not fetched. It is only told of one more theme.

use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::*;

use super::firefox::{read, write};
use oedess_core::discord::{THEME, ground, is_on, put_on, take_off};

/// Where Vencord is found, for the user to install.
pub const PAGE: &str = "https://vencord.dev/download";
const SHEET: &str = include_str!("../../../../extras/discord/glass.css");
/// First line of our copy of the sheet: what was behind the window before us.
const BEFORE: &str = "/* before: ";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Without Vencord.
    Bare,
    Off,
    On,
}

/// Why nothing has changed yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    /// The user has not yet read what Discord thinks of it.
    Warned,
    /// Vencord first. Its page is open.
    Vencord,
    /// Discord is running, and would write over what we write.
    Running,
    Failed,
}

fn settings(home: &Path) -> PathBuf {
    home.join("settings").join("settings.json")
}

fn sheet(before: &str) -> String {
    format!("{BEFORE}{before} */\n{SHEET}")
}

fn before(theme: &str) -> &str {
    theme.strip_prefix(BEFORE).and_then(|t| t.split_once(" */")).map_or("none", |t| t.0)
}

fn look(home: &Path) -> State {
    if !home.is_dir() {
        return State::Bare;
    }
    let file = home.join("themes").join(THEME);
    match read(&file) {
        Ok(old) if !old.is_empty() && read(&settings(home)).is_ok_and(|s| is_on(&s)) => {
            // It may be the one of an older version.
            if let Err(e) = write(&file, &old, &sheet(before(&old))) {
                crate::log(&format!("the theme of Discord: {e}"));
            }
            State::On
        }
        _ => State::Off,
    }
}

fn set(home: &Path, on: bool) -> Result<()> {
    let (file, theme) = (settings(home), home.join("themes").join(THEME));
    let (old, had) = (read(&file)?, read(&theme)?);
    let unread = || Error::new(ErrorKind::InvalidData, "the settings of Vencord make no sense");
    if on {
        let new = put_on(&old).ok_or_else(unread)?;
        let was = if is_on(&old) && !had.is_empty() { before(&had).to_owned() } else { ground(&old) };
        for f in [&file, &theme] {
            f.parent().map_or(Ok(()), std::fs::create_dir_all)?;
        }
        write(&theme, &had, &sheet(&was))?;
        write(&file, &old, &new)
    } else {
        write(&file, &old, &take_off(&old, before(&had)).ok_or_else(unread)?)?;
        write(&theme, &had, "")
    }
}

fn home() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Vencord"))
}

/// How things are, or nothing without Discord.
pub fn present() -> Option<State> {
    let app = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Discord");
    app.join("Update.exe").is_file().then(|| home().map(|h| look(&h)))?
}

/// Whether a program with this file name is.
pub(super) fn running(exe: &str) -> bool {
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all, &mut p).is_ok();
        let mut found = false;
        while more && !found {
            let end = p.szExeFile.iter().position(|c| *c == 0).unwrap_or(p.szExeFile.len());
            found = String::from_utf16_lossy(&p.szExeFile[..end]).eq_ignore_ascii_case(exe);
            more = Process32NextW(all, &mut p).is_ok();
        }
        let _ = CloseHandle(all);
        found
    }
}

/// Puts the theme on or takes it off, or says what stands in the way.
pub fn dress(on: bool) -> Option<Wait> {
    let home = home()?;
    if !home.is_dir() {
        return Some(Wait::Vencord);
    }
    if running("Discord.exe") {
        return Some(Wait::Running);
    }
    let e = set(&home, on).err()?;
    crate::log(&format!("the theme of Discord: {e}"));
    Some(Wait::Failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_theme_leaves_vencord_as_it_was() {
        let home = std::env::temp_dir().join(format!("oedess-discord-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        assert_eq!(look(&home), State::Bare);
        std::fs::create_dir_all(home.join("settings")).unwrap();
        let mine = r#"{"enabledThemes":["mine.css"],"windowsMaterial":"mica"}"#;
        std::fs::write(settings(&home), mine).unwrap();
        assert_eq!(look(&home), State::Off);

        set(&home, true).unwrap();
        set(&home, true).unwrap();
        let theme = home.join("themes").join(THEME);
        assert_eq!(look(&home), State::On);
        assert_eq!(std::fs::read_to_string(&theme).unwrap(), sheet("mica"));
        // That of an older version is brought up to date.
        std::fs::write(&theme, "/* before: mica */\nold").unwrap();
        assert_eq!((look(&home), std::fs::read_to_string(&theme).unwrap()), (State::On, sheet("mica")));

        set(&home, false).unwrap();
        assert_eq!((look(&home), theme.exists()), (State::Off, false));
        assert_eq!(std::fs::read_to_string(settings(&home)).unwrap(), mine);

        std::fs::write(settings(&home), "{ half").unwrap();
        assert!(set(&home, true).is_err() && !theme.exists());
        assert_eq!(std::fs::read_to_string(settings(&home)).unwrap(), "{ half");
        let _ = std::fs::remove_dir_all(&home);
    }
}
