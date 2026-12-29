//! An account at Spotify. The user signs in in their own browser: we never see the password, only a key, which Windows encrypts
//! for this user on this computer. The sound is made by Soloist, the player of Spotify itself. See `soloist.rs`.
//!
//! Everything here happens away from the interface, on threads that sleep until they are asked something.

pub mod hidden;
pub mod soloist;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use oedess_core::json::Json;
use oedess_core::outlook::{Trouble, base64, tokens};
use oedess_core::spotify::{self as says, Card, Device, Found, Now, Part, Said, Song};
use oedess_core::text::Lang;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use super::outlook::{seal, secret, sha256, unseal, wait};
use super::{apps, http, local_dir};
use crate::gfx::image;
use soloist::Engine;

/// Nobody has this many playlists.
const MANY: usize = 1000;
/// No longer than that for one answer, or one picture.
const MOST: usize = 8 << 20;

/// The time, as Spotify counts it.
pub fn now() -> f64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

/// Lists that are not one thing of Spotify, but the user's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Own {
    Liked,
    Recent,
    TopSongs,
}

/// Something to find out.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Who has signed in, then all that they keep.
    Library,
    TopArtists,
    Songs(Own, usize),
    /// A playlist, an album or an artist, from this song on.
    Open(String, usize),
    Search(String),
    /// Which of these are among the songs one likes.
    Liked(Vec<String>),
    Devices,
    /// What plays, wherever that is.
    Playing,
}

/// Something to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    Like(String, bool),
    /// In a list, this song first, on that device.
    Play {
        context: String,
        song: String,
        device: String,
    },
    PlayThese {
        songs: Vec<String>,
        at: usize,
        device: String,
    },
    MoveTo(String),
    /// Of a device that is not ours: `pause`, `next`...
    Remote(&'static str, Option<String>),
    AddTo(String, String),
    RemoveFrom(String, String),
    NewList(String, Option<String>),
}

pub enum Told {
    /// Signed in, or not, and why.
    Account(Result<String, Trouble>),
    Library(Vec<Card>),
    TopArtists(Vec<Card>),
    Songs(Own, usize, Part<Song>),
    Opened(String, usize, Option<Card>, Part<Song>),
    /// The records of an artist.
    Albums(String, Vec<Card>),
    Found(String, Found),
    Liked(Vec<(String, bool)>),
    Devices(Vec<Device>),
    Playing(Option<Now>),
    /// Something could not be read.
    Missing(Ask, Trouble),
    /// Something could not be done.
    Undone(Order, Trouble),
    /// A list has changed: it has to be read again.
    Changed(String),
    /// A picture, as wide as was wanted.
    Cover(String, usize, Option<Vec<u8>>),
    Engine(Engine),
    /// What Spotify calls our own player.
    Device(String),
    /// The web player wants the key of the hour.
    KeyWanted,
    Key(String),
    /// The account does not go as far as the sound, or no longer opens.
    SignAgain,
    NoPremium,
    Said(Said),
    /// What was downloaded has been put in its place, or not.
    Installed(Result<(), soloist::Refusal>),
    /// The player has taken the key, or not.
    Keyed(bool),
    /// A button of the keyboard, or of the bar.
    Button(super::transport::Button),
}

/// How anything here speaks to the window.
#[derive(Clone)]
pub struct Tell {
    tx: Sender<Told>,
    window: isize,
    message: u32,
}

impl Tell {
    pub fn new(window: HWND, message: u32) -> (Self, Receiver<Told>) {
        let (tx, rx) = channel();
        (Self { tx, window: window.0 as isize, message }, rx)
    }

    pub fn say(&self, t: Told) -> bool {
        let ok = self.tx.send(t).is_ok();
        let _ = unsafe { PostMessageW(Some(HWND(self.window as _)), self.message, WPARAM(0), LPARAM(0)) };
        ok
    }
}

