//! The weather, from open-meteo.com: free, without an account. Nothing is asked before a city has been chosen, and nothing is
//! sent but its name, then its coordinates.

use std::sync::mpsc::{Receiver, channel};

use oedess_core::json::Json;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use super::http;

pub struct Forecast {
    pub city: String,
    pub now: f32,
    pub code: u8,
    pub daylight: bool,
    pub high: f32,
    pub low: f32,
    /// Hour, code, daylight, temperature.
    pub hours: Vec<(u32, u8, bool, f32)>,
    /// Sunrise and sunset, in minutes.
    pub sun: Vec<(u32, u32)>,
    /// Seconds ahead of universal time.
    pub offset: i32,
}

/// The time in `2026-12-27T08:44`, in minutes since midnight.
fn minutes(iso: &str) -> Option<u32> {
    let (h, m) = iso.split_once('T')?.1.split_once(':')?;
    Some(h.parse::<u32>().ok()? * 60 + m.get(..2)?.parse::<u32>().ok()?)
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

/// These answers fit in two kilobytes.
fn get(url: &str) -> Option<String> {
    http::get(url, 1 << 18)
}

fn forecast(city: &str, language: &str) -> Option<Forecast> {
    let name: String = city.trim().bytes().map(|b| format!("%{b:02X}")).collect();
    let found = get(&format!("https://geocoding-api.open-meteo.com/v1/search?name={name}&count=1&language={language}&format=json"))?;
    let place = Json::parse(&found)?.get("results")?.at(0)?.clone();
    let number = |j: &Json, k: &str| j.get(k).and_then(Json::number);
    let (lat, lon) = (number(&place, "latitude")?, number(&place, "longitude")?);
    let path = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat:.2}&longitude={lon:.2}&current=temperature_2m,weather_code,is_day\
         &hourly=temperature_2m,weather_code,is_day&forecast_hours=7\
         &daily=temperature_2m_max,temperature_2m_min,sunrise,sunset&timezone=auto&forecast_days=2"
    );
    let j = Json::parse(&get(&path)?)?;
    let (now, daily) = (j.get("current")?, j.get("daily")?);
    let hourly = j.get("hourly")?;
    // The first one has begun: its weather is already the large one.
    let hours = (1..7).filter_map(|i| {
        let v = |k: &str| hourly.get(k)?.at(i)?.number();
        let hour = minutes(hourly.get("time")?.at(i)?.text()?)? / 60;
        Some((hour, v("weather_code")? as u8, v("is_day") != Some(0.0), v("temperature_2m")? as f32))
    });
    let sun = (0..2).filter_map(|i| {
        let at = |k: &str| minutes(daily.get(k)?.at(i)?.text()?);
        Some((at("sunrise")?, at("sunset")?))
    });
    let today = |k: &str| daily.get(k)?.at(0)?.number().map(|v| v as f32);
    Some(Forecast {
        city: place.get("name")?.text()?.to_owned(),
        now: number(now, "temperature_2m")? as f32,
        code: number(now, "weather_code")? as u8,
        daylight: number(now, "is_day") != Some(0.0),
        high: today("temperature_2m_max")?,
        low: today("temperature_2m_min")?,
        hours: hours.collect(),
        sun: sun.collect(),
        offset: number(&j, "utc_offset_seconds").unwrap_or(0.0) as i32,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn times_are_read() {
        assert_eq!(super::minutes("2026-12-27T08:44"), Some(524));
        assert_eq!(super::minutes("2026-12-27"), None);
    }
}
