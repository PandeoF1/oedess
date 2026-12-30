//! A thread for what Windows takes its time to answer: radios, screen brightness, what is playing, networks in range.
//!
//! It exists only while a panel that shows these things is open.

use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use windows::Devices::Radios::{Radio, RadioKind as Kind, RadioState};
use windows::Media::Control::*;
use windows::Networking::Connectivity::NetworkInformation;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::Result;

use super::brightness::Screen;
use super::wlan::{Listing, Wlan};
use super::{bluetooth, net, quiet};
use crate::model::{Connection, Control, Device, Media, MediaOp, RadioKind};

pub enum Ask {
    Radio(RadioKind, bool),
    Brightness(f32),
    Media(MediaOp),
    Connect(String),
    Link(Device, bool),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Topic {
    /// The control center, for this monitor.
    Control(isize),
    Network,
    Bluetooth,
}

pub enum Answer {
    Control(Control),
    Connection(Connection),
    /// Whether Bluetooth is on, and what is paired.
    Devices(Option<bool>, Vec<Device>),
}

/// What was true last time, for a panel to open with: a monitor may take half a second to say how bright it is.
static LAST: Mutex<(Control, Vec<Known>)> =
    Mutex::new((Control { wifi: None, bluetooth: None, brightness: None, media: None, focus: None }, Vec::new()));

/// A monitor, and how bright it is.
type Known = (isize, Option<f32>);

/// Asks once, ahead of time.
pub fn warm(monitors: Vec<isize>) {
    std::thread::spawn(move || {
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        let mut state = Control::default();
        switches(&radios(), &mut state);
        state.focus = quiet::state();
        LAST.lock().unwrap().0 = state;
        for m in monitors {
            remember(m, Screen::open(m).map(|s| s.1));
        }
        if com {
            unsafe { CoUninitialize() };
        }
    });
}

pub fn last(monitor: isize) -> Control {
    let l = LAST.lock().unwrap();
    Control { brightness: l.1.iter().find(|m| m.0 == monitor).and_then(|m| m.1), ..l.0.clone() }
}

fn remember(monitor: isize, brightness: Option<f32>) {
    let l = &mut LAST.lock().unwrap().1;
    l.retain(|m| m.0 != monitor);
    l.push((monitor, brightness));
}

fn switches(radios: &[(RadioKind, Radio)], s: &mut Control) {
    let on = |k| radios.iter().find(|r| r.0 == k).and_then(|r| Some(r.1.State().ok()? == RadioState::On));
    (s.wifi, s.bluetooth) = (on(RadioKind::Wifi), on(RadioKind::Bluetooth));
}

pub struct Helper {
    ask: Sender<Ask>,
    pub answers: Receiver<Answer>,
}

impl Helper {
    /// `message` is posted to `window` when an answer is waiting. The thread ends with this value.
    pub fn start(topic: Topic, window: HWND, message: u32) -> Self {
        let (ask, asked) = channel();
        let (answer, answers) = channel();
        let window = window.0 as isize;
        let send = move |a: Answer| {
            let ok = answer.send(a).is_ok();
            let _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)) };
            ok
        };
        std::thread::spawn(move || {
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
            match topic {
                Topic::Control(monitor) => control(monitor, &asked, send),
                Topic::Network => network(&asked, send),
                Topic::Bluetooth => devices(&asked, send),
            }
            if com {
                unsafe { CoUninitialize() };
            }
        });
        Self { ask, answers }
    }

    pub fn ask(&self, a: Ask) {
        let _ = self.ask.send(a);
    }
}

/// Everything asked since the last look, or `None` once nobody cares any more. A slider asks a hundred times a second:
/// only its last position counts.
fn requests(asked: &Receiver<Ask>, wait: Duration) -> Option<Vec<Ask>> {
    let first = match asked.recv_timeout(wait) {
        Ok(a) => a,
        Err(RecvTimeoutError::Timeout) => return Some(Vec::new()),
        Err(RecvTimeoutError::Disconnected) => return None,
    };
    let mut all = vec![first];
    for a in asked.try_iter() {
        if matches!((&a, all.last()), (Ask::Brightness(_), Some(Ask::Brightness(_)))) {
            all.pop();
        }
        all.push(a);
    }
    Some(all)
}

fn radios() -> Vec<(RadioKind, Radio)> {
    let list = Radio::GetRadiosAsync().and_then(|o| o.join());
    list.map(|l| {
        l.into_iter()
            .filter_map(|r| {
                let kind = match r.Kind().ok()? {
                    Kind::WiFi => RadioKind::Wifi,
                    Kind::Bluetooth => RadioKind::Bluetooth,
                    _ => return None,
                };
                Some((kind, r))
            })
            .collect()
    })
    .unwrap_or_default()
}

fn turn(radios: &[(RadioKind, Radio)], kind: RadioKind, on: bool) {
    if let Some((_, r)) = radios.iter().find(|r| r.0 == kind) {
        let _ = Radio::RequestAccessAsync().and_then(|o| o.join());
        let _ = r.SetStateAsync(if on { RadioState::On } else { RadioState::Off }).and_then(|o| o.join());
    }
}

/// How long a device may take to come.
const PATIENCE: Duration = Duration::from_secs(12);

