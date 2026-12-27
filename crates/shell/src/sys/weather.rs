//! The weather, from open-meteo.com: free, without an account. Nothing is asked before a city has been chosen, and nothing is
//! sent but its name, then its coordinates.

use std::sync::mpsc::{Receiver, channel};

use oedess_core::calendar::Date;
use oedess_core::json::Json;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{PCWSTR, w};

use super::wide;

pub struct Forecast {
    pub city: String,
    pub now: f32,
    pub code: u8,
    pub daylight: bool,
    /// Day, code, highest and lowest.
    pub days: Vec<(Date, u8, f32, f32)>,
}

/// Asks away from the interface; `message` is posted to `window` when the answer, or the lack of one, is ready.
pub fn ask(city: String, language: &'static str, window: HWND, message: u32) -> Receiver<Option<Forecast>> {
    let (tx, rx) = channel();
    let window = window.0 as isize;
    std::thread::spawn(move || {
        let _ = tx.send(forecast(&city, language));
        let _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)) };
    });
    rx
}

fn forecast(city: &str, language: &str) -> Option<Forecast> {
    let name: String = city.trim().bytes().map(|b| format!("%{b:02X}")).collect();
    let found = get(w!("geocoding-api.open-meteo.com"), &format!("/v1/search?name={name}&count=1&language={language}&format=json"))?;
    let place = Json::parse(&found)?.get("results")?.at(0)?.clone();
    let number = |j: &Json, k: &str| j.get(k).and_then(Json::number);
    let (lat, lon) = (number(&place, "latitude")?, number(&place, "longitude")?);
    let path = format!(
        "/v1/forecast?latitude={lat:.2}&longitude={lon:.2}&current=temperature_2m,weather_code,is_day\
         &daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=5"
    );
    let j = Json::parse(&get(w!("api.open-meteo.com"), &path)?)?;
    let (now, daily) = (j.get("current")?, j.get("daily")?);
    let days = (0..5).filter_map(|i| {
        let v = |k: &str| daily.get(k)?.at(i)?.number();
        let mut d = daily.get("time")?.at(i)?.text()?.split('-');
        let date = Date::new(d.next()?.parse().ok()?, d.next()?.parse().ok()?, d.next()?.parse().ok()?);
        Some((date, v("weather_code")? as u8, v("temperature_2m_max")? as f32, v("temperature_2m_min")? as f32))
    });
    Some(Forecast {
        city: place.get("name")?.text()?.to_owned(),
        now: number(now, "temperature_2m")? as f32,
        code: number(now, "weather_code")? as u8,
        daylight: number(now, "is_day") != Some(0.0),
        days: days.collect(),
    })
}

/// Closed when it goes out of scope.
struct Handle(*mut core::ffi::c_void);

impl Handle {
    fn new(h: *mut core::ffi::c_void) -> Option<Self> {
        (!h.is_null()).then_some(Self(h))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn get(host: PCWSTR, path: &str) -> Option<String> {
    unsafe {
        let s = Handle::new(WinHttpOpen(w!("oedess"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        let _ = WinHttpSetTimeouts(s.0, 5000, 5000, 8000, 8000);
        let c = Handle::new(WinHttpConnect(s.0, host, INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let r = Handle::new(WinHttpOpenRequest(
            c.0,
            w!("GET"),
            &wide(path),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        WinHttpSendRequest(r.0, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).ok()?;
        let mut all = Vec::new();
        loop {
            let mut part = [0u8; 4096];
            let mut n = 0;
            WinHttpReadData(r.0, part.as_mut_ptr().cast(), part.len() as u32, &mut n).ok()?;
            if n == 0 {
                break;
            }
            all.extend_from_slice(&part[..n as usize]);
            // These answers fit in two kilobytes.
            if all.len() > 1 << 18 {
                return None;
            }
        }
        String::from_utf8(all).ok()
    }
}
