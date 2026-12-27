//! What is playing, whoever plays it. Windows collects it from every player, Spotify and browsers included: no account needed.
//!
//! The thread sleeps until the player announces something.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::Result;

use crate::gfx::icons::SIDE;
use crate::gfx::image;
use crate::model::MediaOp;

pub enum Note {
    Changed,
    Do(MediaOp),
    /// 0..=1 of the length.
    Seek(f32),
}

#[derive(Clone, Default, PartialEq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    /// The player, as the shell knows it.
    pub source: String,
    pub playing: bool,
    /// Seconds.
    pub position: f32,
    pub length: f32,
}

/// The track, and its cover when it is not the same one as before.
pub type News = Option<(Track, Option<Option<Vec<u8>>>)>;

pub struct Player {
    tx: Sender<Note>,
    pub news: Receiver<News>,
}

impl Player {
    pub fn start(window: HWND, message: u32) -> Self {
        let (tx, rx) = channel();
        let (out, news) = channel();
        let window = window.0 as isize;
        let send = move |n: News| {
            let ok = out.send(n).is_ok();
            let _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)) };
            ok
        };
        let bell = tx.clone();
        std::thread::spawn(move || {
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
            if let Err(e) = listen(&rx, bell, send) {
                crate::log(&format!("what is playing: {e}"));
            }
            if com {
                unsafe { CoUninitialize() };
            }
        });
        Self { tx, news }
    }

    pub fn tell(&self, n: Note) {
        let _ = self.tx.send(n);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // The thread holds a sender of its own, so it would never hear us hang up: seeing nobody listen ends it.
        let (_, gone) = channel();
        self.news = gone;
        let _ = self.tx.send(Note::Changed);
    }
}

fn is_playing(s: &Session) -> bool {
    s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == Status::Playing)
}

fn id(s: &Session) -> String {
    s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default()
}

/// The one Windows prefers, unless music is playing next to a paused video.
fn pick(m: &Manager) -> Option<Session> {
    let current = m.GetCurrentSession().ok();
    if current.as_ref().is_some_and(is_playing) {
        return current;
    }
    let all: Vec<Session> = m.GetSessions().map(|l| l.into_iter().collect()).unwrap_or_default();
    all.into_iter().find(is_playing).or(current)
}

fn listen(rx: &Receiver<Note>, bell: Sender<Note>, send: impl Fn(News) -> bool) -> Result<()> {
    let m = Manager::RequestAsync()?.join()?;
    let ring = |b: &Sender<Note>| {
        let b = b.clone();
        move || drop(b.send(Note::Changed))
    };
    let (a, b) = (ring(&bell), ring(&bell));
    m.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        a();
        Ok(())
    }))?;
    m.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        b();
        Ok(())
    }))?;
    let mut watched: Option<(Session, String, [i64; 3])> = None;
    let mut told: Option<Track> = None;
    let mut cover = String::new();
    let mut first = true;
    loop {
        let now = pick(&m);
        let name = now.as_ref().map(id).unwrap_or_default();
        if watched.as_ref().map(|w| w.1.as_str()).unwrap_or_default() != name {
            if let Some((s, _, t)) = watched.take() {
                let _ = s.RemoveMediaPropertiesChanged(t[0]);
                let _ = s.RemovePlaybackInfoChanged(t[1]);
                let _ = s.RemoveTimelinePropertiesChanged(t[2]);
            }
            if let Some(s) = &now {
                let (a, b, c) = (ring(&bell), ring(&bell), ring(&bell));
                let t = [
                    s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                        a();
                        Ok(())
                    }))?,
                    s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                        b();
                        Ok(())
                    }))?,
                    s.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                        c();
                        Ok(())
                    }))?,
                ];
                watched = Some((s.clone(), name.clone(), t));
            }
        }
        let track = now.as_ref().and_then(|s| track(s, name).ok()).filter(|t| !t.title.is_empty());
        if first || track != told {
            first = false;
            let news = track.as_ref().map(|t| {
                let which = format!("{}\n{}\n{}", t.source, t.artist, t.title);
                let new = (which != cover).then(|| now.as_ref().and_then(|s| picture(s).ok()));
                cover = which;
                (t.clone(), new)
            });
            if track.is_none() {
                cover.clear();
            }
            told = track;
            if !send(news) {
                return Ok(());
            }
        }
        // Players announce one change in several notes, and the cover comes last.
        let mut wait = Duration::from_secs(600);
        let mut heard = false;
        let until = Instant::now() + Duration::from_millis(250);
        loop {
            match rx.recv_timeout(wait) {
                Ok(Note::Changed) => heard = true,
                Ok(Note::Do(op)) => {
                    if let Some(s) = &now {
                        let _ = match op {
                            MediaOp::Previous => s.TrySkipPreviousAsync(),
                            MediaOp::Toggle => s.TryTogglePlayPauseAsync(),
                            MediaOp::Next => s.TrySkipNextAsync(),
                        }
                        .and_then(|o| o.join());
                    }
                }
                Ok(Note::Seek(v)) => {
                    if let (Some(s), Some(t)) = (&now, &told) {
                        let _ = s.TryChangePlaybackPositionAsync((v.clamp(0.0, 1.0) * t.length * 1e7) as i64).and_then(|o| o.join());
                    }
                }
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
            let left = until.saturating_duration_since(Instant::now());
            wait = left.max(Duration::from_millis(60));
            if heard && left.is_zero() {
                break;
            }
        }
    }
}

fn track(s: &Session, source: String) -> Result<Track> {
    let p = s.TryGetMediaPropertiesAsync()?.join()?;
    let playing = is_playing(s);
    let (mut position, mut length) = (0.0, 0.0);
    if let Ok(t) = s.GetTimelineProperties() {
        let seconds = |v: Result<windows::Foundation::TimeSpan>| v.map_or(0.0, |v| v.Duration as f32 / 1e7);
        length = seconds(t.EndTime()) - seconds(t.StartTime());
        position = seconds(t.Position());
        // It was true when it was written down, which some players only do now and then.
        if let (true, Ok(at)) = (playing, t.LastUpdatedTime()) {
            let since = (now() - at.UniversalTime) as f32 / 1e7;
            position += if (0.0..36000.0).contains(&since) { since } else { 0.0 };
        }
        position = position.clamp(0.0, length.max(0.0));
    }
    Ok(Track { title: p.Title()?.to_string(), artist: p.Artist()?.to_string(), source, playing, position: position.round(), length })
}

/// 100 ns units since 1601, like the times of the players.
fn now() -> i64 {
    let t = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() };
    (t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64
}

fn picture(s: &Session) -> Result<Vec<u8>> {
    let stream = s.TryGetMediaPropertiesAsync()?.join()?.Thumbnail()?.OpenReadAsync()?.join()?;
    let size = (stream.Size()? as u32).min(8 << 20);
    let r = DataReader::CreateDataReader(&stream)?;
    r.LoadAsync(size)?.join()?;
    let mut bytes = vec![0u8; r.UnconsumedBufferLength()? as usize];
    r.ReadBytes(&mut bytes)?;
    Ok(image::decode(&bytes, SIDE as u32)?.px)
}
