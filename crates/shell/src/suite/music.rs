//! The window of the music: what it knows, and what it does when it is told to. There is only ever one.
//!
//! Closed while something plays, it hides, and gives back all that it needed to be seen. It leaves for good once the music has
//! been silent for a while.

#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;

use oedess_core::color::Color;
use oedess_core::config::{self, Ambience, Knob, LOOKS, Row, Set, Side, Sound};
use oedess_core::json::Json;
use oedess_core::outlook::Trouble;
use oedess_core::spotify::{self as says, Again, Card, Cover, Position, Said, Song, Status};
use toml_edit::Value;

use super::*;
use crate::gfx::icons::{CARD, IconId, Icons as Shelves, LARGE, SIDE};
use crate::sys::spotify::hidden::{self, Hidden};
use crate::sys::spotify::soloist::{self, DEVICE, Engine, Refusal, Soloist};
use crate::sys::spotify::{self, Ask, Order, Own, SignIn, Tell, Told, Web};
use crate::sys::transport::{Button, Transport};
use crate::sys::{apps, local_dir, places};
use crate::ui::{Node, OnSlide, Range};
use crate::views::music::{Account, Carry, From, Keep, Music, Place, Put, Tune, Writing, accent_of, layout, side_at, side_edge};

/// A bar of a few hundred pixels does not go further than one of them in less.
const TICK: Duration = Duration::from_millis(500);
/// How long the music may be silent behind a closed window.
const SILENCE: Duration = Duration::from_secs(5 * 60);
/// The web player usually takes two seconds.
const LATE: Duration = Duration::from_secs(40);
/// How long the last cover stays while the next one is on its way.
const FACELESS: Duration = Duration::from_millis(900);
/// Between two looks at what plays on another device.
const FAR: Duration = Duration::from_secs(5);
const FAR_AND_QUIET: Duration = Duration::from_secs(30);

struct Shown {
    /// Nothing while it is on its way, or if it never comes.
    id: Option<IconId>,
    tones: Option<[Color; 2]>,
    seen: Cell<u64>,
}

/// The covers on the graphics card: those in sight, and some of those that were.
#[derive(Default)]
pub(super) struct Covers {
    all: [HashMap<String, Shown>; 3],
    wanted: RefCell<Vec<(String, usize)>>,
    turn: u64,
}

const SIDES: [usize; 3] = [SIDE, CARD, LARGE];
/// How many of each are kept: about 40 MB when all of them are there.
const MOST: [usize; 3] = [120, 48, 2];

impl Covers {
    /// The one to show `px` pixels wide, or a smaller one until it is there.
    pub(super) fn find(&self, c: &Cover, px: f32) -> Option<IconId> {
        let all = [&c.small, &c.medium, &c.large];
        let which = if px <= 72.0 { 0 } else { 1 + (px > 380.0) as usize };
        for n in (0..=which).rev() {
            let url = all[n];
            if url.is_empty() {
                continue;
            }
            match self.all[n].get(url) {
                Some(s) => {
                    s.seen.set(self.turn);
                    if s.id.is_some() {
                        return s.id;
                    }
                }
                None if n == which => self.wanted.borrow_mut().push((url.clone(), n)),
                None => {}
            }
        }
        None
    }

    /// Has fetched what the last frame lacked.
    fn fetch(&mut self, web: &Web) {
        self.turn += 1;
        for (url, n) in self.wanted.take() {
            if !self.all[n].contains_key(&url) {
                web.cover(&url, SIDES[n]);
                self.all[n].insert(url, Shown { id: None, tones: None, seen: Cell::new(self.turn) });
            }
        }
    }

    fn arrived(&mut self, p: &mut Painter, url: &str, side: usize, px: &[u8]) {
        let n = SIDES.iter().position(|s| *s == side).unwrap_or(0);
        while self.all[n].values().filter(|s| s.id.is_some()).count() >= MOST[n] {
            let old = self.all[n].iter().filter(|(k, s)| s.id.is_some() && k.as_str() != url).min_by_key(|(_, s)| s.seen.get());
            let Some(old) = old.map(|(k, _)| k.clone()) else { break };
            if let Some(id) = self.all[n].remove(&old).and_then(|s| s.id) {
                p.icons.remove(id);
            }
        }
        // It may have been let go of while it was on its way.
        let Some(s) = self.all[n].get_mut(url) else { return };
        s.tones = Some(oedess_core::icon::palette(px).unwrap_or([Color::hex(0x5b6472), Color::hex(0x2c323c)]));
        if s.id.is_none() {
            s.id = p.icons.insert(&p.gfx, px).ok();
        }
    }

    /// Whether there is something to show for it, in the size of the bar where it plays at least, or there never will be.
    fn there(&self, c: &Cover) -> bool {
        let all = [&c.small, &c.medium, &c.large];
        all.iter().all(|u| u.is_empty()) || all.iter().zip(&self.all).any(|(u, all)| all.get(u.as_str()).is_some_and(|s| s.id.is_some()))
    }

    fn tones(&self, c: &Cover) -> Option<[Color; 2]> {
        [&c.small, &c.medium, &c.large].iter().zip(&self.all).find_map(|(url, all)| all.get(url.as_str())?.tones)
    }

    /// Nobody looks any more.
    fn clear(&mut self, icons: &mut Shelves) {
        for s in self.all.iter_mut().flat_map(|a| a.drain()) {
            if let Some(id) = s.1.id {
                icons.remove(id);
            }
        }
    }
}

/// Shuffled or not, as one wants it. The player only takes that once it plays: until it says the same, this is what counts.
struct Mix {
    on: bool,
    told: Option<Instant>,
    tries: u8,
}

/// A slider that is held: where it is, how far it goes, and what it does.
struct Hold(Rect, Range, OnSlide);

pub(super) struct Player {
    pub(super) m: Music,
    pub(super) covers: Covers,
    web: Option<Web>,
    sound: Sound,
    soloist: Option<Soloist>,
    /// The web player, while there is something to play.
    hidden: Option<Hidden>,
    /// What Spotify calls it.
    own: Option<String>,
    /// When to stop waiting for it.
    late_at: Option<Instant>,
    /// When it goes, once another device has the music.
    idle_at: Option<Instant>,
    leaving: Option<SignIn>,
    transport: Option<Transport>,
    tell: Tell,
    told: Receiver<Told>,
    window: HWND,
    hold: Option<Hold>,
    /// What the library was before it was put away.
    folded: Option<Side>,
    /// How wide it was when its edge was caught.
    caught: Option<f32>,
    /// The player was too old, and has been replaced once already.
    renewed: bool,
    /// The volume of another device has changed, and it does not know yet.
    louder: bool,
    /// Changed, but not written yet: a slider is still held.
    unsaved: Vec<(String, Option<Value>)>,
    /// To be done as soon as one knows on what.
    wish: Option<Order>,
    mix: Option<Mix>,
    /// Another device was chosen by hand.
    away: Option<String>,
    /// Since when the song on display has been without its cover.
    faceless: Option<Instant>,
    search_at: Option<Instant>,
    poll_at: Option<Instant>,
    /// When to ask again for what one keeps.
    again_at: Option<Instant>,
    tick_at: Option<Instant>,
    /// Since when nothing has been heard from a window that is closed.
    silent: Option<Instant>,
}

impl Player {
    pub(super) fn new(window: HWND, host: HWND) -> Self {
        let (tell, told) = Tell::new(host, WM_MUSIC);
        let m = Music { place: Place::Setup, now: says::Now { volume: volume(), ..Default::default() }, ..Default::default() };
        Self {
            m,
            covers: Covers::default(),
            web: None,
            sound: Sound::Web,
            soloist: None,
            hidden: None,
            own: None,
            late_at: None,
            idle_at: None,
            leaving: None,
            transport: None,
            tell,
            told,
            window,
            hold: None,
            folded: None,
            caught: None,
            louder: false,
            renewed: false,
            unsaved: vec![],
            wish: None,
            mix: None,
            away: None,
            faceless: None,
            search_at: None,
            poll_at: None,
            again_at: None,
            tick_at: None,
            silent: None,
        }
    }

    pub(super) fn title(&self, l: Lang) -> String {
        match self.m.now.song.as_ref().filter(|_| self.m.now.status.on()) {
            Some(s) => format!("{} · {}", s.name, s.by()),
            None => S::OwnMusic.get(l).into(),
        }
    }

    /// Signs in with what is known, if anything is.
    fn begin(&mut self, client: &str, sound: Sound) {
        (self.m.client, self.sound) = (client.into(), sound);
        if says::is_client(client) && spotify::known() {
            self.web = Some(Web::start(client, &self.tell));
            self.everything();
            self.m.account = Account::In(String::new());
            if self.m.place == Place::Setup {
                self.m.place = Place::Home;
            }
        }
        self.start_engine();
    }