/// The Spotify of the tests, that has never left this computer.
#[cfg(test)]
pub static FAKE: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// The key to the account, and the one for the hour. One of the two threads gets a new one, and the other waits for it.
struct Keys {
    client: String,
    api: String,
    token: String,
    file: PathBuf,
    hour: Mutex<Option<(String, Instant)>>,
}

impl Keys {
    fn at(client: &str) -> Self {
        let file = local_dir().join("spotify.key");
        let (api, token) = (says::API.to_owned(), says::TOKEN.to_owned());
        #[cfg(test)]
        let (api, token) = FAKE.get().map_or((api, token), |f| (f.clone(), format!("{f}token")));
        Self { client: client.into(), api, token, file, hour: Mutex::new(None) }
    }

    fn shelf(&self) -> Shelf {
        Shelf(self.file.with_file_name("spotify"))
    }

    fn keep(&self, refresh: &str) -> Option<()> {
        let sealed = seal(refresh.as_bytes())?;
        std::fs::create_dir_all(self.file.parent()?).ok()?;
        // Never half of it.
        let new = self.file.with_extension("new");
        std::fs::write(&new, sealed).and_then(|()| std::fs::rename(&new, &self.file)).ok()
    }

    fn access(&self, line: &http::Client) -> Result<String, Trouble> {
        let mut hour = self.hour.lock().map_err(|_| Trouble::Failed)?;
        if let Some((key, _)) = hour.as_ref().filter(|h| h.1 > Instant::now()) {
            return Ok(key.clone());
        }
        let refresh = std::fs::read(&self.file).ok().and_then(|b| String::from_utf8(unseal(&b)?).ok()).ok_or(Trouble::Again)?;
        let t = self.exchange(line, &says::renew(&self.client, &refresh))?;
        if let Some(r) = &t.refresh {
            // Should this fail, the one we have still works.
            let _ = self.keep(r);
        }
        Ok(hour.insert((t.access, Instant::now() + Duration::from_secs(50 * 60))).0.clone())
    }

    fn exchange(&self, line: &http::Client, body: &str) -> Result<oedess_core::outlook::Tokens, Trouble> {
        let form = "Content-Type: application/x-www-form-urlencoded\r\n";
        let a = line.send("POST", &self.token, form, Some(body), 1 << 18).ok_or(Trouble::Offline)?;
        let text = String::from_utf8_lossy(&a.body);
        let t = tokens(&text).map_err(|e| e.0)?;
        if says::plays(&text) { Ok(t) } else { Err(Trouble::Again) }
    }

    /// One question to the Web API.
    fn ask(&self, line: &http::Client, verb: &str, path: &str, body: Option<&str>) -> Result<String, Trouble> {
        for last in [false, true] {
            let mut head = format!("Authorization: Bearer {}\r\n", self.access(line)?);
            if body.is_some() {
                head += "Content-Type: application/json\r\n";
            }
            // Spotify wants to be told that there is nothing to read.
            let body = body.or((verb != "GET").then_some(""));
            let a = line.send(verb, &format!("{}{path}", self.api), &head, body, MOST).ok_or(Trouble::Offline)?;
            match a.status {
                200..300 => return Ok(String::from_utf8_lossy(&a.body).into_owned()),
                401 if !last => *self.hour.lock().map_err(|_| Trouble::Failed)? = None,
                401 => return Err(Trouble::Again),
                403 => return Err(Trouble::Approval),
                // Too many questions: it says how long to be quiet.
                429 if !last && a.after.unwrap_or(1) <= 8 => std::thread::sleep(Duration::from_secs(a.after.unwrap_or(1).max(1) as u64)),
                429 | 500.. => return Err(Trouble::Offline),
                s => {
                    crate::log(&format!("Spotify: {s} for {verb} {}", path.split('?').next().unwrap_or_default()));
                    return Err(Trouble::Failed);
                }
            }
        }
        Err(Trouble::Offline)
    }
}

/// As if somebody had.
#[cfg(test)]
pub fn sign_in_for_a_test() {
    Keys::at("").keep("first").unwrap();
}

