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
    /// To the player of this name.
    Do(String, MediaOp),
    /// 0..=1 of the length.
    Seek(String, f32),
    /// Bring this player before the others.
    Show(String),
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

/// The tracks of all players, the one to show first, each with its cover when it is not the same one as before.
pub type News = Vec<(Track, Option<Option<Vec<u8>>>)>;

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

/// A player we listen to.
struct Watched {
    session: Session,
    source: String,
    events: [i64; 3],
    playing: bool,
    /// Grows each time one of them starts: the highest is the latest.
    started: u64,
    track: Option<Track>,
    /// The track its cover was sent for.
    cover: String,
    /// When to ask again for a cover that did not come, and how often that was done.
    again: Option<(Instant, usize)>,
}

/// Seconds between two attempts. A cover may come from the web, which is slow at times, and some tracks have none.
const AGAIN: [u64; 4] = [1, 3, 10, 30];

impl Watched {
    fn new(session: Session, source: String, bell: &Sender<Note>) -> Result<Self> {
        let ring = || {
            let b = bell.clone();
            move || drop(b.send(Note::Changed))
        };
        let (a, b, c) = (ring(), ring(), ring());
        let events = [
            session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                a();
                Ok(())
            }))?,
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                b();
                Ok(())
            }))?,
            session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                c();
                Ok(())
            }))?,
        ];
        Ok(Self { session, source, events, playing: false, started: 0, track: None, cover: String::new(), again: None })
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        let [a, b, c] = self.events;
        let _ = self.session.RemoveMediaPropertiesChanged(a);
        let _ = self.session.RemovePlaybackInfoChanged(b);
        let _ = self.session.RemoveTimelinePropertiesChanged(c);
    }
}

/// Who was put on display by hand.
#[derive(Default)]
struct Choice {
    chosen: String,
    /// The one our own button is starting.
    ours: String,
}

impl Choice {
    /// Play or pause was pressed here: nobody moves for that, neither who starts nor who was next.
    fn pressed(&mut self, lead: &str, source: &str, playing: bool) {
        self.chosen = lead.to_owned();
        self.ours = if playing { String::new() } else { source.to_owned() };
    }

    /// What was picked by hand gives way to what is started elsewhere next.
    fn started(&mut self, source: &str) {
        if source != self.chosen && source != self.ours {
            self.chosen.clear();
        }
        self.ours.clear();
    }
}

/// Which player comes first: the one that was asked for, or else the latest to have started among those that play, or else the
/// one Windows prefers. For each: its name, whether it plays, and when it started.
fn leader(all: &[(&str, bool, u64)], chosen: &str, preferred: &str) -> usize {
    let named = |n: &str| all.iter().position(|a| !n.is_empty() && a.0 == n);
    let latest = || all.iter().enumerate().filter(|(_, a)| a.1).max_by_key(|(_, a)| a.2).map(|(i, _)| i);
    named(chosen).or_else(latest).or_else(|| named(preferred)).unwrap_or(0)
}