    /// What the first page and the library need.
    fn everything(&self) {
        for a in [Ask::Library, Ask::Playing, Ask::Songs(Own::Recent, 0), Ask::Songs(Own::TopSongs, 0), Ask::TopArtists, Ask::Devices] {
            self.ask(a);
        }
    }

    fn install(&mut self) {
        if self.m.engine == Engine::Fetching {
            return;
        }
        // It cannot be replaced while it runs.
        self.soloist = None;
        self.m.engine = Engine::Fetching;
        let (tell, from) = (self.tell.clone(), places::downloads().map(PathBuf::from));
        std::thread::spawn(move || tell.say(Told::Installed(soloist::install(from.as_deref()))));
    }

    fn start_engine(&mut self) {
        // It will be, once it is there.
        if self.m.engine == Engine::Fetching {
            return;
        }
        self.soloist = None;
        self.rest();
        if self.sound == Sound::Web {
            // It comes when there is something to play: see `rouse`.
            self.m.engine = if self.web.is_some() { Engine::Ready } else { Engine::Missing };
            return;
        }
        self.m.engine = soloist::state();
        if self.m.engine == Engine::Starting {
            self.soloist = Some(Soloist::start(self.m.now.volume, self.tell.clone()));
        }
    }

    /// Has the web player come, for this.
    fn rouse(&mut self, wish: Order) {
        self.wish = Some(wish);
        if self.hidden.is_none() {
            self.late_at = Some(Instant::now() + LATE);
            #[cfg(not(test))]
            let new = Hidden::start(self.m.now.volume, self.tell.clone());
            #[cfg(test)]
            let new = Hidden::mute();
            self.hidden = Some(new);
        }
    }

    /// Lets it go, with all that it weighs.
    fn rest(&mut self) {
        if self.hidden.take().is_some() {
            self.m.now.here = false;
        }
        (self.own, self.late_at, self.idle_at) = (None, None, None);
    }

    fn ask(&self, a: Ask) {
        if let Some(w) = &self.web {
            w.ask(a);
        }
    }

    fn order(&self, o: Order) {
        if let Some(w) = &self.web {
            w.order(o);
        }
    }

    fn say(&self, name: &str, more: &[(&str, Json)]) -> bool {
        let what = says::command(name, more);
        match self.sound {
            Sound::Web => self.own.is_some() && self.hidden.as_ref().is_some_and(|h| h.say(&what)),
            Sound::Soloist => self.soloist.as_ref().is_some_and(|s| s.say(&what)),
        }
    }

    /// The same, to somebody whose answer comes later.
    fn sing(&self, name: &str, more: &[(&str, Json)]) {
        let _ = self.say(name, more);
    }

    /// Our own player has the music, or nobody has and it could.
    fn ours(&self) -> bool {
        self.m.engine == Engine::Ready && (self.m.now.here || self.m.now.song.is_none())
    }

    fn device(&self) -> Option<&str> {
        if self.sound == Sound::Web {
            return self.own.as_deref();
        }
        self.m.devices.iter().find(|d| d.name == DEVICE).map(|d| d.id.as_str())
    }

    /// The account no longer opens.
    fn signed_out(&mut self, why: S) {
        self.rest();
        (self.web, self.wish) = (None, None);
        (self.m.account, self.m.trouble, self.m.place) = (Account::Out, Some(why), Place::Setup);
        self.m.now.status = Status::Paused;
        self.start_engine();
    }

    fn toast(&mut self, s: S) {
        self.m.toast = Some((s, Instant::now() + Duration::from_millis(3200)));
    }

    /// Plays a list from this song on. Either may be missing.
    fn start(&mut self, context: String, song: String) {
        self.expect(&song);
        if self.m.engine != Engine::Ready || self.away.is_some() {
            self.order(Order::Play { context, song, device: self.away.clone().unwrap_or_default() });
            self.poll_at = Some(Instant::now() + Duration::from_millis(900));
            return;
        }
        match self.device() {
            Some(d) => self.order(Order::Play { context, song, device: d.to_owned() }),
            None => self.wait(Order::Play { context, song, device: String::new() }),
        }
    }

    /// Our own player is not known yet.
    fn wait(&mut self, wish: Order) {
        if self.sound == Sound::Web {
            return self.rouse(wish);
        }
        self.wish = Some(wish);
        self.ask(Ask::Devices);
    }

    /// It is, or it never will be: straight to Soloist then, which only takes one thing.
    fn grant(&mut self) {
        let Some(mut wish) = self.wish.take() else { return };
        let device = self.device().map(str::to_owned);
        match (&mut wish, device) {
            (Order::Play { device, .. } | Order::PlayThese { device, .. } | Order::MoveTo(device), Some(d)) => *device = d,
            (Order::Play { context, song, .. }, None) => {
                let uri = if context.is_empty() { song } else { context };
                return self.sing("play", &[("uri", Json::Text(uri.clone()))]);
            }
            (Order::PlayThese { songs, at, .. }, None) => return self.sing("play", &[("uri", Json::Text(songs[*at].clone()))]),
            _ => return,
        }
        self.order(wish);
    }

    /// Songs that no list of Spotify holds in this order.
    fn start_these(&mut self, songs: Vec<String>, at: usize) {
        if songs.is_empty() {
            return;
        }
        self.expect(&songs[at.min(songs.len() - 1)].clone());
        let device = match &self.away {
            Some(d) => d.clone(),
            None if self.m.engine == Engine::Ready => match self.device() {
                Some(d) => d.to_owned(),
                None => return self.wait(Order::PlayThese { songs, at, device: String::new() }),
            },
            None => String::new(),
        };
        self.order(Order::PlayThese { songs, at, device });
        self.poll_at = Some(Instant::now() + Duration::from_millis(900));
    }

    /// Shows at once what was asked for: the player says so itself a moment later.
    fn expect(&mut self, uri: &str) {
        let all = [From::Page, From::Recent, From::Top, From::Found, From::Next];
        let song = all.iter().find_map(|f| self.m.songs(*f).iter().find(|s| s.uri == uri)).cloned();
        if let Some(s) = song {
            self.m.now.song = Some(s);
            self.m.now.status = Status::Buffering;
            self.m.now.position = Position { ms: 0.0, at: spotify::now(), speed: 1.0 };
        }
    }

    /// The songs of a page that has just been opened, or what comes after them.
    fn read(&mut self, place: &Place) {
        let l = self.m.lists.entry(place.clone()).or_default();
        if l.waiting || l.known && l.read >= l.total {
            return;
        }
        let from = l.read;
        l.waiting = true;
        match place {
            Place::Own(o) => self.ask(Ask::Songs(*o, from)),
            Place::Open(u) => self.ask(Ask::Open(u.clone(), from)),
            _ => {}
        }
    }

    /// Some of the songs of a list have come.
    fn reads(&mut self, place: Place, from: usize, part: says::Part<Song>) {
        let l = self.m.lists.entry(place).or_default();
        if from == 0 {
            l.songs.clear();
        } else if from != l.read {
            // Of what the list was before it was read again.
            return;
        }
        l.songs.extend(part.all);
        // Nothing where there should be something: that was the end of it.
        l.total = if part.read == 0 { from } else { part.total };
        (l.read, l.waiting, l.known) = (from + part.read, false, true);
    }

    /// They will not: it is no use to go on asking.
    fn gives_up(&mut self, place: Place) {
        let l = self.m.lists.entry(place).or_default();
        (l.total, l.waiting, l.known) = (l.read, false, true);
    }

    fn hearts(&self, songs: &[Song]) {
        let new: Vec<String> = songs.iter().map(|s| &s.uri).filter(|u| !self.m.liked.contains_key(*u)).cloned().collect();
        if !new.is_empty() {
            self.ask(Ask::Liked(new));
        }
    }