fn devices(asked: &Receiver<Ask>, send: impl Fn(Answer) -> bool) {
    let radios = radios();
    // What was asked of whom, and until when it is worth waiting.
    let mut waits: Vec<(String, bool, Instant)> = Vec::new();
    loop {
        let mut list = bluetooth::list();
        waits.retain(|w| w.2 > Instant::now() && list.iter().any(|d| d.id == w.0 && d.on != w.1));
        list.iter_mut().for_each(|d| d.waits = waits.iter().any(|w| w.0 == d.id));
        let on = radios.iter().find(|r| r.0 == RadioKind::Bluetooth).and_then(|r| Some(r.1.State().ok()? == RadioState::On));
        if !send(Answer::Devices(on, list)) {
            return;
        }
        let Some(all) = requests(asked, Duration::from_millis(if waits.is_empty() { 1500 } else { 500 })) else { return };
        for a in all {
            match a {
                Ask::Radio(kind, on) => turn(&radios, kind, on),
                Ask::Link(d, on) if bluetooth::link(&d, on) => {
                    waits.retain(|w| w.0 != d.id);
                    waits.push((d.id, on, Instant::now() + PATIENCE));
                }
                _ => {}
            }
        }
    }
}

fn control(monitor: isize, asked: &Receiver<Ask>, send: impl Fn(Answer) -> bool) {
    let mut state = last(monitor);
    let radios = radios();
    switches(&radios, &mut state);
    let sessions = GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|o| o.join()).ok();
    state.media = sessions.as_ref().and_then(|s| media(s).ok());
    state.focus = quiet::state();
    // What is ready goes out first: a monitor may take half a second to say how bright it is.
    let mut sent = state.clone();
    if !send(Answer::Control(state.clone())) {
        return;
    }
    let screen = Screen::open(monitor);
    state.brightness = screen.as_ref().map(|s| s.1);
    loop {
        LAST.lock().unwrap().0 = state.clone();
        remember(monitor, state.brightness);
        if state != sent {
            sent = state.clone();
            if !send(Answer::Control(state.clone())) {
                return;
            }
        }
        let Some(all) = requests(asked, Duration::from_millis(1000)) else { return };
        for a in all {
            match a {
                Ask::Radio(kind, on) => turn(&radios, kind, on),
                Ask::Brightness(v) => {
                    if let Some((s, _)) = &screen {
                        s.set(v);
                        state.brightness = Some(v);
                    }
                }
                Ask::Media(op) => {
                    if let Some(s) = sessions.as_ref().and_then(|s| s.GetCurrentSession().ok()) {
                        let _ = match op {
                            MediaOp::Previous => s.TrySkipPreviousAsync(),
                            MediaOp::Toggle => s.TryTogglePlayPauseAsync(),
                            MediaOp::Next => s.TrySkipNextAsync(),
                        }
                        .and_then(|o| o.join());
                        // The player needs a moment before it admits that anything changed.
                        std::thread::sleep(Duration::from_millis(120));
                    }
                }
                Ask::Connect(_) | Ask::Link(..) => {}
            }
        }
        switches(&radios, &mut state);
        state.media = sessions.as_ref().and_then(|s| media(s).ok());
        state.focus = quiet::state();
    }
}

fn media(m: &GlobalSystemMediaTransportControlsSessionManager) -> Result<Media> {
    let s = m.GetCurrentSession()?;
    let p = s.TryGetMediaPropertiesAsync()?.join()?;
    let playing = s.GetPlaybackInfo()?.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    Ok(Media { title: p.Title()?.to_string(), artist: p.Artist()?.to_string(), playing })
}

/// Name of the network the computer is on, and its signal in bars, 0..=5.
pub fn profile() -> Option<(String, Option<u8>)> {
    let p = NetworkInformation::GetInternetConnectionProfile().ok()?;
    let bars = p.GetSignalBars().and_then(|b| b.Value()).ok();
    Some((p.ProfileName().ok()?.to_string(), bars))
}

fn network(asked: &Receiver<Ask>, send: impl Fn(Answer) -> bool) {
    let mut before: Option<(u64, u64, Instant)> = None;
    let mut c = Connection::default();
    let wlan = Wlan::open();
    c.wireless = wlan.is_some();
    if let Some(w) = &wlan {
        w.scan();
    }
    for round in 0u32.. {
        c.name = profile().map(|p| p.0).unwrap_or_default();
        match net::details() {
            Some(d) => {
                let now = Instant::now();
                if let Some((down, up, at)) = before {
                    let t = (now - at).as_secs_f64().max(0.05);
                    c.down = d.received.saturating_sub(down) as f64 / t;
                    c.up = d.sent.saturating_sub(up) as f64 / t;
                }
                before = Some((d.received, d.sent, now));
                (c.adapter, c.address) = (d.adapter, d.address);
            }
            None => {
                (c.adapter, c.address, c.down, c.up) = Default::default();
                before = None;
            }
        }
        // The list moves slowly, and asking for it is not free.
        if let Some(w) = wlan.as_ref().filter(|_| round % 3 == 0) {
            if round % 15 == 14 {
                w.scan();
            }
            match w.list() {
                Listing::Networks(n) => (c.networks, c.denied) = (n, false),
                Listing::Denied => (c.networks, c.denied) = (Vec::new(), true),
            }
        }
        if !send(Answer::Connection(c.clone())) {
            return;
        }
        // The second look comes early: a rate needs two.
        let wait = Duration::from_millis(if round == 0 { 400 } else { 1000 });
        let until = Instant::now() + wait;
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            let Some(all) = requests(asked, left) else { return };
            for a in all {
                if let (Ask::Connect(name), Some(w)) = (a, &wlan) {
                    w.connect(&name);
                }
            }
        }
    }
}
