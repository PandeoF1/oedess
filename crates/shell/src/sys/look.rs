//! Preferences the user already expressed in Windows: theme, accent, contrast, motion, text size, language.

use oedess_core::calendar::Date;
use oedess_core::color::Color;
use oedess_core::config::City;
use oedess_core::style::System;
use oedess_core::text::Lang;
use windows::Win32::Foundation::{HWND, LPARAM, SYSTEMTIME, WPARAM};
use windows::Win32::Globalization::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
use windows::Win32::System::Time::*;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, HKL};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, w};

use super::{from_wide, wide};
use crate::model::{Calendar, WorldClock};

fn dword(key: PCWSTR, value: PCWSTR) -> Option<u32> {
    let mut v = 0u32;
    let mut size = 4u32;
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key, value, RRF_RT_REG_DWORD, None, Some((&mut v as *mut u32).cast()), Some(&mut size))
            .is_ok()
            .then_some(v)
    }
}

const PERSONALIZE: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");

/// An empty name would mean the invariant locale; null means the user's.
fn locale_name(name: &HSTRING) -> PCWSTR {
    if name.is_empty() { PCWSTR::null() } else { PCWSTR(name.as_ptr()) }
}

pub fn system() -> System {
    let default = System::default();
    let accent = dword(w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor"))
        .map(|c| Color::rgba((c & 0xff) as f32 / 255.0, (c >> 8 & 0xff) as f32 / 255.0, (c >> 16 & 0xff) as f32 / 255.0, 1.0));
    unsafe {
        let mut hc = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
        let _ = SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, Some((&mut hc as *mut HIGHCONTRASTW).cast()), Default::default());
        let mut anim = BOOL(1);
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&mut anim as *mut BOOL).cast()), Default::default());
        System {
            dark: dword(PERSONALIZE, w!("SystemUsesLightTheme")).map_or(default.dark, |v| v == 0),
            accent: accent.unwrap_or(default.accent),
            transparency: dword(PERSONALIZE, w!("EnableTransparency")).is_none_or(|v| v != 0),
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
    let locale = locale_name(&locale);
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

/// Of the day.
pub fn hour() -> u32 {
    unsafe { GetLocalTime() }.wHour as u32
}

pub fn today() -> Date {
    let t = unsafe { GetLocalTime() };
    Date::new(t.wYear as i32, t.wMonth as u32, t.wDay as u32)
}

/// `date` in the user's language, following a Windows date pattern.
fn dated(locale: &str, date: Date, pattern: &str) -> String {
    let t = SYSTEMTIME { wYear: date.year as u16, wMonth: date.month as u16, wDay: date.day as u16, ..Default::default() };
    let locale = HSTRING::from(locale);
    let mut b = [0u16; 96];
    let n = unsafe { GetDateFormatEx(locale_name(&locale), Default::default(), Some(&t), &HSTRING::from(pattern), Some(&mut b), None) };
    String::from_utf16_lossy(&b[..(n - 1).max(0) as usize])
}

/// Hours and minutes here, and minutes since midnight of universal time.
pub fn time() -> ((u32, u32), u32) {
    let (t, u) = unsafe { (GetLocalTime(), GetSystemTime()) };
    ((t.wHour as u32, t.wMinute as u32), u.wHour as u32 * 60 + u.wMinute as u32)
}

pub type Zone = (City, DYNAMIC_TIME_ZONE_INFORMATION);

/// The rules of the time zones of these places, as Windows knows them.
pub fn zones(cities: &[City]) -> Vec<Zone> {
    let mut all = Vec::new();
    let mut z = DYNAMIC_TIME_ZONE_INFORMATION::default();
    while !cities.is_empty() && unsafe { EnumDynamicTimeZoneInformation(all.len() as u32, &mut z) } == 0 {
        all.push(z);
    }
    let of = |c: &City| all.iter().find(|z| from_wide(&z.TimeZoneKeyName) == c.zone()).map(|z| (*c, *z));
    cities.iter().filter_map(of).collect()
}

pub fn world(zones: &[Zone], lang: Lang) -> Vec<WorldClock> {
    let minutes = |t: &SYSTEMTIME| {
        let day = Date::new(t.wYear as i32, t.wMonth as u32, t.wDay as u32).number();
        (day, day * 1440 + t.wHour as i64 * 60 + t.wMinute as i64)
    };
    let (here, utc) = unsafe { (GetLocalTime(), GetSystemTime()) };
    let here = minutes(&here);
    let of = |(c, z): &Zone| {
        let mut t = SYSTEMTIME::default();
        unsafe { SystemTimeToTzSpecificLocalTimeEx(Some(z), &utc, &mut t) }.ok()?;
        let there = minutes(&t);
        let day = (there.0 - here.0) as i32;
        Some(WorldClock { name: c.name(lang), minutes: (there.1 % 1440) as u32, day, ahead: (there.1 - here.1) as i32 })
    };
    zones.iter().filter_map(of).collect()
}

/// The page of the calendar `months` away from today. `lang` is the configured language.
pub fn calendar(lang: &str, months: i32, picked: Option<Date>) -> Calendar {
    let locale = if lang == "auto" { "" } else { lang };
    let today = today();
    let shown = if months == 0 { today } else { today.month_off(months) };
    let name = HSTRING::from(locale);
    let mut first = 0u32;
    unsafe {
        // Asked as a number: two UTF-16 units receive the 32 bits.
        let raw = std::slice::from_raw_parts_mut((&mut first as *mut u32).cast::<u16>(), 2);
        GetLocaleInfoEx(locale_name(&name), LOCALE_IFIRSTDAYOFWEEK | LOCALE_RETURN_NUMBER, Some(raw));
    }
    let days = Date::page(shown, first).take(7).map(|d| dated(locale, d, "ddd").trim_end_matches('.').to_owned()).collect();
    let picked = picked.unwrap_or(today);
    Calendar {
        today,
        shown,
        first,
        long: dated(locale, today, "dddd d MMMM"),
        title: dated(locale, shown, "MMMM yyyy"),
        days,
        picked,
        picked_long: dated(locale, picked, "dddd d MMMM"),
        busy: Vec::new(),
        list: Vec::new(),
    }
}

/// Two letters for the keyboard layout used by `hwnd`; empty when the user only has one.
pub fn input_language(hwnd: isize) -> String {
    unsafe {
        if GetKeyboardLayoutList(None) < 2 {
            return String::new();
        }
        let mut b = [0u16; 16];
        GetLocaleInfoW(layout_of(hwnd) as u32 & 0xffff, LOCALE_SISO639LANGNAME, Some(&mut b));
        from_wide(&b).to_uppercase()
    }
}

fn layout_of(hwnd: isize) -> isize {
    unsafe {
        // Store applications draw their window in one process and listen to the keyboard in another.
        let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        let focus = GetForegroundWindow() == HWND(hwnd as _) && GetGUIThreadInfo(0, &mut g).is_ok() && !g.hwndFocus.is_invalid();
        let h = if focus { g.hwndFocus } else { HWND(hwnd as _) };
        GetKeyboardLayout(GetWindowThreadProcessId(h, None)).0 as isize
    }
}

/// Every keyboard layout the user has installed: handle, name, and whether `hwnd` is using it.
pub fn layouts(hwnd: isize) -> Vec<(isize, String, bool)> {
    let mut all = [HKL::default(); 16];
    let n = unsafe { GetKeyboardLayoutList(Some(&mut all)) }.max(0) as usize;
    let current = layout_of(hwnd);
    all[..n]
        .iter()
        .map(|h| {
            let h = h.0 as isize;
            let mut b = [0u16; 96];
            unsafe { GetLocaleInfoW(h as u32 & 0xffff, LOCALE_SLOCALIZEDDISPLAYNAME, Some(&mut b)) };
            let mut name = from_wide(&b);
            name = name.chars().next().map(|c| c.to_uppercase().chain(name.chars().skip(1)).collect()).unwrap_or_default();
            (h, name, h == current)
        })
        .collect()
}

pub fn set_layout(hwnd: isize, layout: isize) {
    let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), LPARAM(layout)) };
}

/// Switches Windows and its applications between the light and the dark theme.
pub fn set_dark(on: bool) {
    let light = !on as u32;
    unsafe {
        for name in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, PERSONALIZE, name, REG_DWORD.0, Some((&light as *const u32).cast()), 4);
        }
        let what = w!("ImmersiveColorSet");
        let _ = SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(what.0 as isize));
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
    fn the_calendar_speaks_the_language() {
        let c = super::calendar("fr-FR", 0, None);
        assert_eq!((c.days.len(), c.shown), (7, c.today));
        assert!(c.title.contains(&c.today.year.to_string()), "{}", c.title);
        let next = super::calendar("en-US", 1, None);
        assert_eq!((next.shown.day, next.shown), (1, c.today.month_off(1)));
    }

    #[test]
    fn ticks_land_on_the_next_change() {
        assert!((1..=60_000).contains(&super::next_tick("HH:mm")));
        assert!((1..=1000).contains(&super::next_tick("HH:mm:ss")));
    }
}