    /// Has our player shuffle as one wants it, if it does not yet and plays.
    fn mixes(&mut self) {
        let Some(mut m) = self.mix.take() else { return };
        if self.m.now.here && m.tries > 0 && self.m.now.shuffle == m.on {
            return;
        }
        // Asked for three times, and it still says otherwise: it knows better.
        if m.tries == 3 {
            return;
        }
        self.m.now.shuffle = m.on;
        let ready = self.m.now.here && self.m.now.song.is_some() && self.m.now.status != Status::Buffering;
        if ready && m.told.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) && self.say("set_shuffle", &[("enabled", Json::Bool(m.on))])
        {
            (m.told, m.tries) = (Some(Instant::now()), m.tries + 1);
        }
        self.mix = Some(m);
    }

    /// Any song of a list that is to be shuffled: what it starts with should not always be the same.
    fn any_of(&self, uri: &str) -> String {
        let songs = self.m.lists.get(&Place::Open(uri.into())).map_or(&[][..], |l| &l.songs);
        let songs: Vec<&Song> = songs.iter().filter(|s| s.uri.starts_with("spotify:track:")).collect();
        if songs.is_empty() || says::kind(uri) == "artist" {
            String::new()
        } else {
            songs[spotify::now() as usize % songs.len()].uri.clone()
        }
    }

    /// Goes on, stops, skips... on the device that has the music.
    fn control(&mut self, t: &Tune) {
        let now = spotify::now();
        let (ours, on) = (self.ours(), self.m.now.status.on());
        if !ours {
            self.poll_at = Some(Instant::now() + Duration::from_millis(1500));
        }
        let far = |me: &Self, what: &'static str, key: &str, v: String| {
            me.order(Order::Remote(what, (!key.is_empty()).then(|| says::with("", key, &v)[1..].to_owned())));
        };
        match t {
            Tune::Toggle => {
                self.m.now.toggle(now);
                let what = if on { "pause" } else { "play" };
                if ours && !on && self.sound == Sound::Web && self.own.is_none() {
                    // Where one was last time, wherever that was.
                    return self.rouse(Order::MoveTo(String::new()));
                }
                if ours { self.sing(what, &[]) } else { far(self, what, "", String::new()) }
            }
            Tune::Next if ours => self.sing("skip_next", &[]),
            Tune::Next => far(self, "next", "", String::new()),
            Tune::Previous if ours => self.sing("skip_prev", &[]),
            Tune::Previous => far(self, "previous", "", String::new()),
            Tune::Shuffle => {
                let v = !self.m.now.shuffle;
                self.m.now.shuffle = v;
                if ours {
                    self.mix = Some(Mix { on: v, told: None, tries: 0 });
                    self.mixes();
                } else {
                    self.mix = None;
                    far(self, "shuffle", "state", v.to_string())
                }
            }
            Tune::Again => {
                let v = self.m.now.again.next();
                self.m.now.again = v;
                if ours {
                    self.say("set_repeat_context", &[("enabled", Json::Bool(v == Again::All))]);
                    self.say("set_repeat_track", &[("enabled", Json::Bool(v == Again::One))]);
                } else {
                    far(self, "repeat", "state", v.key().into());
                }
            }
            Tune::Seek(ms) => {
                let ms = ms.round();
                self.m.now.seek(ms as f64, now);
                if ours {
                    self.sing("seek", &[("position_ms", Json::Number(ms as f64))])
                } else {
                    far(self, "seek", "position_ms", ms.to_string())
                }
            }
            Tune::Volume(_) => {
                let v = self.m.now.volume;
                if ours {
                    self.sing("set_volume", &[("volume", Json::Number(v as f64))])
                } else {
                    far(self, "volume", "volume_percent", v.to_string())
                }
            }
            _ => {}
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = std::fs::create_dir_all(local_dir());
        let _ = std::fs::write(volume_file(), self.m.now.volume.to_string());
    }
}

fn volume_file() -> PathBuf {
    local_dir().join("volume.txt")
}

fn volume() -> u32 {
    std::fs::read_to_string(volume_file()).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(60).min(100)
}

/// What went wrong with the account, in words.
fn trouble(t: Trouble) -> S {
    match t {
        Trouble::Offline => S::MusicOffline,
        Trouble::Approval => S::MusicDenied,
        Trouble::Again => S::MusicSignAgain,
        _ => S::MusicRefused,
    }
}

impl Suite {
    /// Where the music is, if its window exists.
    pub(super) fn music_at(&self) -> Option<usize> {
        self.wins.iter().position(|w| matches!(w.tabs, Tabs::Music(_)))
    }

    fn player(&mut self, i: usize) -> Option<&mut Player> {
        if let Some(Tabs::Music(p)) = self.wins.get_mut(i).map(|w| &mut w.tabs) { Some(p) } else { None }
    }

    /// The first frame is about to be drawn.
    pub(super) fn music_begins(&mut self, i: usize) {
        let (client, sound) = (self.cfg.music.client_id.clone(), self.cfg.music.sound);
        if let Some(p) = self.player(i) {
            p.begin(&client, sound);
        }
        self.restyle();
    }

    /// The window is asked to go. Returns whether it only hides, for the music to go on.
    pub(super) fn music_hides(&mut self, i: usize) -> bool {
        let on = self.cfg.music.background;
        let hidden = self.wins[i].hidden;
        let Some(p) = self.player(i).filter(|p| on && !hidden && p.m.now.here && p.m.now.status.on()) else { return false };
        (p.m.writing, p.hold, p.m.seek, p.m.toast, p.m.carry) = (None, None, None, None, None);
        let w = &mut self.wins[i];
        if !w.zoomed {
            remember(Kind::Music, w.s.size());
        }
        let _ = unsafe { ShowWindow(w.s.hwnd, SW_HIDE) };
        w.front = false;
        let Self { wins, p: painter, .. } = self;
        if let Tabs::Music(p) = &mut wins[i].tabs {
            p.covers.clear(&mut painter.icons);
            painter.icons.shrink(&painter.gfx);
        }
        self.placed(i, true);
        true
    }

    /// Shows it again. Returns whether there was one.
    pub(super) fn music_returns(&mut self) -> bool {
        let Some(i) = self.music_at() else { return false };
        let h = self.wins[i].s.hwnd;
        unsafe {
            let _ = ShowWindow(h, if IsIconic(h).as_bool() { SW_RESTORE } else { SW_SHOW });
            let _ = SetForegroundWindow(h);
        }
        if self.wins[i].hidden {
            self.placed(i, false);
        }
        if let Some(p) = self.player(i) {
            p.silent = None;
            p.ask(Ask::Playing);
        }
        true
    }

    /// Its theme is that of the other windows, with a glass and an accent of its own.
    pub(super) fn restyle(&mut self) {
        let Some(i) = self.music_at() else { return };
        let mut c = self.cfg.clone();
        c.glass.windows = c.music.glass.over(&c.glass.windows);
        let dark = self.theme.dark;
        match c.music.accent.as_str() {
            "auto" => {}
            "cover" => {
                if let Some(p) = self.player(i) {
                    let [r, g, b, _] = accent_of(p.m.light()[0], dark).array().map(|v| (v * 255.0).round() as u8);
                    c.accent = format!("#{r:02x}{g:02x}{b:02x}");
                }
            }
            own => c.accent = own.into(),
        }
        self.music = Some(Theme::resolve(&c, &self.sys));
        let s = &mut self.wins[i].s;
        (s.dirty, s.stale) = (true, true);
    }

    // -- what comes in

    pub(super) fn music_told(&mut self) {
        let Some(i) = self.music_at() else { return };
        while let Some(t) = self.player(i).and_then(|p| p.told.try_recv().ok()) {
            self.music_hears(i, t);
        }
        self.music_plays(i);
    }