/// Somebody has signed in on this computer.
pub fn known() -> bool {
    local_dir().join("spotify.key").is_file()
}

fn order_file() -> PathBuf {
    local_dir().join("library.txt")
}

/// The library in the order it was put in by hand, which Spotify knows nothing about. What is new comes first.
pub fn arrange(all: &mut [Card]) {
    let order = std::fs::read_to_string(order_file()).unwrap_or_default();
    let at: HashMap<&str, usize> = order.lines().enumerate().map(|(n, u)| (u, n + 1)).collect();
    all.sort_by_key(|c| at.get(c.uri.as_str()).copied().unwrap_or(0));
}

/// Writes that order down, with what is not there today.
pub fn arranged(all: &[Card]) {
    let old = std::fs::read_to_string(order_file()).unwrap_or_default();
    let mut lines: Vec<&str> = all.iter().map(|c| c.uri.as_str()).collect();
    let gone: Vec<&str> = old.lines().filter(|u| !lines.contains(u)).collect();
    lines.extend(gone);
    let _ = std::fs::create_dir_all(local_dir());
    if let Err(e) = std::fs::write(order_file(), lines.join("\n")) {
        crate::log(&format!("keeping the order of the library: {e}"));
    }
}

pub fn forget() {
    let _ = std::fs::remove_file(local_dir().join("spotify.key"));
    let _ = std::fs::remove_file(order_file());
    let _ = std::fs::remove_dir_all(local_dir().join("spotify"));
}

/// Opens the page of Spotify, and waits for the user to come back from it. Dropped, it is given up.
pub struct SignIn(Arc<AtomicBool>);

impl Drop for SignIn {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

pub fn sign_in(client: &str, lang: Lang, tell: Tell) -> Option<SignIn> {
    // Only this computer can knock here.
    let door = TcpListener::bind(("127.0.0.1", 0)).ok()?;
    let port = door.local_addr().ok()?.port();
    let (state, verifier) = (secret()?, secret()?);
    apps::open(&says::sign_in(client, port, &state, &base64(&sha256(verifier.as_bytes())?)));
    let (stop, keys) = (Arc::new(AtomicBool::new(false)), Keys::at(client));
    let stopped = stop.clone();
    std::thread::spawn(move || {
        let done = || {
            let code = wait(&door, &state, lang, &stopped)?;
            let line = http::Client::new().ok_or(Trouble::Failed)?;
            let t = keys.exchange(&line, &says::first(&keys.client, port, &code, &verifier))?;
            if stopped.load(Ordering::Acquire) {
                return Err(Trouble::Refused);
            }
            keys.keep(t.refresh.as_deref().ok_or(Trouble::Failed)?).ok_or(Trouble::Failed)
        };
        let done = done();
        if !stopped.load(Ordering::Acquire) {
            tell.say(Told::Account(done.map(|()| String::new())));
        }
    });
    Some(SignIn(stop))
}

/// The account of whoever has signed in.
pub struct Web {
    keys: Arc<Keys>,
    eyes: Sender<Ask>,
    hands: Sender<Order>,
    covers: Sender<(String, usize)>,
}

impl Web {
    pub fn start(client: &str, tell: &Tell) -> Self {
        Self::with(Arc::new(Keys::at(client)), tell)
    }

    fn with(keys: Arc<Keys>, tell: &Tell) -> Self {
        let (eyes, asked) = channel();
        let (hands, told) = channel();
        let (covers, wanted) = channel();
        let (k, t) = (keys.clone(), tell.clone());
        std::thread::spawn(move || look(&k, &asked, &t));
        let (k, t) = (keys.clone(), tell.clone());
        std::thread::spawn(move || act(&k, &told, &t));
        // Two are enough: they are small, and one line each does for all of them.
        let wanted = Arc::new(Mutex::new(wanted));
        for _ in 0..2 {
            let (wanted, shelf, tell) = (wanted.clone(), keys.shelf(), tell.clone());
            std::thread::spawn(move || fetch(&wanted, &shelf, &tell));
        }
        Self { keys, eyes, hands, covers }
    }

