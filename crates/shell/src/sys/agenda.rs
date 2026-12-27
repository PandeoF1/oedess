//! The calendar of the user, read from the private address that Google, Outlook or iCloud give for it.

use std::sync::mpsc::{Receiver, channel};

use oedess_core::calendar::Date;
use oedess_core::ics::{self, Event, Moment};
use windows::Win32::Foundation::{HWND, LPARAM, SYSTEMTIME, WPARAM};
use windows::Win32::System::Time::SystemTimeToTzSpecificLocalTimeEx;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use super::http;

/// Asks away from the interface; `message` is posted to `window` once there is something, or nothing, to receive.
pub fn ask(url: String, today: Date, window: HWND, message: u32) -> Receiver<Option<Vec<Event>>> {
    let (tx, rx) = channel();
    let window = window.0 as isize;
    std::thread::spawn(move || {
        let url = url.trim().replacen("webcal://", "https://", 1);
        // Ten years of appointments weigh a few megabytes.
        let text = http::get(&url, 24 << 20).filter(|t| t.contains("BEGIN:VCALENDAR"));
        let since = Date::from_number(today.number() - 62);
        let events = text.map(|t| {
            let mut e = ics::parse(&t, local);
            e.retain(|e| e.alive(since));
            e.shrink_to_fit();
            e
        });
        let _ = tx.send(events);
        let _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)) };
    });
    rx
}

/// Universal time, as the clock here showed it that day.
pub fn local((d, m): Moment) -> Moment {
    let (hour, minute) = (m as u16 / 60, m as u16 % 60);
    let utc =
        SYSTEMTIME { wYear: d.year as u16, wMonth: d.month as u16, wDay: d.day as u16, wHour: hour, wMinute: minute, ..Default::default() };
    let mut t = SYSTEMTIME::default();
    match unsafe { SystemTimeToTzSpecificLocalTimeEx(None, &utc, &mut t) } {
        Ok(()) => (Date::new(t.wYear as i32, t.wMonth as u32, t.wDay as u32), t.wHour as u32 * 60 + t.wMinute as u32),
        Err(_) => (d, m),
    }
}