    fn music_hears(&mut self, i: usize, t: Told) {
        let before = self.player(i).is_some_and(|p| p.m.open());
        if !self.wins[i].hidden {
            self.wins[i].s.dirty = true;
        }
        let (client, sound) = (self.cfg.music.client_id.clone(), self.cfg.music.sound);
        let Self { wins, p: painter, .. } = self;
        let Tabs::Music(p) = &mut wins[i].tabs else { return };
        match t {
            Told::Account(Ok(name)) if name.is_empty() => {
                // Back from the browser.
                p.leaving = None;
                p.m.trouble = None;
                let place = p.m.place.clone();
                p.begin(&client, sound);
                p.m.place = if p.m.engine == Engine::Ready { Place::Home } else { place };
            }
            Told::Account(Ok(name)) => p.m.account = Account::In(name),
            Told::Account(Err(t)) => {
                p.leaving = None;
                p.m.account = Account::Out;
                p.m.trouble = Some(if t == Trouble::Offline { S::MusicOffline } else { S::MusicRefused });
            }
            Told::Library(mut l) => {
                // One can keep the same thing twice, but there is only one of it.
                let mut seen = std::collections::HashSet::new();
                l.retain(|c| seen.insert(c.uri.clone()));
                spotify::arrange(&mut l);
                p.m.library = l;
            }
            Told::TopArtists(l) => p.m.artists = l,
            Told::Songs(own, from, part) => p.reads(Place::Own(own), from, part),
            Told::Opened(uri, from, card, part) => {
                let place = Place::Open(uri);
                p.hearts(&part.all);
                if let Some(c) = card {
                    p.m.lists.entry(place.clone()).or_default().card = Some(c);
                }
                p.reads(place, from, part);
            }
            Told::Albums(uri, l) => p.m.lists.entry(Place::Open(uri)).or_default().albums = l,
            Told::Found(words, f) => {
                if words == p.m.words.trim() {
                    p.hearts(&f.songs);
                    p.m.found = Some((words, f));
                    p.m.scroll.jump(0.0);
                }
            }
            Told::Liked(l) => p.m.liked.extend(l),
            Told::Devices(l) => {
                p.m.devices = l;
                if p.sound == Sound::Soloist {
                    p.grant();
                }
            }
            Told::Playing(n) => {
                if !p.m.now.here {
                    let ours = n.as_ref().is_some_and(|n| n.device == DEVICE);
                    match n {
                        Some(n) if !ours => {
                            let (next, volume) = (std::mem::take(&mut p.m.now.next), n.volume);
                            p.m.now = says::Now { next, volume, ..n };
                        }
                        _ => p.m.now.status = if p.m.now.status == Status::Buffering { Status::Buffering } else { Status::Paused },
                    }
                }
            }
            Told::Missing(a, t) => match (&a, t) {
                (_, Trouble::Again) => p.signed_out(S::MusicSignAgain),
                (Ask::Open(uri, _), t) => {
                    p.gives_up(Place::Open(uri.clone()));
                    p.toast(trouble(t));
                }
                (Ask::Songs(own, _), _) => p.gives_up(Place::Own(*own)),
                (Ask::Library, t) => {
                    p.toast(trouble(t));
                    // The computer may have been faster than its network.
                    p.again_at = Some(Instant::now() + FAR_AND_QUIET);
                }
                (Ask::Search(_), t) => p.toast(trouble(t)),
                (Ask::Devices, _) if p.sound == Sound::Soloist => p.grant(),
                _ => {}
            },
            Told::Undone(o, t) => {
                let playing = matches!(o, Order::Play { .. } | Order::PlayThese { .. } | Order::MoveTo(_) | Order::Remote(..));
                if let Order::Like(uri, on) = &o {
                    p.m.liked.insert(uri.clone(), !on);
                    if says::kind(uri) != "track" {
                        p.ask(Ask::Library);
                    }
                }
                if playing {
                    p.m.now.status = Status::Paused;
                }
                // Not found: there is nothing to play on.
                p.toast(if playing && t == Trouble::Failed { S::MusicNoDevice } else { trouble(t) });
            }
            Told::Changed(what) => match what.as_str() {
                "" => {
                    p.ask(Ask::Playing);
                    p.ask(Ask::Devices);
                }
                "library" => p.ask(Ask::Library),
                list => {
                    let place = Place::Open(list.into());
                    p.m.lists.remove(&place);
                    if p.m.place == place {
                        p.read(&place);
                    }
                    p.toast(S::MusicAdded);
                }
            },
            Told::Cover(url, side, px) => {
                if let Some(px) = px {
                    p.covers.arrived(painter, &url, side, &px);
                }
            }
            // Each one only lasts three months: the next takes its place by itself, since this one was asked for.
            Told::Engine(Engine::TooOld) if !p.renewed => {
                p.renewed = true;
                p.install();
            }
            Told::Device(id) => {
                (p.own, p.late_at) = (Some(id), None);
                p.grant();
            }
            Told::KeyWanted => {
                if let Some(w) = &p.web {
                    w.key(&p.tell);
                }
            }
            Told::Key(k) => {
                if let Some(h) = &p.hidden {
                    h.key(&k);
                }
            }
            Told::SignAgain => p.signed_out(S::MusicSignAgain),
            Told::NoPremium => {
                (p.wish, p.m.now.status) = (None, Status::Paused);
                p.rest();
                p.m.engine = Engine::Broken;
                p.toast(S::MusicNoPremium);
            }
            Told::Engine(e) => {
                if e == Engine::Broken && p.sound == Sound::Web {
                    (p.wish, p.m.now.status) = (None, Status::Paused);
                    p.rest();
                }
                if p.m.open() && matches!(e, Engine::TooOld | Engine::Broken) {
                    p.toast(if e == Engine::TooOld { S::MusicTooOld } else { S::MusicBroken });
                }
                if e == Engine::Ready {
                    p.ask(Ask::Devices);
                    p.sing("get_queue", &[("limit", Json::Number(50.0))]);
                    if p.transport.is_none() {
                        p.transport =
                            Transport::new(p.window, &p.tell).map_err(|e| crate::log(&format!("the keys of the keyboard: {e}"))).ok();
                    }
                }
                p.m.engine = e;
            }
            Told::Said(s) => {
                if matches!(s, Said::Active(true)) {
                    p.away = None;
                }
                if let Said::Active(on) = &s {
                    p.idle_at = (!on && p.hidden.is_some()).then(|| Instant::now() + SILENCE);
                } else if let Said::State(_) = &s {
                    (p.away, p.idle_at) = (None, None);
                }
                if let Said::Refused(why) = &s {
                    crate::log(&format!("the player of Spotify: {why}"));
                }
                let before = p.m.now.song.as_ref().map(|s| s.uri.clone());
                let turned = matches!(s, Said::State(_) | Said::Options(..) | Said::Status(..));
                p.m.now.hear(s);
                if turned {
                    p.mixes();
                }
                if let Some(s) = p.m.now.song.clone().filter(|s| Some(&s.uri) != before.as_ref()) {
                    p.hearts(&[s]);
                }
            }
            Told::Installed(r) => {
                p.m.trouble = r.err().map(|r| match r {
                    Refusal::NotThere => S::MusicNoFile,
                    Refusal::Stranger => S::MusicStranger,
                    Refusal::Broken => S::MusicBadFile,
                });
                p.m.engine = Engine::Missing;
                p.start_engine();
            }
            Told::Keyed(ok) => {
                p.m.trouble = (!ok).then_some(S::MusicBadKey);
                if ok {
                    p.start_engine();
                }
            }
            Told::Button(b) => {
                let on = p.m.now.status.on();
                match b {
                    Button::Play if !on => p.control(&Tune::Toggle),
                    Button::Pause if on => p.control(&Tune::Toggle),
                    Button::Next => p.control(&Tune::Next),
                    Button::Previous => p.control(&Tune::Previous),
                    Button::Seek(ms) => p.control(&Tune::Seek(ms as f32)),
                    _ => {}
                }
            }
        }
        wins[i].s.stale |= matches!(&wins[i].tabs, Tabs::Music(p) if p.m.open() != before);
    }

    /// Something else may be playing: tells Windows, takes on its colours, and counts the silence.
    pub(super) fn music_plays(&mut self, i: usize) {
        let hidden = self.wins[i].hidden;
        let Some(p) = self.player(i) else { return };
        if let Some(t) = &mut p.transport
            && let Err(e) = t.tell(&p.m.now)
        {
            crate::log(&format!("telling Windows what plays: {e}"));
        }
        let on = p.m.now.status.on();
        p.silent = if hidden && !on { p.silent.or(Some(Instant::now())) } else { None };
        p.tick_at = (!hidden && on).then(|| p.tick_at.unwrap_or(Instant::now() + TICK));
        if !p.m.now.here && !hidden && p.web.is_some() {
            let far = Instant::now() + if on { FAR } else { FAR_AND_QUIET };
            p.poll_at = Some(p.poll_at.map_or(far, |t| t.min(far)));
        } else {
            p.poll_at = None;
        }
        let new = p.m.now.song.as_ref().and_then(|s| p.covers.tones(&s.cover)).filter(|t| *t != p.m.tones);
        if let Some(t) = new {
            p.m.last_tones = p.m.light();
            p.m.tones = t;
            p.m.dawn.jump(0.0);
            p.m.dawn.target = 1.0;
            self.restyle();
        }
        self.name(i);
    }

    // -- time

    pub(super) fn music_next(&self) -> Option<Instant> {
        let Tabs::Music(p) = &self.wins[self.music_at()?].tabs else { return None };
        let all = [
            p.search_at,
            p.poll_at,
            p.again_at,
            p.tick_at,
            p.late_at,
            p.idle_at,
            p.m.sleep,
            p.m.toast.map(|t| t.1),
            p.silent.map(|t| t + SILENCE),
            p.faceless.map(|t| t + FACELESS),
        ];
        all.into_iter().flatten().min()
    }

