//! Puts the glass theme of `extras/firefox` into the profiles of Firefox, and takes it out. Firefox itself is left alone: it
//! reads all this when it starts.

use std::io::{ErrorKind, Result};
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{SendNotifyMessageW, WM_NCACTIVATE};

pub use oedess_core::firefox::State;
use oedess_core::firefox::{linked, place, profiles, put_on, settled, state, take_off, unlinked};

/// In a folder of ours. The first is only read by the two others, which the sheets of the user load.
const SHEETS: [(&str, &str); 3] = [
    ("glass.css", include_str!("../../../../extras/firefox/chrome/glass.css")),
    ("userChrome.css", include_str!("../../../../extras/firefox/chrome/userChrome.css")),
    ("userContent.css", include_str!("../../../../extras/firefox/chrome/userContent.css")),
];

fn home() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Mozilla").join("Firefox"))
}

/// The profile of each copy of Firefox there is: the usual one, Nightly...
fn all(root: &Path) -> Vec<PathBuf> {
    let ini = std::fs::read_to_string(root.join("profiles.ini")).unwrap_or_default();
    let places = profiles(&ini).into_iter().map(|p| PathBuf::from(place(&root.to_string_lossy(), &p)));
    places.filter(|p| p.is_dir()).collect()
}

/// A file that is not there is an empty one. One that cannot be read is not: it would be written over.
pub(super) fn read(file: &Path) -> Result<String> {
    match std::fs::read_to_string(file) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(String::new()),
        r => r,
    }
}

/// Never half of it, and no file for nothing.
pub(super) fn write(file: &Path, old: &str, new: &str) -> Result<()> {
    if new == old {
        return Ok(());
    }
    if new.trim().is_empty() {
        return std::fs::remove_file(file);
    }
    let fresh = file.with_extension("oedess-new");
    std::fs::write(&fresh, new).and_then(|()| std::fs::rename(&fresh, file)).inspect_err(|_| drop(std::fs::remove_file(&fresh)))
}

fn change(file: &Path, how: impl FnOnce(&str) -> String) -> Result<()> {
    let old = read(file)?;
    write(file, &old, &how(&old))
}

/// What Firefox remembers. It writes this itself, and never while we look.
fn remembered(profile: &Path) -> String {
    std::fs::read(profile.join("prefs.js")).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}

fn sheets(profile: &Path) -> Result<()> {
    let chrome = profile.join("chrome");
    std::fs::create_dir_all(chrome.join("oedess"))?;
    for (name, css) in SHEETS {
        change(&chrome.join("oedess").join(name), |_| css.to_owned())?;
    }
    SHEETS[1..].iter().try_for_each(|(name, _)| change(&chrome.join(name), |s| linked(s, name)))
}

fn put(profile: &Path) -> Result<()> {
    sheets(profile)?;
    change(&profile.join("user.js"), |s| put_on(s, &remembered(profile)))
}

fn take(profile: &Path) -> Result<()> {
    change(&profile.join("user.js"), take_off)?;
    let chrome = profile.join("chrome");
    for (name, _) in &SHEETS[1..] {
        change(&chrome.join(name), |s| unlinked(s, name))?;
    }
    for (name, _) in SHEETS {
        change(&chrome.join("oedess").join(name), |_| String::new())?;
    }
    // Only if they are empty.
    let _ = std::fs::remove_dir(chrome.join("oedess"));
    let _ = std::fs::remove_dir(chrome);
    Ok(())
}

/// How things are, or nothing without Firefox. Finishes what was waiting for Firefox to start, and brings the theme up to date.
fn look(root: &Path) -> Option<State> {
    let states = all(root).into_iter().map(|p| {
        let file = p.join("user.js");
        let user = read(&file).unwrap_or_default();
        match state(&user) {
            State::On => {
                if let Err(e) = sheets(&p) {
                    crate::log(&format!("the theme of Firefox: {e}"));
                }
                State::On
            }
            State::Leaving => match settled(&user, &remembered(&p)) {
                Some(s) if write(&file, &user, &s).is_ok() => State::Off,
                _ => State::Leaving,
            },
            s => s,
        }
    });
    states.max_by_key(|s| match s {
        State::Off => 0,
        State::Leaving => 1,
        State::On => 2,
    })
}

/// Windows only blurs what is behind the window in front. This one is to look as if it were: the keyboard stays where it is.
pub fn keep_clear(window: isize) {
    let _ = unsafe { SendNotifyMessageW(HWND(window as _), WM_NCACTIVATE, WPARAM(1), LPARAM(0)) };
}

pub fn present() -> Option<State> {
    look(&home()?)
}

fn set(root: &Path, on: bool) -> Result<()> {
    all(root).iter().try_for_each(|p| if on { put(p) } else { take(p) })
}

pub fn dress(on: bool) -> Result<()> {
    home().map_or(Ok(()), |h| set(&h, on))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_theme_leaves_a_profile_as_it_was() {
        let root = std::env::temp_dir().join(format!("oedess-firefox-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let [new, old] = ["Profiles\\new", "Profiles\\old"].map(|p| root.join(p));
        std::fs::create_dir_all(&new).unwrap();
        assert_eq!(look(&root), None);
        let ini = "[Install1]\nDefault=Profiles/new\n[Install2]\nDefault=Profiles/old\n[Install3]\nDefault=Profiles/gone\n";
        std::fs::write(root.join("profiles.ini"), ini).unwrap();
        // One where the user has things of their own.
        std::fs::create_dir_all(old.join("chrome\\mine")).unwrap();
        let (js, css) = ("user_pref(\"a\", 1);\r\n", "#nav-bar { color: red }\r\n");
        std::fs::write(old.join("user.js"), js).unwrap();
        std::fs::write(old.join("chrome\\userChrome.css"), css).unwrap();
        let text = |p: &Path, f: &str| std::fs::read_to_string(p.join(f)).unwrap();

        assert_eq!(look(&root), Some(State::Off));
        set(&root, true).unwrap();
        set(&root, true).unwrap();
        assert_eq!(look(&root), Some(State::On));
        assert!(text(&old, "chrome\\userChrome.css").ends_with(css) && text(&old, "user.js").starts_with(js));
        assert_eq!(text(&new, "chrome\\oedess\\glass.css"), SHEETS[0].1);

        set(&root, false).unwrap();
        // Firefox has copied our settings, and has not started since.
        std::fs::write(new.join("prefs.js"), "user_pref(\"widget.windows.mica\", true);\n").unwrap();
        assert_eq!(look(&root), Some(State::Leaving));
        std::fs::write(new.join("prefs.js"), "").unwrap();
        assert_eq!(look(&root), Some(State::Off));
        assert_eq!((text(&old, "user.js"), text(&old, "chrome\\userChrome.css")), (js.to_owned(), css.to_owned()));
        assert!(old.join("chrome\\mine").is_dir() && !old.join("chrome\\oedess").exists());
        assert_eq!(std::fs::read_dir(&new).unwrap().count(), 1);

        // A file that is not text is not written over.
        std::fs::write(new.join("user.js"), [0xff, 0xfe, 0]).unwrap();
        assert!(set(&root, true).is_err());
        assert_eq!(std::fs::read(new.join("user.js")).unwrap(), [0xff, 0xfe, 0]);
        let _ = std::fs::remove_dir_all(&root);
    }
}