fn listen(rx: &Receiver<Note>, bell: Sender<Note>, send: impl Fn(News) -> bool) -> Result<()> {
    let m = Manager::RequestAsync()?.join()?;
    let (a, b) = (bell.clone(), bell.clone());
    m.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        let _ = a.send(Note::Changed);
        Ok(())
    }))?;
    m.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        let _ = b.send(Note::Changed);
        Ok(())
    }))?;
    let mut all: Vec<Watched> = Vec::new();
    let mut told: Vec<Track> = Vec::new();
    let (mut starts, mut choice, mut first) = (0, Choice::default(), true);
    loop {
        let sessions: Vec<Session> = m.GetSessions().map(|l| l.into_iter().collect()).unwrap_or_default();
        let named: Vec<(String, Session)> = sessions.into_iter().map(|s| (id(&s), s)).collect();
        // A player that was closed and opened again bears the same name, but it is another session.
        all.retain(|w| named.iter().any(|(n, s)| *n == w.source && *s == w.session));
        for (name, s) in named {
            if !all.iter().any(|w| w.source == name) {
                all.push(Watched::new(s, name, &bell)?);
            }
        }
        for w in &mut all {
            let playing = is_playing(&w.session);
            if playing && !w.playing {
                starts += 1;
                w.started = starts;
                if !first {
                    choice.started(&w.source);
                }
            }
            w.playing = playing;
            w.track = track(&w.session, w.source.clone()).ok().filter(|t| !t.title.is_empty());
        }
        let preferred = m.GetCurrentSession().map(|s| id(&s)).unwrap_or_default();
        let shown: Vec<_> = all.iter().filter(|w| w.track.is_some()).map(|w| (w.source.as_str(), w.playing, w.started)).collect();
        let lead = shown.get(leader(&shown, &choice.chosen, &preferred)).map(|l| l.0.to_owned()).unwrap_or_default();
        all.sort_by_key(|w| (w.source != lead, !w.playing, std::cmp::Reverse(w.started)));

        let tracks: Vec<Track> = all.iter().filter_map(|w| w.track.clone()).collect();
        let now = Instant::now();
        let due = |w: &Watched| w.again.is_some_and(|a| a.0 <= now);
        if first || tracks != told || all.iter().any(due) {
            first = false;
            let mut news = Vec::new();
            for w in &mut all {
                let Some(t) = &w.track else { continue };
                let which = format!("{}\n{}", t.artist, t.title);
                let (other, late) = (which != w.cover, due(w));
                let new = (other || late).then(|| picture(&w.session));
                if let Some(new) = &new {
                    let n = if other { 0 } else { w.again.map_or(0, |a| a.1 + 1) };
                    w.again = AGAIN.get(n).filter(|_| new.is_err()).map(|s| (Instant::now() + Duration::from_secs(*s), n));
                    if let Some(e) = new.as_ref().err().filter(|e| other && e.code().is_err()) {
                        crate::log(&format!("the cover of what plays: {e}"));
                    }
                }
                w.cover = which;
                // The one before goes at once with its track, not with an attempt that failed.
                let new = new.map(Result::ok).filter(|px| other || px.is_some());
                news.push((t.clone(), new));
            }
            told = tracks;
            if !send(news) {
                return Ok(());
            }
        }
        // Players announce one change in several notes, and the cover comes last.
        let again = all.iter().filter_map(|w| w.again).map(|a| a.0).min();
        let mut wait = again.map_or(Duration::from_secs(600), |t| t.saturating_duration_since(Instant::now()));
        let mut heard = false;
        let until = Instant::now() + Duration::from_millis(250);
        loop {
            let of = |source: &str| all.iter().find(|w| w.source == source);
            match rx.recv_timeout(wait) {
                Ok(Note::Changed) => heard = true,
                Ok(Note::Show(source)) => {
                    choice = Choice { chosen: source, ..Default::default() };
                    break;
                }
                Ok(Note::Do(source, op)) => {
                    if let Some(w) = of(&source) {
                        let s = &w.session;
                        if op == MediaOp::Toggle {
                            choice.pressed(&lead, &source, w.playing);
                        }
                        let _ = match op {
                            MediaOp::Previous => s.TrySkipPreviousAsync(),
                            MediaOp::Toggle => s.TryTogglePlayPauseAsync(),
                            MediaOp::Next => s.TrySkipNextAsync(),
                        }
                        .and_then(|o| o.join());
                    }
                }
                Ok(Note::Seek(source, v)) => {
                    if let Some((w, t)) = of(&source).and_then(|w| Some((w, w.track.as_ref()?))) {
                        let at = (v.clamp(0.0, 1.0) * t.length * 1e7) as i64;
                        let _ = w.session.TryChangePlaybackPositionAsync(at).and_then(|o| o.join());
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

#[cfg(test)]
mod tests {
    use super::{Choice, leader};

    #[test]
    fn what_plays_comes_before_what_waits() {
        let all = |spotify, web| [("spotify", spotify, 1), ("web", web, 2)];
        // A video next to paused music, whatever Windows prefers.
        assert_eq!(leader(&all(false, true), "", "spotify"), 1);
        assert_eq!(leader(&all(true, false), "", "web"), 0);
        // Both: the latest. None: the one of Windows.
        assert_eq!(leader(&all(true, true), "", "spotify"), 1);
        assert_eq!(leader(&all(false, false), "", "web"), 1);
        // Asked for.
        assert_eq!(leader(&all(false, true), "spotify", "web"), 0);
        assert_eq!(leader(&all(false, true), "gone", "web"), 1);
        assert_eq!(leader(&[], "", ""), 0);
    }

    #[test]
    fn a_button_moves_nobody() {
        let all = |spotify, web| [("spotify", spotify, 1), ("web", web, 2)];
        let first = |c: &Choice, spotify, web| leader(&all(spotify, web), &c.chosen, "web");
        // Play, on the one below.
        let mut c = Choice::default();
        c.pressed("spotify", "web", false);
        c.started("web");
        assert_eq!(first(&c, false, true), 0);
        // Pause, on the one on display, while the other goes on.
        c.pressed("spotify", "spotify", true);
        assert_eq!(first(&c, false, true), 0);
        // Started in its own window: it comes up.
        c.started("web");
        assert_eq!(first(&c, false, true), 1);
        // Paused from below, then started in its own window.
        c.pressed("spotify", "web", true);
        c.started("web");
        assert_eq!(first(&c, true, true), 1);
    }
}