    pub(super) fn music_timers(&mut self, now: Instant) {
        let Some(i) = self.music_at() else { return };
        let due = |t: &mut Option<Instant>| t.take_if(|t| *t <= now).is_some();
        let Some(p) = self.player(i) else { return };
        let mut dirty = false;
        if due(&mut p.search_at) {
            let words = p.m.words.trim().to_owned();
            if words.is_empty() {
                p.m.found = None
            } else {
                p.ask(Ask::Search(words))
            }
            dirty = true;
        }
        if due(&mut p.again_at) {
            p.everything();
        }
        if due(&mut p.idle_at) {
            p.rest();
        }
        if due(&mut p.late_at) {
            crate::log("the web player: it never came");
            (p.wish, p.m.now.status) = (None, Status::Paused);
            p.rest();
            p.toast(S::MusicNoSound);
            dirty = true;
        }
        if p.faceless.is_some_and(|t| t + FACELESS <= now) {
            // It will do without.
            (p.m.face.target, p.faceless) = (1.0, None);
            dirty = true;
        }
        if due(&mut p.poll_at) {
            p.ask(Ask::Playing);
            // The next one is set by the answer. Should there be none, there is no network either.
            p.poll_at = Some(now + FAR_AND_QUIET);
        }
        if due(&mut p.tick_at) {
            p.tick_at = Some(now + TICK);
            dirty = true;
        }
        if p.m.toast.is_some_and(|t| t.1 <= now) {
            p.m.toast = None;
            dirty = true;
        }
        if due(&mut p.m.sleep) {
            if p.m.now.status.on() {
                p.control(&Tune::Toggle);
            }
            dirty = true;
        }
        let gone = p.silent.is_some_and(|t| t + SILENCE <= now);
        self.wins[i].s.dirty |= dirty && !self.wins[i].hidden;
        self.wins[i].closing |= gone;
    }

    /// Everything moves on by one frame. Returns whether something still moves.
    pub(super) fn music_steps(&mut self, i: usize, dt: f32) {
        let (still, size) = (self.still, self.wins[i].s.size());
        let wishes = self.cfg.music.clone();
        let cover = wishes.ambience == Ambience::Cover;
        let Some(p) = self.player(i) else { return };
        if p.m.shown.as_ref().map(|s| &s.uri) != p.m.now.song.as_ref().map(|s| &s.uri) {
            p.m.last = std::mem::replace(&mut p.m.shown, p.m.now.song.clone());
            p.m.turn.jump(0.0);
            p.m.turn.target = 1.0;
            let same = matches!((&p.m.shown, &p.m.last), (Some(a), Some(b)) if a.cover == b.cover);
            if !same {
                p.m.face.jump(0.0);
                p.faceless = Some(Instant::now());
            }
        }
        let there = |p: &Player| p.m.shown.as_ref().is_none_or(|s| p.covers.there(&s.cover));
        if p.faceless.is_some_and(|t| t.elapsed() > FACELESS || there(p)) {
            (p.m.face.target, p.faceless) = (1.0, None);
        }
        let l = layout(size, &wishes, p.m.open());
        let (page, side) = p.m.depth.get();
        // The page may have become shorter.
        p.m.scroll.target = p.m.scroll.target.clamp(0.0, (page - l.body.h).max(0.0));
        let room = l.side.map_or(0.0, |r| r.h - if l.slim { 158.0 } else { 222.0 });
        p.m.side_scroll.target = p.m.side_scroll.target.clamp(0.0, (side - room).max(0.0));
        if still {
            p.m.scroll.jump(p.m.scroll.target);
            p.m.side_scroll.jump(p.m.side_scroll.target);
            p.m.dawn.jump(1.0);
            p.m.turn.jump(1.0);
            p.m.face.jump(1.0);
            p.faceless = None;
        }
        p.m.scroll.step(dt);
        p.m.side_scroll.step(dt);
        p.m.turn.step(dt);
        p.m.face.step(dt);
        // The light and the controls change together.
        if p.m.dawn.step(dt) {
            if wishes.accent == "cover" {
                self.restyle();
            }
            self.wins[i].s.stale |= cover;
        }
    }

    pub(super) fn music_moves(&self, i: usize) -> bool {
        let Tabs::Music(p) = &self.wins[i].tabs else { return false };
        !p.m.scroll.settled() || !p.m.side_scroll.settled() || !p.m.dawn.settled() || !p.m.turn.settled() || !p.m.face.settled()
    }

    /// After a frame: what it lacked, and what one will want to see next.
    pub(super) fn music_drawn(&mut self, i: usize) {
        let (size, wishes) = (self.wins[i].s.size(), self.cfg.music.clone());
        let Some(p) = self.player(i) else { return };
        if let Some(w) = &p.web {
            p.covers.fetch(w);
        }
        let place = p.m.place.clone();
        if matches!(place, Place::Own(_) | Place::Open(_)) {
            let end = p.m.scroll.value + layout(size, &wishes, true).body.h;
            if end > p.m.depth.get().0 - 700.0 {
                p.read(&place);
            }
        }
    }

    // -- hands

    pub(super) fn music_pressed(&mut self, i: usize, at: (f32, f32), right: bool) {
        let node = self.wins[i].s.nodes.iter().rev().find(|n| n.rect.contains(at.0, at.1)).cloned();
        let field = node.as_ref().is_some_and(|n| n.role == Role::Field);
        if let Some(p) = self.player(i)
            && !field
        {
            p.m.stop_writing();
        }
        if right {
            // Not a click on what lies under the hand.
            self.wins[i].s.input.pressed = None;
            if let Some(Action::Suite(d)) = node.and_then(|n| n.alt) {
                self.act(i, d);
            }
            return;
        }
        if let Some(Node { id, rect, range: Some((range, on)), .. }) = node {
            self.wins[i].s.input.pressed = Some(id);
            let width = self.cfg.music.side_width;
            if let Some(p) = self.player(i) {
                p.caught = Some(width).filter(|_| id == side_edge());
                // The edge of the library follows the hand over the whole window, from where it was caught.
                let rect = if id == side_edge() { Rect::new(at.0 - range.value, 0.0, range.max, 1.0) } else { rect };
                p.hold = Some(Hold(rect, range, on));
            }
            return self.music_moved(i, at);
        }
        let Some(Node { rect, action: Some(Action::Suite(Do::Music(Tune::Go(Place::Open(uri))))), .. }) = node else { return };
        let Some(p) = self.player(i) else { return };
        // Only in the library itself: a card of a page stays where it is.
        let (first, step) = p.m.rows.get();
        let n = p.m.library.iter().filter(|c| p.m.keep.holds(c)).position(|c| c.uri == uri);
        if n.is_some_and(|n| (rect.y - first - n as f32 * step).abs() < 1.0 && rect.h < step) {
            p.m.carry = Some(Carry { uri, from: at, y: at.1, grab: at.1 - rect.y, on: false });
        }
    }

    /// What is carried takes the place it is over, and the others make room.
    fn music_carries(&mut self, i: usize, at: (f32, f32)) {
        let (size, wishes) = (self.wins[i].s.size(), self.cfg.music.clone());
        let Some(p) = self.player(i) else { return };
        let Some(c) = &mut p.m.carry else { return };
        c.y = at.1;
        c.on |= (at.0 - c.from.0).hypot(at.1 - c.from.1) > 6.0;
        if !c.on {
            return;
        }
        let (first, step) = p.m.rows.get();
        let keep = p.m.keep;
        let kept: Vec<usize> = (0..p.m.library.len()).filter(|n| keep.holds(&p.m.library[*n])).collect();
        let to = (((at.1 - first) / step).max(0.0) as usize).min(kept.len().saturating_sub(1));
        if let Some(from) = kept.iter().position(|n| p.m.library[*n].uri == c.uri)
            && from != to
        {
            let card = p.m.library.remove(kept[from]);
            p.m.library.insert(kept[to], card);
        }
        // Near an end of the list, what is beyond comes into sight.
        if let Some(r) = layout(size, &wishes, p.m.open()).side {
            let foot = r.bottom() - 60.0;
            if at.1 > foot {
                p.m.side_scroll.target += 14.0;
            } else if at.1 < first + p.m.side_scroll.value + step * 0.5 {
                p.m.side_scroll.target -= 14.0;
            }
        }
        // No click any more.
        self.wins[i].s.input.pressed = None;
        self.wins[i].touch();
    }

    pub(super) fn music_moved(&mut self, i: usize, at: (f32, f32)) {
        self.music_carries(i, at);
        let Some(Hold(r, v, on)) = self.player(i).and_then(|p| p.hold.as_ref()) else { return };
        let k = ((at.0 - r.x) / r.w).clamp(0.0, 1.0);
        if let Action::Suite(d) = on(v.min + (v.max - v.min) * k) {
            self.act(i, d);
        }
    }