    /// The key of the hour, for the player. It does not wait for its turn: there is no sound without it.
    pub fn key(&self, tell: &Tell) {
        let (keys, tell) = (self.keys.clone(), tell.clone());
        std::thread::spawn(move || {
            for wait in [0, 2, 5, 10] {
                std::thread::sleep(Duration::from_secs(wait));
                let answer = match http::Client::new().ok_or(Trouble::Offline).and_then(|l| keys.access(&l)) {
                    Ok(k) => Told::Key(k),
                    Err(Trouble::Offline) => continue,
                    Err(_) => Told::SignAgain,
                };
                tell.say(answer);
                return;
            }
        });
    }

    pub fn ask(&self, a: Ask) {
        let _ = self.eyes.send(a);
    }

    pub fn order(&self, o: Order) {
        let _ = self.hands.send(o);
    }

    pub fn cover(&self, url: &str, side: usize) {
        let _ = self.covers.send((url.into(), side));
    }
}

/// What was read before, in a folder: pages of the Web API, and covers.
#[derive(Clone)]
struct Shelf(PathBuf);

/// About two thousand covers.
const ROOM: u64 = 48 << 20;

impl Shelf {
    fn at(&self, what: &str) -> PathBuf {
        let mut h = DefaultHasher::new();
        what.hash(&mut h);
        self.0.join(format!("{:016x}", h.finish()))
    }

    /// Should it fail, it is read again next time.
    fn keep(&self, what: &str, bytes: &[u8]) {
        let _ = std::fs::create_dir_all(&self.0).and_then(|()| std::fs::write(self.at(what), bytes));
    }

    fn drop(&self, what: &str) {
        let _ = std::fs::remove_file(self.at(what));
    }

