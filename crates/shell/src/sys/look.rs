//! Preferences the user already expressed in Windows: theme, accent, contrast, motion, text size, language.

use oedess_core::color::Color;
use oedess_core::style::System;
use windows::Win32::Globalization::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, w};

use super::{from_wide, wide};

fn dword(key: PCWSTR, value: PCWSTR) -> Option<u32> {
    let mut v = 0u32;
    let mut size = 4u32;
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key, value, RRF_RT_REG_DWORD, None, Some((&mut v as *mut u32).cast()), Some(&mut size))
            .is_ok()
            .then_some(v)
    }
}

pub fn system() -> System {
    let personalize = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let default = System::default();
    let accent = dword(w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor"))
        .map(|c| Color::rgba((c & 0xff) as f32 / 255.0, (c >> 8 & 0xff) as f32 / 255.0, (c >> 16 & 0xff) as f32 / 255.0, 1.0));
    unsafe {
        let mut hc = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
        let _ = SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, Some((&mut hc as *mut HIGHCONTRASTW).cast()), Default::default());
        let mut anim = BOOL(1);
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&mut anim as *mut BOOL).cast()), Default::default());
        System {
            dark: dword(personalize, w!("SystemUsesLightTheme")).map_or(default.dark, |v| v == 0),
            accent: accent.unwrap_or(default.accent),
            transparency: dword(personalize, w!("EnableTransparency")).is_none_or(|v| v != 0),
            high_contrast: hc.dwFlags.contains(HCF_HIGHCONTRASTON),
            animations: anim.as_bool(),
        }
    }
}

/// "Text size" from the accessibility settings, 1.0..=2.25. Capped where our rows would start to clip.
pub fn text_scale() -> f32 {
    dword(w!("Software\\Microsoft\\Accessibility"), w!("TextScaleFactor")).map_or(1.0, |v| (v as f32 / 100.0).clamp(1.0, 1.25))
}

pub fn language() -> String {
    let mut n = 0;
    let mut b = [0u16; 128];
    let mut len = b.len() as u32;
    unsafe {
        let _ = GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, Some(windows::core::PWSTR(b.as_mut_ptr())), &mut len);
    }
    from_wide(&b)
}

/// Date and time in the user's own patterns and language.
pub fn clock(date: &str, time: &str, lang: &str) -> (String, String) {
    let locale: HSTRING = if lang == "auto" { HSTRING::new() } else { lang.into() };
    // An empty name would mean the invariant locale; null means the user's.
    let locale = if locale.is_empty() { PCWSTR::null() } else { PCWSTR(locale.as_ptr()) };
    let mut b = [0u16; 96];
    unsafe {
        let now = GetLocalTime();
        let mut run = |pattern: &str, is_date: bool| {
            if pattern.is_empty() {
                return String::new();
            }
            let p = wide(pattern);
            let n = if is_date {
                GetDateFormatEx(locale, Default::default(), Some(&now), &p, Some(&mut b), None)
            } else {
                GetTimeFormatEx(locale, Default::default(), Some(&now), &p, Some(&mut b))
            };
            String::from_utf16_lossy(&b[..(n - 1).max(0) as usize])
        };
        (run(date, true), run(time, false))
    }
}

/// Milliseconds until the displayed time changes.
pub fn next_tick(time: &str) -> u64 {
    let t = unsafe { GetLocalTime() };
    let into = t.wSecond as u64 * 1000 + t.wMilliseconds as u64;
    if time.contains('s') { 1000 - t.wMilliseconds as u64 } else { 60_000 - into.min(59_999) }
}

/// Two letters for the keyboard layout used by `hwnd`; empty when the user only has one.
pub fn input_language(hwnd: isize) -> String {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayoutList;
    unsafe {
        if GetKeyboardLayoutList(None) < 2 {
            return String::new();
        }
        let thread = GetWindowThreadProcessId(windows::Win32::Foundation::HWND(hwnd as _), None);
        let lang = GetKeyboardLayout(thread).0 as usize as u32 & 0xffff;
        let mut b = [0u16; 16];
        GetLocaleInfoW(lang, LOCALE_SISO639LANGNAME, Some(&mut b));
        from_wide(&b).to_uppercase()
    }
}

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

pub fn autostart() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, w!("oedess"), RRF_RT_REG_SZ, None, None, None).is_ok() }
}

pub fn set_autostart(on: bool) {
    unsafe {
        if !on {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("oedess"));
        } else if let Ok(exe) = std::env::current_exe() {
            let v = wide(format!("\"{}\"", exe.display()));
            let bytes = (v.len() as u32 + 1) * 2;
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("oedess"), REG_SZ.0, Some(v.as_ptr().cast()), bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_clock_follows_the_pattern() {
        let (d, t) = super::clock("yyyy", "HH:mm", "auto");
        assert!(d.len() == 4 && d.starts_with("20"), "{d}");
        assert!(t.len() == 5 && t.as_bytes()[2] == b':', "{t}");
        assert_eq!(super::clock("", "HH", "fr").0, "");
    }

    #[test]
    fn ticks_land_on_the_next_change() {
        assert!((1..=60_000).contains(&super::next_tick("HH:mm")));
        assert!((1..=1000).contains(&super::next_tick("HH:mm:ss")));
    }
}