    pub(super) fn music_released(&mut self, i: usize) {
        if let Some(p) = self.player(i)
            && p.m.carry.take().is_some_and(|c| c.on)
        {
            spotify::arranged(&p.m.library);
        }
        if self.player(i).is_some_and(|p| p.hold.take().is_some()) {
            self.music_let_go(i);
        }
    }

    /// The slider is where it was meant to be.
    fn music_let_go(&mut self, i: usize) {
        let Some(p) = self.player(i) else { return };
        if let Some(ms) = p.m.seek.take() {
            p.control(&Tune::Seek(ms));
        }
        if std::mem::take(&mut p.louder) {
            p.control(&Tune::Volume(p.m.now.volume as f32));
        }
        if !p.unsaved.is_empty() {
            self.music_put(vec![], true);
        }
    }

    pub(super) fn music_wheel(&mut self, i: usize, d: f32) {
        let (at, size, wishes) = (self.wins[i].pointer(), self.wins[i].s.size(), self.cfg.music.clone());
        let Some(p) = self.player(i) else { return };
        let l = layout(size, &wishes, p.m.open());
        if l.side.is_some_and(|r| r.contains(at.0, at.1)) {
            p.m.side_scroll.target -= d * 90.0;
        } else {
            p.m.scroll.target -= d * 110.0;
        }
        self.wins[i].touch();
    }

    /// A screen reader, or the arrows, on something that slides.
    pub(super) fn music_slides(&mut self, i: usize, nid: u64, to: impl Fn(Range) -> f32) -> bool {
        let node = self.wins[i].s.nodes.iter().find(|n| n.id == nid).and_then(|n| n.range);
        let Some((v, on)) = node else { return false };
        if let Action::Suite(d) = on(to(v).clamp(v.min, v.max)) {
            self.act(i, d);
            self.music_let_go(i);
        }
        true
    }

    pub(super) fn music_key(&mut self, i: usize, vk: VIRTUAL_KEY, m: Mods) {
        self.wins[i].touch();
        let page = self.wins[i].s.size().1 - 200.0;
        let input = self.wins[i].s.input.clone();
        let Some(p) = self.player(i) else { return };
        if let Some((what, f)) = &mut p.m.writing {
            let what = *what;
            match vk {
                VK_ESCAPE => p.m.stop_writing(),
                VK_RETURN => {
                    p.m.stop_writing();
                    match what {
                        Writing::Search => p.search_at = Some(Instant::now()),
                        Writing::Client => self.act(i, Do::Music(Tune::SignIn)),
                        Writing::Key => self.act(i, Do::Music(Tune::SaveKey)),
                    }
                    self.wins[i].swallow = true;
                }
                _ if edit(f, vk, m) => self.music_written(i),
                _ => {}
            }
            return;
        }
        let focus = input.focus.filter(|_| input.keyboard);
        let d = match vk {
            VK_LEFT if m.alt => Some(Tune::Travel(-1)),
            VK_RIGHT if m.alt => Some(Tune::Travel(1)),
            VK_LEFT if m.ctrl => Some(Tune::Previous),
            VK_RIGHT if m.ctrl => Some(Tune::Next),
            VK_UP if m.ctrl => Some(Tune::Volume((p.m.now.volume + 5) as f32)),
            VK_DOWN if m.ctrl => Some(Tune::Volume(p.m.now.volume.saturating_sub(5) as f32)),
            VK_B if m.ctrl => Some(Tune::Fold),
            VK_F | VK_L | VK_K if m.ctrl => Some(Tune::Write(Writing::Search)),
            VK_LEFT | VK_RIGHT => {
                let by = if vk == VK_LEFT { -0.05 } else { 0.05 };
                if let Some(n) = focus {
                    self.music_slides(i, n, |v| v.value + (v.max - v.min) * by);
                }
                return;
            }
            VK_TAB => {
                self.wander(i, m.shift, |r| r != Role::Text);
                return;
            }
            VK_RETURN | VK_SPACE if focus.is_some() => {
                self.wins[i].swallow = true;
                let node = self.wins[i].s.nodes.iter().find(|n| Some(n.id) == focus);
                if let Some(Action::Suite(d)) = node.and_then(|n| n.action.clone()) {
                    self.act(i, d);
                }
                return;
            }
            VK_SPACE => Some(Tune::Toggle),
            VK_ESCAPE if matches!(p.m.place, Place::Stage | Place::Look | Place::Queue) => Some(Tune::Travel(-1)),
            VK_DOWN | VK_UP | VK_NEXT | VK_PRIOR | VK_HOME | VK_END => {
                p.m.scroll.target += match vk {
                    VK_DOWN => 90.0,
                    VK_UP => -90.0,
                    VK_NEXT => page,
                    VK_PRIOR => -page,
                    VK_HOME => -1e7,
                    _ => 1e7,
                };
                None
            }
            _ => None,
        };
        if let Some(t) = d {
            self.wins[i].swallow = true;
            self.act(i, Do::Music(t));
        }
    }

    pub(super) fn music_typed(&mut self, i: usize, c: char) {
        let h = self.wins[i].s.hwnd;
        let Some(p) = self.player(i) else { return };
        if p.m.writing.is_none() {
            // The first letter of what one looks for.
            if c.is_control() || !p.m.open() {
                return;
            }
            p.m.words.clear();
            self.act(i, Do::Music(Tune::Write(Writing::Search)));
        }
        let Some((_, f)) = self.player(i).and_then(|p| p.m.writing.as_mut()) else { return };
        write(f, c, h);
        self.music_written(i);
    }

    fn music_written(&mut self, i: usize) {
        self.wins[i].touch();
        let Some(p) = self.player(i) else { return };
        let Some((what, f)) = &p.m.writing else { return };
        match what {
            Writing::Search if f.text != p.m.words => {
                p.m.words = f.text.clone();
                p.search_at = Some(Instant::now() + Duration::from_millis(300));
            }
            Writing::Search => {}
            Writing::Client => p.m.client = f.text.trim().to_owned(),
            Writing::Key => p.m.key = f.text.trim().to_owned(),
        }
    }

    // -- settings

    /// Changes some of the settings of the music, on the screen now, and in the file unless a slider is still held.
    fn music_put(&mut self, new: Vec<(String, Option<Value>)>, now: bool) {
        let Some(i) = self.music_at() else { return };
        let Some(p) = self.player(i) else { return };
        for (key, v) in new {
            p.unsaved.retain(|u| u.0 != key);
            p.unsaved.push((key, v));
        }
        let file = config_dir().join("config.toml");
        let src = std::fs::read_to_string(&file).unwrap_or_default();
        // A file that cannot be read is the user's to fix: never overwrite it.
        let done = Config::parse(&src).and_then(|_| {
            let src = p.unsaved.iter().try_fold(src, |s, (key, v)| config::edit(&s, &format!("music.{key}"), v.clone()))?;
            Ok((Config::parse(&src)?, src))
        });
        match done {
            Ok((c, src)) => {
                if now {
                    p.unsaved.clear();
                    let new = file.with_extension("music");
                    let _ = std::fs::create_dir_all(config_dir());
                    if let Err(e) = std::fs::write(&new, src).and_then(|()| std::fs::rename(&new, &file)) {
                        crate::log(&format!("saving the settings of the music: {e}"));
                    }
                }
                self.cfg.music = c.music;
                self.restyle();
                self.refrost();
            }
            Err(e) => crate::log(&format!("changing a setting of the music: {e}")),
        }
    }

    // -- actions

    fn music_go(&mut self, i: usize, to: Place) {
        let Some(p) = self.player(i) else { return };
        if p.m.place == to {
            p.m.scroll.target = 0.0;
            return;
        }
        let from = std::mem::replace(&mut p.m.place, to.clone());
        if from != Place::Setup {
            p.m.back.push((from, p.m.scroll.value));
            p.m.back.truncate(200);
        }
        p.m.forward.clear();
        p.m.scroll.jump(0.0);
        match &to {
            // What one has heard changes all the time, and what one likes does elsewhere.
            Place::Own(_) => {
                if p.m.lists.get(&to).is_some_and(|l| l.songs.len() <= says::PAGE) {
                    p.m.lists.entry(to.clone()).or_default().waiting = true;
                    let Place::Own(o) = to else { return };
                    p.ask(Ask::Songs(o, 0));
                } else {
                    p.read(&to);
                }
            }
            Place::Open(_) => {
                // It may have failed the last time.
                if p.m.lists.get(&to).is_some_and(|l| l.songs.is_empty() && !l.waiting) {
                    p.m.lists.remove(&to);
                }
                p.read(&to);
            }
            Place::Queue | Place::Stage => p.sing("get_queue", &[("limit", Json::Number(50.0))]),
            _ => {}
        }
    }