    /// The oldest make room.
    fn tidy(&self) {
        let Ok(all) = std::fs::read_dir(&self.0) else { return };
        let mut all: Vec<_> = all.flatten().filter_map(|f| Some((f.metadata().ok()?, f.path()))).collect();
        all.sort_by_key(|(m, _)| std::cmp::Reverse(m.modified().ok()));
        let mut sum = 0;
        for (m, path) in all {
            sum += m.len();
            if sum > ROOM {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

fn fetch(wanted: &Mutex<Receiver<(String, usize)>>, shelf: &Shelf, tell: &Tell) {
    let com = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) }.is_ok();
    let line = http::Client::new();
    loop {
        let next = wanted.lock().ok().and_then(|w| w.recv().ok());
        let Some((url, side)) = next else { break };
        let picture = |b: &[u8]| Some(image::decode(b, side as u32).ok()?.px);
        let px = std::fs::read(shelf.at(&url)).ok().and_then(|b| picture(&b)).or_else(|| {
            let a = line.as_ref()?.send("GET", &url, "", None, MOST).filter(|a| a.status == 200)?;
            let px = picture(&a.body)?;
            shelf.keep(&url, &a.body);
            Some(px)
        });
        if !tell.say(Told::Cover(url, side, px)) {
            break;
        }
    }
    if com {
        unsafe { windows::Win32::System::Com::CoUninitialize() };
    }
}

fn look(keys: &Keys, asked: &Receiver<Ask>, tell: &Tell) {
    let Some(line) = http::Client::new() else { return };
    let mut me = String::new();
    let mut late: Vec<Ask> = Vec::new();
    let shelf = keys.shelf();
    shelf.tidy();
    loop {
        if late.is_empty() {
            let Ok(a) = asked.recv() else { return };
            late.push(a);
        }
        late.extend(asked.try_iter());
        // Somebody who is still writing no longer wants what they had written before.
        if let Some(n) = late.iter().rposition(|a| matches!(a, Ask::Search(_))) {
            let mut i = 0;
            late.retain(|a| {
                i += 1;
                i > n || !matches!(a, Ask::Search(_))
            });
        }
        let a = late.remove(0);
        // What was there last time is there at once, and only what has changed since comes after it.
        let keeps = matches!(a, Ask::Library | Ask::TopArtists | Ask::Songs(_, 0) | Ask::Open(_, 0));
        let late = RefCell::new(Vec::new());
        let old = |path: &str| std::fs::read_to_string(shelf.at(path)).map_err(|_| Trouble::Failed);
        let known = keeps && answer(&a, &mut me, &old, &|t| late.borrow_mut().push(t)).is_ok();
        let all = late.take();
        if known {
            for t in all {
                tell.say(t);
            }
        }
        let same = Cell::new(true);
        let new = |path: &str| {
            let t = keys.ask(&line, "GET", path, None)?;
            if keeps && old(path).ok().as_ref() != Some(&t) {
                same.set(false);
                shelf.keep(path, t.as_bytes());
            }
            Ok(t)
        };
        let done = answer(&a, &mut me, &new, &|t| {
            if known {
                late.borrow_mut().push(t);
            } else {
                tell.say(t);
            }
        });
        let there = match done {
            Ok(()) if known && !same.get() => late.take().into_iter().all(|t| tell.say(t)),
            Ok(()) => true,
            Err(t) => tell.say(Told::Missing(a, t)),
        };
        if !there {
            return;
        }
    }
}

/// How a page of the Web API is read: from there, or from what is left of the last time.
type Get<'a> = &'a dyn Fn(&str) -> Result<String, Trouble>;

fn answer(a: &Ask, me: &mut String, get: Get, tell: &dyn Fn(Told)) -> Result<(), Trouble> {
    let odd = Trouble::Failed;
    let page = says::PAGE;
    match a {
        Ask::Library => {
            let (id, name) = says::person(&get("me")?).ok_or(odd)?;
            *me = id;
            tell(Told::Account(Ok(name)));
            let mut all = Vec::new();
            for path in ["me/playlists", "me/albums"] {
                let mut from = 0;
                while from < MANY {
                    let p = says::cards(&get(&format!("{path}?limit={page}&offset={from}"))?, me).ok_or(odd)?;
                    from += page;
                    all.extend(p.all);
                    // What one has first is there to be seen at once.
                    if from == page {
                        tell(Told::Library(all.clone()));
                    }
                    if from >= p.total {
                        break;
                    }
                }
            }
            all.extend(says::cards(&get(&format!("me/following?type=artist&limit={page}"))?, me).ok_or(odd)?.all);
            tell(Told::Library(all));
        }
        Ask::TopArtists => {
            let p = says::cards(&get("me/top/artists?limit=20&time_range=short_term")?, me).ok_or(odd)?;
            tell(Told::TopArtists(p.all));
        }
        Ask::Songs(own, from) => {
            let path = match own {
                Own::Liked => format!("me/tracks?limit={page}&offset={from}"),
                Own::Recent => format!("me/player/recently-played?limit={page}"),
                Own::TopSongs => format!("me/top/tracks?limit={page}&time_range=short_term"),
            };
            let mut p = says::songs(&get(&path)?).ok_or(odd)?;
            if *own == Own::Recent {
                // The same one five times in a row is one song.
                let mut seen = std::collections::HashSet::new();
                p.all.retain(|s| seen.insert(s.uri.clone()));
                (p.total, p.read) = (p.all.len(), p.all.len());
            }
            tell(Told::Songs(*own, *from, p));
        }
        Ask::Open(uri, from) => open(uri, *from, me, get, tell)?,
        Ask::Search(words) => {
            let f = says::found(&get(&says::search(words))?, me).ok_or(odd)?;
            tell(Told::Found(words.clone(), f));
        }
        Ask::Liked(uris) => {
            for some in uris.chunks(40) {
                let j = Json::parse(&get(&says::with("me/library/contains", "uris", &some.join(",")))?).ok_or(odd)?;
                let yes = j.list().iter().map(|b| *b == Json::Bool(true));
                tell(Told::Liked(some.iter().cloned().zip(yes).collect()));
            }
        }
        Ask::Devices => {
            tell(Told::Devices(says::devices(&get("me/player/devices")?).ok_or(odd)?));
        }
        Ask::Playing => {
            // Nothing at all is said when nothing plays.
            tell(Told::Playing(says::elsewhere(&get("me/player")?, now())));
        }
    }
    Ok(())
}

fn open(uri: &str, from: usize, me: &str, get: Get, tell: &dyn Fn(Told)) -> Result<(), Trouble> {
    let (id, odd, page) = (says::code(uri), Trouble::Failed, says::PAGE);
    if id.is_empty() {
        return Err(odd);
    }
    match says::kind(uri) {
        "artist" => {
            let (c, _) = says::whole(&get(&format!("artists/{id}"))?, me).ok_or(odd)?;
            let name = c.name.clone();
            // Spotify no longer says which of their songs are played most: the best that is left is what a search finds.
            let f = says::found(&get(&says::search(&format!("artist:\"{name}\"")))?, me).ok_or(odd)?;
            let all: Vec<Song> = f.songs.into_iter().filter(|s| s.artists.iter().any(|a| a.uri == uri)).collect();
            let total = all.len();
            tell(Told::Opened(uri.into(), 0, Some(c), Part { all, total, read: total }));
            let albums = says::cards(&get(&format!("artists/{id}/albums?include_groups=album,single"))?, me).ok_or(odd)?;
            tell(Told::Albums(uri.into(), albums.all));
        }
        k @ ("playlist" | "album") => {
            let many = if k == "playlist" { "items" } else { "tracks" };
            let head = if from == 0 { Some(says::whole(&get(&format!("{k}s/{id}"))?, me).ok_or(odd)?) } else { None };
            // An album brings its songs with it, and a playlist only does so when it is one's own.
            let (card, songs) = head.map_or((None, None), |(c, s)| (Some(c), Some(s).filter(|s| !s.all.is_empty())));
            let songs = match songs {
                Some(s) => s,
                None => says::songs(&get(&format!("{k}s/{id}/{many}?limit={page}&offset={from}"))?).ok_or(odd)?,
            };
            tell(Told::Opened(uri.into(), from, card, songs));
        }
        _ => return Err(odd),
    }
    Ok(())
}

fn act(keys: &Keys, told: &Receiver<Order>, tell: &Tell) {
    let Some(line) = http::Client::new() else { return };
    while let Ok(o) = told.recv() {
        if let Err(t) = obey(keys, &line, &o, tell)
            && !tell.say(Told::Undone(o, t))
        {
            return;
        }
    }
}

fn obey(keys: &Keys, line: &http::Client, o: &Order, tell: &Tell) -> Result<(), Trouble> {
    let send = |verb: &str, path: &str, body: Option<&str>| keys.ask(line, verb, path, body);
    // One that has only just come may not be known everywhere yet.
    let start = |path: &str, body: &str| match send("PUT", path, Some(body)) {
        Err(Trouble::Failed) if path.contains("device_id=") => {
            std::thread::sleep(Duration::from_millis(1200));
            send("PUT", path, Some(body))
        }
        r => r,
    };
    let on = |path: &str, device: &str| if device.is_empty() { path.to_owned() } else { says::with(path, "device_id", device) };
    match o {
        Order::Like(uri, on) => {
            let verb = if *on { "PUT" } else { "DELETE" };
            send(verb, &says::with("me/library", "uris", uri), None)?;
        }
        Order::Play { context, song, device } => {
            start(&on("me/player/play", device), &says::play(context, song))?;
        }
        Order::PlayThese { songs, at, device } => {
            start(&on("me/player/play", device), &says::play_these(songs, *at))?;
        }
        Order::MoveTo(device) => {
            let id = Json::Text(device.clone());
            send("PUT", "me/player", Some(&format!("{{\"device_ids\":[{id}],\"play\":true}}")))?;
            std::thread::sleep(Duration::from_millis(600));
            tell.say(Told::Changed(String::new()));
        }
        Order::Remote(what, more) => {
            let verb = if matches!(*what, "next" | "previous" | "queue") { "POST" } else { "PUT" };
            let path = match more {
                Some(m) => format!("me/player/{what}?{m}"),
                None => format!("me/player/{what}"),
            };
            send(verb, &path, None)?;
            // It takes them a moment to do it, and to say so.
            std::thread::sleep(Duration::from_millis(300));
            tell.say(Told::Changed(String::new()));
        }
        Order::AddTo(list, song) => {
            let song = Json::Text(song.clone());
            send("POST", &format!("playlists/{}/items", says::code(list)), Some(&format!("{{\"uris\":[{song}]}}")))?;
            keys.shelf().drop(&format!("playlists/{}", says::code(list)));
            tell.say(Told::Changed(list.clone()));
        }
        Order::RemoveFrom(list, song) => {
            let song = Json::Text(song.clone());
            send("DELETE", &format!("playlists/{}/items", says::code(list)), Some(&format!("{{\"items\":[{{\"uri\":{song}}}]}}")))?;
            keys.shelf().drop(&format!("playlists/{}", says::code(list)));
            tell.say(Told::Changed(list.clone()));
        }
        Order::NewList(name, song) => {
            let made = send("POST", "me/playlists", Some(&format!("{{\"name\":{},\"public\":false}}", Json::Text(name.clone()))))?;
            let (card, _) = says::whole(&made, "").ok_or(Trouble::Failed)?;
            if let Some(s) = song {
                let s = Json::Text(s.clone());
                send("POST", &format!("playlists/{}/items", says::code(&card.uri)), Some(&format!("{{\"uris\":[{s}]}}")))?;
            }
            tell.say(Told::Changed("library".into()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// A Spotify of our own: what it was asked, and what it answers to each in turn.
    fn server(answers: Vec<(u16, &'static str)>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let door = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let at = format!("http://127.0.0.1:{}/", door.local_addr().unwrap().port());
        let h = std::thread::spawn(move || {
            let mut asked = Vec::new();
            for (status, body) in answers {
                let (mut s, _) = door.accept().unwrap();
                let (mut all, mut part) = (Vec::new(), [0u8; 4096]);
                let whole = |all: &[u8]| {
                    let t = String::from_utf8_lossy(all).into_owned();
                    let (head, rest) = t.split_once("\r\n\r\n")?;
                    let n =
                        head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ").map(|n| n.parse::<usize>().unwrap()));
                    (rest.len() >= n.unwrap_or(0)).then_some(t.clone())
                };
                let t = loop {
                    let n = s.read(&mut part).unwrap();
                    all.extend_from_slice(&part[..n]);
                    if let Some(t) = whole(&all) {
                        break t;
                    }
                };
                asked.push(t);
                let more = if status == 429 { "Retry-After: 1\r\n" } else { "" };
                write!(s, "HTTP/1.1 {status} x\r\n{more}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
            asked
        });
        (at, h)
    }

    fn keys(at: &str, name: &str) -> Keys {
        let dir = std::env::temp_dir().join(format!("oedess-spotify-{name}-{}", std::process::id()));
        let k = Keys { client: "a".repeat(32), api: at.into(), token: format!("{at}token"), file: dir.join("k"), hour: Mutex::new(None) };
        k.keep("first").unwrap();
        k
    }

    fn heard(rx: &Receiver<Told>) -> Told {
        rx.recv_timeout(Duration::from_secs(10)).unwrap()
    }

    #[test]
    fn the_key_is_renewed_when_it_no_longer_opens() {
        let (at, h) = server(vec![
            (200, r#"{"access_token":"one","refresh_token":"second"}"#),
            (401, "{}"),
            (200, r#"{"access_token":"two"}"#),
            (200, r#"{"items":[],"total":0}"#),
        ]);
        let k = keys(&at, "renew");
        let line = http::Client::new().unwrap();
        assert_eq!(k.ask(&line, "GET", "me/tracks", None).unwrap(), r#"{"items":[],"total":0}"#);
        let asked = h.join().unwrap();
        assert!(asked[0].starts_with("POST /token") && asked[0].contains("refresh_token=first"));
        assert!(asked[1].contains("Bearer one") && asked[2].contains("refresh_token=second") && asked[3].contains("Bearer two"));
        // Nobody reads it in the file.
        assert!(!String::from_utf8_lossy(&std::fs::read(&k.file).unwrap()).contains("second"));
        let _ = std::fs::remove_dir_all(k.file.parent().unwrap());
    }

    #[test]
    fn a_song_of_a_list_is_played_on_our_own_device() {
        let (at, h) = server(vec![(200, r#"{"access_token":"k"}"#), (204, ""), (429, ""), (200, ""), (403, "{}")]);
        let k = Arc::new(keys(&at, "play"));
        let (tell, rx) = Tell::new(HWND::default(), 0);
        let web = Web::with(k.clone(), &tell);
        web.order(Order::Play { context: "spotify:album:a".into(), song: "spotify:track:b".into(), device: "pc".into() });
        web.order(Order::Like("spotify:track:b".into(), true));
        web.order(Order::AddTo("spotify:playlist:p".into(), "spotify:track:b".into()));
        assert!(matches!(heard(&rx), Told::Undone(Order::AddTo(..), Trouble::Approval)));
        let asked = h.join().unwrap();
        assert!(asked[1].starts_with("PUT /me/player/play?device_id=pc ") && asked[1].ends_with(r#""offset":{"uri":"spotify:track:b"}}"#));
        // Told to wait, it waits, and asks again.
        assert!(asked[2].starts_with("PUT /me/library?uris=spotify%3Atrack%3Ab ") && asked[2] == asked[3]);
        assert!(asked[4].starts_with("POST /playlists/p/items ") && asked[4].ends_with(r#"{"uris":["spotify:track:b"]}"#));
        let _ = std::fs::remove_dir_all(k.file.parent().unwrap());
    }

    #[test]
    fn a_library_comes_in_pieces() {
        let list = r#"{"items":[{"uri":"spotify:playlist:p1","name":"Matin","owner":{"id":"u1"}}],"total":1}"#;
        let (at, h) = server(vec![
            (200, r#"{"access_token":"k"}"#),
            (200, r#"{"id":"u1","display_name":"Ada"}"#),
            (200, list),
            (200, r#"{"items":[{"album":{"uri":"spotify:album:a1","name":"Suite"}}],"total":1}"#),
            (200, r#"{"artists":{"items":[{"uri":"spotify:artist:d1","name":"Debussy"}],"total":1}}"#),
        ]);
        let k = Arc::new(keys(&at, "library"));
        let (tell, rx) = Tell::new(HWND::default(), 0);
        let web = Web::with(k.clone(), &tell);
        web.ask(Ask::Library);
        assert!(matches!(heard(&rx), Told::Account(Ok(n)) if n == "Ada"));
        let last = loop {
            if let Told::Library(l) = heard(&rx)
                && l.len() == 3
            {
                break l;
            }
        };
        assert_eq!(last.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Matin", "Suite", "Debussy"]);
        assert!(last[0].mine);
        assert!(h.join().unwrap()[4].starts_with("GET /me/following?type=artist"));
        // Next time it is there before anybody has answered, and even if nobody does.
        let (tell, rx) = Tell::new(HWND::default(), 0);
        let web = Web::with(k.clone(), &tell);
        web.ask(Ask::Library);
        assert!(matches!(heard(&rx), Told::Account(Ok(n)) if n == "Ada"));
        let end = std::iter::from_fn(|| Some(heard(&rx))).find(|t| !matches!(t, Told::Library(l) if l.len() < 3));
        assert!(matches!(end, Some(Told::Library(l)) if l == last));
        let _ = std::fs::remove_dir_all(k.file.parent().unwrap());
    }
}