    pub(super) fn music_act(&mut self, i: usize, t: Tune) {
        let (h, at, lang, size) = (self.wins[i].s.hwnd, self.wins[i].pointer(), self.lang, self.wins[i].s.size());
        let put = |k: &str, v: Value| vec![(k.to_owned(), Some(v))];
        let side = self.cfg.music.side;
        let Some(p) = self.player(i) else { return };
        let before = p.m.open();
        match t {
            Tune::Go(place) => self.music_go(i, place),
            Tune::Travel(by) => {
                let to = if by < 0 { p.m.back.pop() } else { p.m.forward.pop() };
                if let Some((place, scroll)) = to {
                    let here = (std::mem::replace(&mut p.m.place, place), p.m.scroll.value);
                    if by < 0 {
                        p.m.forward.push(here)
                    } else {
                        p.m.back.push(here)
                    }
                    p.m.scroll.jump(scroll);
                }
            }
            Tune::Keep(k) => {
                p.m.keep = k;
                p.m.side_scroll.jump(0.0);
            }
            Tune::Write(what) => {
                let text = match what {
                    Writing::Search => p.m.words.clone(),
                    Writing::Client => p.m.client.clone(),
                    Writing::Key => p.m.key.clone(),
                };
                if p.m.writing.as_ref().is_none_or(|w| w.0 != what) {
                    let n = text.len();
                    p.m.writing = Some((what, Field::new(text, n)));
                }
                if what == Writing::Search && p.m.place != Place::Search {
                    self.music_go(i, Place::Search);
                }
            }
            Tune::Toggle | Tune::Next | Tune::Previous | Tune::Shuffle | Tune::Again => {
                p.control(&t);
                self.music_plays(i);
            }
            // Heard once the hand lets go.
            Tune::Seek(ms) => p.m.seek = Some(ms),
            Tune::Volume(v) => {
                p.m.now.volume = v.clamp(0.0, 100.0).round() as u32;
                // One hears it change here. Another device is far away: it is only told where the hand stops.
                if p.hold.is_none() || p.ours() {
                    p.control(&t);
                } else {
                    p.louder = true;
                }
            }
            Tune::Mute => {
                let v = if p.m.now.volume > 0 { 0 } else { p.m.before_mute.max(5) };
                p.m.before_mute = p.m.now.volume;
                p.m.now.volume = v;
                p.control(&Tune::Volume(v as f32));
            }
            Tune::Song(from, n) => {
                let Some(s) = p.m.songs(from).get(n).cloned() else { return };
                if p.m.now.song.as_ref().is_some_and(|c| c.uri == s.uri) && p.m.now.status != Status::Idle {
                    p.control(&Tune::Toggle);
                } else if from == From::Next && p.ours() && n < 20 {
                    (0..=n).for_each(|_| p.sing("skip_next", &[]));
                } else {
                    let place = p.m.place.clone();
                    match (from, place) {
                        (From::Page, Place::Open(u)) if says::kind(&u) != "artist" => p.start(u, s.uri),
                        (From::Next, _) if !p.m.now.context.uri.is_empty() => p.start(p.m.now.context.uri.clone(), s.uri),
                        _ => {
                            let first = n.saturating_sub(20);
                            let songs = p.m.songs(from).iter().skip(first).take(100).map(|s| s.uri.clone()).collect();
                            p.start_these(songs, n - first);
                        }
                    }
                }
                self.music_plays(i);
            }
            Tune::All(uri, shuffle) => {
                if p.m.now.shuffle != shuffle {
                    p.control(&Tune::Shuffle);
                }
                if uri.is_empty() {
                    let songs: Vec<String> = p.m.songs(From::Page).iter().take(100).map(|s| s.uri.clone()).collect();
                    let at = if shuffle { spotify::now() as usize % songs.len().max(1) } else { 0 };
                    p.start_these(songs, at);
                } else {
                    let first = if shuffle { p.any_of(&uri) } else { String::new() };
                    p.start(uri, first);
                }
                self.music_plays(i);
            }
            Tune::SongMenu(from, n) => {
                let Some(s) = p.m.songs(from).get(n).cloned() else { return };
                let mut all = vec![
                    Choice::new(S::MusicLike.get(lang), "", Do::Music(Tune::Like(s.uri.clone()))),
                    Choice::new(S::MusicAddQueue.get(lang), "", Do::Music(Tune::Enqueue(s.uri.clone()))),
                    Choice::new(S::MusicAddTo.get(lang), "", Do::Music(Tune::Lists(s.uri.clone()))),
                ];
                all[0].checked = p.m.liked.get(&s.uri) == Some(&true);
                if let (From::Page, Place::Open(list)) = (from, &p.m.place)
                    && p.m.library.iter().any(|c| c.mine && c.uri == *list)
                {
                    all.push(Choice::new(S::MusicRemove.get(lang), "", Do::Music(Tune::RemoveFrom(list.clone(), s.uri.clone()))));
                }
                all.push(Choice::rule());
                let known = |uri: &str| !says::code(uri).is_empty();
                if let Some(a) = s.artists.iter().find(|a| known(&a.uri) && says::kind(&a.uri) == "artist") {
                    all.push(Choice::new(S::MusicGoArtist.get(lang), "", Do::Music(Tune::Go(Place::Open(a.uri.clone())))));
                }
                if known(&s.album.uri) && says::kind(&s.album.uri) == "album" {
                    all.push(Choice::new(S::MusicGoAlbum.get(lang), "", Do::Music(Tune::Go(Place::Open(s.album.uri.clone())))));
                }
                all.push(Choice::new(S::MusicOpenSpotify.get(lang), "", Do::Music(Tune::Link(s.uri))));
                self.wins[i].pop = Some(Pop { at, choices: all });
            }
            Tune::CardMenu(uri) => {
                let kept = p.m.library.iter().find(|c| c.uri == uri);
                let mut all = vec![
                    Choice::new(S::MusicPlay.get(lang), "", Do::Music(Tune::All(uri.clone(), false))),
                    Choice::new(S::MusicShuffle.get(lang), "", Do::Music(Tune::All(uri.clone(), true))),
                    Choice::rule(),
                ];
                if !kept.is_some_and(|c| c.mine) {
                    let mut c = Choice::new(S::MusicKeep.get(lang), "", Do::Music(Tune::Like(uri.clone())));
                    c.checked = kept.is_some();
                    all.push(c);
                }
                all.push(Choice::new(S::MusicOpenSpotify.get(lang), "", Do::Music(Tune::Link(uri))));
                self.wins[i].pop = Some(Pop { at, choices: all });
            }
            Tune::Like(uri) if says::kind(&uri) == "track" || says::kind(&uri) == "episode" => {
                // What stands among the songs one likes is liked, although nobody has asked.
                let sure = p.m.place == Place::Own(Own::Liked) && p.m.songs(From::Page).iter().any(|s| s.uri == uri);
                let on = !p.m.liked.get(&uri).copied().unwrap_or(sure);
                p.m.liked.insert(uri.clone(), on);
                p.order(Order::Like(uri, on));
            }
            Tune::Like(uri) => {
                let on = !p.m.library.iter().any(|c| c.uri == uri);
                if on {
                    let shown = p.m.lists.get(&Place::Open(uri.clone())).and_then(|l| l.card.clone());
                    let found = p.m.found.iter().flat_map(|f| f.1.albums.iter().chain(&f.1.artists).chain(&f.1.playlists));
                    let near = found.chain(p.m.lists.values().flat_map(|l| &l.albums)).chain(&p.m.artists).find(|c| c.uri == uri).cloned();
                    p.m.library.splice(0..0, shown.or(near));
                } else {
                    p.m.library.retain(|c| c.uri != uri);
                }
                p.order(Order::Like(uri, on));
            }
            Tune::Enqueue(uri) => {
                if !p.ours() {
                    p.order(Order::Remote("queue", Some(says::with("", "uri", &uri)[1..].to_owned())));
                } else {
                    p.say("add_to_queue", &[("uri", Json::Text(uri))]);
                }
                p.toast(S::MusicAdded);
            }
            Tune::Lists(song) => {
                // As many as the window is high.
                let most = (((size.1 - 90.0) / 30.0) as usize).saturating_sub(1).clamp(3, 24);
                let mine: Vec<&Card> = p.m.library.iter().filter(|c| c.mine).take(most).collect();
                let mut all = vec![Choice::new(S::MusicNew.get(lang), "", Do::Music(Tune::NewList(Some(song.clone())))), Choice::rule()];
                all.extend(mine.into_iter().map(|c| Choice::new(c.name.clone(), "", Do::Music(Tune::AddTo(c.uri.clone(), song.clone())))));
                self.wins[i].pop = Some(Pop { at, choices: all });
            }
            Tune::AddTo(list, song) => p.order(Order::AddTo(list, song)),
            Tune::RemoveFrom(list, song) => {
                if let Some(l) = p.m.lists.get_mut(&Place::Open(list.clone())) {
                    l.songs.retain(|s| s.uri != song);
                    l.total = l.total.saturating_sub(1);
                }
                p.order(Order::RemoveFrom(list, song));
            }
            Tune::NewList(song) => {
                let name = S::MusicNew.get(lang);
                let n = p.m.library.iter().filter(|c| c.mine && c.name.starts_with(name)).count();
                p.m.keep = Keep::Playlists;
                p.order(Order::NewList(if n > 0 { format!("{name} {}", n + 1) } else { name.into() }, song));
            }
            Tune::Devices => {
                p.ask(Ask::Devices);
                let mut all: Vec<Choice> =
                    p.m.devices
                        .iter()
                        .map(|d| {
                            let ours = d.name == DEVICE;
                            let name = if ours { S::MusicThisPc.get(lang).to_owned() } else { d.name.clone() };
                            let mut c = Choice::new(name, "", Do::Music(Tune::MoveTo(d.id.clone())));
                            c.checked = if ours { p.m.now.here } else { d.active && !p.m.now.here };
                            c
                        })
                        .collect();
                if p.m.engine != Engine::Ready {
                    all.push(Choice::new(S::MusicStepSound.get(lang), "", Do::Music(Tune::Go(Place::Setup))));
                } else if p.device().is_none() {
                    let mut c = Choice::new(S::MusicThisPc.get(lang), "", Do::Music(Tune::MoveTo(String::new())));
                    c.checked = p.m.now.here;
                    all.insert(0, c);
                }
                self.wins[i].pop = Some(Pop { at, choices: all });
            }
            Tune::MoveTo(id) => {
                let ours = id.is_empty() || p.device() == Some(id.as_str());
                p.away = (!ours).then(|| id.clone());
                if ours && p.say("activate", &[]) {
                    return;
                }
                if ours && p.sound == Sound::Web {
                    return p.rouse(Order::MoveTo(String::new()));
                }
                p.order(Order::MoveTo(id));
                if p.m.now.here {
                    p.m.now.here = false;
                }
            }
            Tune::More => {
                let mut all: Vec<Choice> = [15, 30, 60]
                    .map(|m: u32| Choice::new(S::MusicSleepIn.get(lang).replace("{}", &m.to_string()), "", Do::Music(Tune::Sleep(m))))
                    .into();
                if p.m.sleep.is_some() {
                    all.push(Choice::new(S::MusicSleepOff.get(lang), "", Do::Music(Tune::Sleep(0))));
                }
                all.push(Choice::rule());
                all.push(Choice::new(S::MusicStage.get(lang), "", Do::Music(Tune::Go(Place::Stage))));
                all.push(Choice::new(S::MusicQueue.get(lang), "", Do::Music(Tune::Go(Place::Queue))));
                all.push(Choice::new(S::MusicDevices.get(lang), "", Do::Music(Tune::Devices)));
                all.push(Choice::new(S::Appearance.get(lang), "", Do::Music(Tune::Go(Place::Look))));
                self.wins[i].pop = Some(Pop { at, choices: all });
            }
            Tune::Sleep(m) => p.m.sleep = (m > 0).then(|| Instant::now() + Duration::from_secs(m as u64 * 60)),
            Tune::Link(uri) => apps::open(&says::page(&uri).unwrap_or_else(|| "https://open.spotify.com/".into())),
            Tune::Put(key, v) => {
                let held = p.hold.is_some();
                let v = match v {
                    Put::Text(v) => v.into(),
                    // Two decimals are plenty, and keep the file readable.
                    Put::Number(v) => ((v as f64 * 100.0).round() / 100.0).into(),
                    Put::Flag(v) => v.into(),
                };
                self.music_put(put(key, v), !held);
            }
            Tune::Side(x) => {
                let held = p.hold.is_some();
                let (side, width) = side_at(x);
                // Narrower on the way to nothing, it comes back as it was.
                let width = width.or(p.caught);
                let mut sets = put("side", side.key().into());
                sets.extend(width.into_iter().flat_map(|w| put("side_width", f64::from(w).into())));
                self.music_put(sets, !held);
            }
            Tune::Fold => {
                let to = if side == Side::Off { p.folded.unwrap_or_default() } else { Side::Off };
                p.folded = Some(side).filter(|s| *s != Side::Off);
                self.music_put(put("side", to.key().into()), true);
            }
            Tune::Theme(n) => {
                let sets = LOOKS[n].sets.iter().map(|(key, v)| {
                    let v = v.map(|v| match v {
                        Set::Number(v) => ((v as f64 * 100.0).round() / 100.0).into(),
                        Set::Text(v) => v.into(),
                    });
                    ((*key).to_owned(), v)
                });
                self.music_put(sets.collect(), true);
            }
            Tune::Kind(recipe) => {
                let mut numbers = recipe.into_iter().flatten();
                // The colour is another matter, unless one goes back to that of the others.
                let knobs = Knob::ALL.iter().filter(|k| **k != Knob::TintColor || recipe.is_none());
                let sets = knobs.map(|k| {
                    let v = if *k == Knob::TintColor { None } else { numbers.next() };
                    (format!("glass.{}", k.key()), v.map(|v| (f64::from((v * 100.0).round()) / 100.0).into()))
                });
                self.music_put(sets.collect(), true);
            }
            Tune::Settings => crate::sys::suite::settings(),
            Tune::Row(r) => {
                let mut rows: Vec<Row> = self.cfg.music.rows.clone();
                match rows.iter().position(|x| *x == r) {
                    Some(n) => drop(rows.remove(n)),
                    None => rows.push(r),
                }
                let all: toml_edit::Array = rows.iter().map(|r| r.key()).collect();
                self.music_put(put("rows", all.into()), true);
            }

            Tune::Dashboard => apps::open(says::DASHBOARD),
            Tune::GetPlayer => apps::open(says::DOWNLOADS),
            Tune::GetKey => apps::open(says::KEYS),
            Tune::OpenSpotify => apps::open("spotify:"),
            Tune::Sound(v) => {
                p.sound = v;
                p.m.trouble = None;
                p.start_engine();
                self.music_put(put("sound", v.key().into()), true);
            }
            Tune::OtherApp => {
                p.m.trouble = None;
                p.m.client.clear();
            }
            Tune::CopyReturn => {
                clipboard::set_text(h, says::RETURN);
                p.toast(S::MusicCopied);
            }
            Tune::SignIn => {
                p.m.stop_writing();
                let client = p.m.client.trim().to_owned();
                if !says::is_client(&client) {
                    p.m.trouble = Some(S::MusicBadId);
                    return;
                }
                p.m.trouble = None;
                p.leaving = spotify::sign_in(&client, lang, p.tell.clone());
                p.m.account = if p.leaving.is_some() { Account::Leaving } else { Account::Out };
                self.music_put(put("client_id", client.into()), true);
            }
            Tune::SignOut => {
                spotify::forget();
                p.rest();
                hidden::forget();
                (p.web, p.soloist, p.transport) = (None, None, None);
                // The player has an account too: it forgets it as well, and its key with it.
                soloist::forget();
                let (client, volume) = (std::mem::take(&mut p.m.client), p.m.now.volume);
                p.m = Music { place: Place::Setup, client, ..Music::default() };
                p.m.now.volume = volume;
                p.start_engine();
                let Self { wins, p: painter, .. } = self;
                if let Tabs::Music(p) = &mut wins[i].tabs {
                    p.covers.clear(&mut painter.icons);
                }
                self.restyle();
            }
            Tune::Install => {
                p.m.trouble = None;
                p.install();
            }
            Tune::SaveKey => {
                p.m.stop_writing();
                let key = std::mem::take(&mut p.m.key);
                p.m.trouble = None;
                let tell = p.tell.clone();
                std::thread::spawn(move || tell.say(Told::Keyed(soloist::save_key(&key))));
            }
            Tune::Restart => {
                p.m.trouble = None;
                p.start_engine();
            }
        }
        // The library and the player come with the account.
        let after = self.player(i).is_some_and(|p| p.m.open());
        self.wins[i].s.stale |= before != after;
    }
}
