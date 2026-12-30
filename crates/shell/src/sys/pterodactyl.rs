//! The servers one has on a Pterodactyl panel: every question to it, away from the interface, and the line to a console.
//!
//! Only what the panel offers to its clients. The key is sealed by Windows with the address it is for, and goes nowhere else.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use oedess_core::json::Json;
use oedess_core::pterodactyl::*;
use oedess_core::racks::Racks;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use super::files::{free_name, proper};
use super::http::{Client, Socket};
use super::{local_dir, outlook};

/// More than any answer of a panel.
const MOST: usize = 16 << 20;
/// No text that somebody writes by hand is longer. The panel itself refuses to show those above 4 MB.
pub const LONGEST: u64 = 4 << 20;

/// Which panel, and what opens it.
#[derive(Clone)]
pub struct Account {
    pub panel: String,
    key: String,
}

fn file() -> PathBuf {
    local_dir().join("pterodactyl.key")
}

impl Account {
    /// Not one with something in it that would end the line it goes on.
    pub fn new(panel: String, key: &str) -> Option<Self> {
        let key = key.trim();
        (!key.is_empty() && key.bytes().all(|b| b.is_ascii_graphic())).then(|| Self { panel, key: key.into() })
    }

    pub fn load() -> Option<Self> {
        let text = String::from_utf8(outlook::unseal(&std::fs::read(file()).ok()?)?).ok()?;
        let (address, key) = text.split_once('\n')?;
        Self::new(panel(address)?, key)
    }

    pub fn save(&self) -> bool {
        let Some(sealed) = outlook::seal(format!("{}\n{}", self.panel, self.key).as_bytes()) else { return false };
        let file = file();
        let _ = file.parent().map(std::fs::create_dir_all);
        std::fs::write(file, sealed).is_ok()
    }

    /// The order one has put the servers of this panel in.
    pub fn racks(&self) -> Racks {
        std::fs::read_to_string(self.racks_file()).map_or_else(|_| Racks::default(), |t| Racks::read(&t))
    }

    pub fn arranged(&self, r: &Racks) {
        let _ = std::fs::write(self.racks_file(), r.write());
    }

    fn racks_file(&self) -> std::path::PathBuf {
        let host = self.panel.split_once("://").map_or("", |p| p.1).replace(':', "_");
        file().with_file_name(format!("servers-{host}.txt"))
    }

    pub fn forget() {
        let _ = std::fs::remove_file(file());
    }

    fn headers(&self, body: &str) -> String {
        let kind = if body.is_empty() { String::new() } else { format!("Content-Type: {body}\r\n") };
        format!("Authorization: Bearer {}\r\nAccept: application/json\r\n{kind}", self.key)
    }

    /// One question. What it answers, or why it does not.
    fn ask(&self, line: &Client, verb: &str, path: &str, body: Option<(&str, &str)>) -> Result<String, Trouble> {
        let url = format!("{}/api/client{path}", self.panel);
        // Where no words are expected, their number still is.
        let (kind, words) = body.map_or(("", None), |(k, w)| (k, Some(w)));
        let words = words.or((verb != "GET").then_some(""));
        let a = line.send(verb, &url, &self.headers(kind), words, MOST).ok_or(Trouble::Silent)?;
        let text = String::from_utf8(a.body);
        if !(200..300).contains(&a.status) {
            return Err(trouble(a.status, &text.unwrap_or_default()));
        }
        text.map_err(|_| Trouble::Strange(a.status))
    }

    fn json<T>(&self, line: &Client, path: &str, read: impl Fn(&Json) -> Option<T>) -> Result<T, Trouble> {
        let text = self.ask(line, "GET", path, None)?;
        // A page for people, with a good status: this is no panel.
        Json::parse(&text).as_ref().and_then(read).ok_or(Trouble::Strange(200))
    }

    fn servers(&self, line: &Client) -> Result<Vec<Server>, Trouble> {
        let mut all = Vec::new();
        for page in 1..=20 {
            let (some, pages) = self.json(line, &format!("?per_page=100&page={page}"), servers)?;
            all.extend(some);
            if page >= pages {
                break;
            }
        }
        Ok(all)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Power {
    Start,
    Restart,
    Stop,
    Kill,
}

impl Power {
    fn key(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Restart => "restart",
            Self::Stop => "stop",
            Self::Kill => "kill",
        }
    }

    /// What one must be allowed to do for it.
    pub fn right(self) -> &'static str {
        match self {
            Self::Start => "control.start",
            Self::Restart => "control.restart",
            Self::Stop | Self::Kill => "control.stop",
        }
    }
}

/// What is done with the files of a folder.
#[derive(Clone, Debug, PartialEq)]
pub enum Work {
    Folder(String),
    Rename(String, String),
    Copy(String),
    Delete(Vec<String>),
    Pack(Vec<String>),
    Unpack(String),
}

#[derive(Debug)]
pub enum Ask {
    Servers,
    Rights(String),
    /// What each of these uses.
    Usage(Vec<String>),
    Power(String, Power),
    Command(String, String),
    List(String, String),
    Read(String, String),
    /// With a number to tell it by.
    Write(String, String, String, u64),
    Work(String, String, Work),
}

#[derive(Debug)]
pub enum Told {
    Servers(Result<Vec<Server>, Trouble>),
    Rights(String, Rights),
    Usage(String, Usage),
    /// From the line with this number.
    Line(u32, News),
    List(String, String, Result<Vec<Entry>, Trouble>),
    Read(String, String, Result<String, Trouble>),
    Written(String, String, u64, Result<(), Trouble>),
    /// Something was done in this folder.
    Worked(String, String, Work, Result<(), Trouble>),
    /// A button or a command came to nothing.
    Failed(Trouble),
    /// So much of that file, out of so much.
    Haul(u32, u64, u64),
    Hauled(u32, Result<(), Trouble>),
    /// Files of this computer were chosen for that folder.
    Chosen(String, String, Vec<String>),
}

/// How anything here speaks to the window.
#[derive(Clone)]
pub struct Tell {
    tx: Sender<Told>,
    window: isize,
    message: u32,
    /// It has been called, and has not come yet: a console says a hundred things at once.
    rung: Arc<AtomicBool>,
}

pub struct Ear {
    rx: Receiver<Told>,
    rung: Arc<AtomicBool>,
}

impl Ear {
    pub fn next(&self) -> Option<Told> {
        self.rung.store(false, Relaxed);
        self.rx.try_recv().ok()
    }
}

impl Tell {
    pub fn new(window: HWND, message: u32) -> (Self, Ear) {
        let ((tx, rx), rung) = (channel(), Arc::<AtomicBool>::default());
        (Self { tx, window: window.0 as isize, message, rung: rung.clone() }, Ear { rx, rung })
    }

    fn say(&self, t: Told) -> bool {
        let ok = self.tx.send(t).is_ok();
        if !self.rung.swap(true, Relaxed) {
            let _ = unsafe { PostMessageW(Some(HWND(self.window as _)), self.message, WPARAM(0), LPARAM(0)) };
        }
        ok
    }
}

/// Who asks the panel. One that answers to a hand, one that looks around: neither waits for the other.
pub struct Web {
    hand: Sender<Ask>,
    round: Sender<Ask>,
    account: Account,
    tell: Tell,
}

impl Web {
    pub fn new(account: Account, tell: Tell) -> Self {
        let start = || {
            let (tx, rx) = channel::<Ask>();
            let (account, tell) = (account.clone(), tell.clone());
            std::thread::spawn(move || {
                let Some(line) = Client::new() else { return };
                for a in rx {
                    answer(&account, &line, a, &tell);
                }
            });
            tx
        };
        Self { hand: start(), round: start(), account, tell }
    }

    pub fn ask(&self, a: Ask) {
        match a {
            Ask::Usage(_) => drop(self.round.send(a)),
            // These take as long as there are files.
            Ask::Work(_, _, Work::Pack(_) | Work::Unpack(_) | Work::Delete(_) | Work::Copy(_)) => {
                let (account, tell) = (self.account.clone(), self.tell.clone());
                std::thread::spawn(move || {
                    if let Some(line) = Client::waiting(900) {
                        answer(&account, &line, a, &tell);
                    }
                });
            }
            _ => drop(self.hand.send(a)),
        }
    }

    pub fn console(&self, server: &str, number: u32) -> Console {
        Console::new(self.account.clone(), server.to_owned(), number, self.tell.clone())
    }

    /// Fetches a file into the folder of downloads. Returns what stops it.
    pub fn fetch(&self, number: u32, server: &str, path: &str) -> Arc<AtomicBool> {
        let (server, path) = (server.to_owned(), path.to_owned());
        self.carry(number, move |a, line, tell, stop| download(a, line, (&server, &path), &mut |x, y| going(tell, stop, number, x, y)))
    }

    pub fn send(&self, number: u32, server: &str, folder: &str, file: &str) -> Arc<AtomicBool> {
        let (server, folder, file) = (server.to_owned(), folder.to_owned(), PathBuf::from(file));
        self.carry(number, move |a, line, tell, stop| {
            upload(a, line, (&server, &folder, &file), &mut |x, y| going(tell, stop, number, x, y))
        })
    }

    fn carry(
        &self,
        number: u32,
        f: impl FnOnce(&Account, &Client, &Tell, &AtomicBool) -> Result<(), Trouble> + Send + 'static,
    ) -> Arc<AtomicBool> {
        let stop = Arc::<AtomicBool>::default();
        let (account, tell, over) = (self.account.clone(), self.tell.clone(), stop.clone());
        std::thread::spawn(move || {
            let r = Client::waiting(120).ok_or(Trouble::Silent).and_then(|line| f(&account, &line, &tell, &over));
            tell.say(Told::Hauled(number, r));
        });
        stop
    }
}

/// Says how far a file is, a few times a second at most. Returns whether to go on.
fn going(tell: &Tell, stop: &AtomicBool, number: u32, so_far: u64, whole: u64) -> bool {
    thread_local!(static LAST: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) });
    if LAST.get().is_none_or(|t| t.elapsed() > Duration::from_millis(120)) {
        LAST.set(Some(std::time::Instant::now()));
        tell.say(Told::Haul(number, so_far, whole));
    }
    !stop.load(Relaxed)
}

const JSON: &str = "application/json";

fn answer(a: &Account, line: &Client, q: Ask, tell: &Tell) {
    let t = match q {
        Ask::Servers => Told::Servers(a.servers(line)),
        // Nothing is offered that is not known to be allowed: the panel says no in any case.
        Ask::Rights(s) => match a.json(line, &format!("/servers/{s}"), rights) {
            Ok(r) => Told::Rights(s, r),
            Err(t) => Told::Failed(t),
        },
        Ask::Usage(all) => {
            for s in all {
                match a.json(line, &format!("/servers/{s}/resources"), resources) {
                    Ok(u) if !tell.say(Told::Usage(s, u)) => return,
                    // It will not be better with the next one.
                    Err(Trouble::Silent | Trouble::Slow | Trouble::Key) => return,
                    _ => {}
                }
            }
            return;
        }
        Ask::Power(s, p) => match a.ask(line, "POST", &format!("/servers/{s}/power"), Some((JSON, &words(&[("signal", p.key())])))) {
            Ok(_) => return,
            Err(t) => Told::Failed(t),
        },
        Ask::Command(s, c) => match a.ask(line, "POST", &format!("/servers/{s}/command"), Some((JSON, &words(&[("command", &c)])))) {
            Ok(_) => return,
            Err(t) => Told::Failed(t),
        },
        Ask::List(s, folder) => {
            let r = a.json(line, &format!("/servers/{s}/files/list?directory={}", encoded(&folder)), files);
            Told::List(s, folder, r)
        }
        Ask::Read(s, path) => {
            let r = a.ask(line, "GET", &format!("/servers/{s}/files/contents?file={}", encoded(&path)), None);
            Told::Read(s, path, r)
        }
        Ask::Write(s, path, text, n) => {
            let r = a.ask(line, "POST", &format!("/servers/{s}/files/write?file={}", encoded(&path)), Some(("text/plain", &text)));
            Told::Written(s, path, n, r.map(drop))
        }
        Ask::Work(s, folder, w) => {
            let (verb, what, body) = match &w {
                Work::Folder(name) => ("POST", "create-folder", words(&[("root", &folder), ("name", name)])),
                Work::Rename(from, to) => ("PUT", "rename", renamed(&folder, from, to)),
                Work::Copy(name) => ("POST", "copy", words(&[("location", &join(&folder, name))])),
                Work::Delete(all) => ("POST", "delete", names(&folder, all)),
                Work::Pack(all) => ("POST", "compress", names(&folder, all)),
                Work::Unpack(name) => ("POST", "decompress", words(&[("root", &folder), ("file", name)])),
            };
            let r = a.ask(line, verb, &format!("/servers/{s}/files/{what}"), Some((JSON, &body)));
            Told::Worked(s, folder, w, r.map(drop))
        }
    };
    tell.say(t);
}

/// A file from there to the folder of downloads. It has its name only once it is whole.
fn download(a: &Account, line: &Client, (server, path): (&str, &str), tick: &mut dyn FnMut(u64, u64) -> bool) -> Result<(), Trouble> {
    let url = a.json(line, &format!("/servers/{server}/files/download?file={}", encoded(path)), signed)?;
    let folder = PathBuf::from(super::places::downloads().ok_or(Trouble::Silent)?);
    // Whatever it is called there, it is one file, in this folder.
    let name = proper(path.rsplit('/').next().unwrap_or_default());
    let (stem, ext) = name.rfind('.').filter(|i| *i > 0).map_or((name.as_str(), ""), |i| name.split_at(i));
    let stem = if stem.is_empty() { "file" } else { stem };
    let part = free_name(&folder, &format!("{stem}{ext}"), ".part");
    let broken = |e: std::io::Error| Trouble::Said(e.to_string());
    let mut to = File::create_new(&part).map_err(broken)?;
    let r = line.save(&url, &mut to, tick);
    drop(to);
    let r = match r {
        Some(200) => {
            let whole = free_name(&folder, stem, ext);
            let r = std::fs::rename(&part, &whole).map_err(broken);
            if r.is_ok() {
                // As browsers do: Windows is careful with programs that come from elsewhere.
                let mut mark = whole.into_os_string();
                mark.push(":Zone.Identifier");
                let _ = std::fs::write(mark, "[ZoneTransfer]\r\nZoneId=3\r\n");
            }
            r
        }
        Some(s) => Err(Trouble::Strange(s)),
        None => Err(Trouble::Silent),
    };
    if r.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    r
}

fn upload(
    a: &Account,
    line: &Client,
    (server, folder, file): (&str, &str, &Path),
    tick: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<(), Trouble> {
    let broken = |e: std::io::Error| Trouble::Said(e.to_string());
    let mut from = File::open(file).map_err(broken)?;
    let size = from.metadata().map_err(broken)?.len();
    let url = a.json(line, &format!("/servers/{server}/files/upload"), signed)?;
    let url = format!("{url}{}directory={}", if url.contains('?') { '&' } else { '?' }, encoded(folder));
    let edge = format!("oedess-{}", outlook::secret().ok_or(Trouble::Silent)?);
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let head = format!(
        "--{edge}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    );
    let tail = format!("\r\n--{edge}--\r\n");
    let headers = format!("Content-Type: multipart/form-data; boundary={edge}\r\nAccept: application/json\r\n");
    let from: &mut dyn Read = &mut from;
    match line.pour(&url, &headers, (head.as_bytes(), from, size, tail.as_bytes()), |n| tick(n, size)) {
        Some(200..300) => Ok(()),
        Some(s) => Err(Trouble::Strange(s)),
        None => Err(Trouble::Silent),
    }
}

/// Lets one choose files for a folder of a server, in the window Windows has for that.
pub fn choose(owner: HWND, server: String, folder: String, tell: Tell) {
    let owner = owner.0 as isize;
    std::thread::spawn(move || {
        let all = unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let all = chosen(HWND(owner as _)).unwrap_or_default();
            if com {
                CoUninitialize();
            }
            all
        };
        if !all.is_empty() {
            tell.say(Told::Chosen(server, folder, all));
        }
    });
}

unsafe fn chosen(owner: HWND) -> windows::core::Result<Vec<String>> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        d.SetOptions(d.GetOptions()? | FOS_ALLOWMULTISELECT | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST)?;
        // Closed without a choice: an error like any other.
        d.Show(Some(owner))?;
        let all = d.GetResults()?;
        let mut out = vec![];
        for i in 0..all.GetCount()? {
            let p = all.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
            out.extend(p.to_string().ok());
            CoTaskMemFree(Some(p.0.cast()));
        }
        Ok(out)
    }
}

/// What the line to a console has to say.
#[derive(Debug, PartialEq)]
pub enum News {
    Said(Said),
    /// It is cut, and tried again in a moment.
    Lost(Option<Trouble>),
}

#[derive(Default)]
struct Shared {
    over: Mutex<bool>,
    woken: Condvar,
    line: Mutex<Option<Arc<Socket>>>,
}

/// The line to the console of a server, for as long as this is kept.
pub struct Console(Arc<Shared>);

impl Drop for Console {
    fn drop(&mut self) {
        *self.0.over.lock().unwrap() = true;
        self.0.woken.notify_all();
        if let Some(l) = self.0.line.lock().unwrap().take() {
            l.hang_up();
        }
    }
}

impl Console {
    fn new(a: Account, server: String, number: u32, tell: Tell) -> Self {
        let shared = Arc::<Shared>::default();
        let own = shared.clone();
        std::thread::spawn(move || {
            let Some(client) = Client::new() else { return };
            let mut wait = 1;
            loop {
                let mut inside = false;
                let why = talk(&a, &client, &server, &own, |s| {
                    inside |= s == Said::In;
                    tell.say(Told::Line(number, News::Said(s)))
                });
                *own.line.lock().unwrap() = None;
                let over = own.over.lock().unwrap();
                if *over || !tell.say(Told::Line(number, News::Lost(why))) {
                    return;
                }
                wait = if inside { 1 } else { (wait * 2).min(30) };
                if *own.woken.wait_timeout_while(over, Duration::from_secs(wait), |over| !*over).unwrap().0 {
                    return;
                }
            }
        });
        Self(shared)
    }
}

/// From the first word to the last. Returns why it could not begin, or why it had to end.
fn talk(a: &Account, client: &Client, server: &str, own: &Shared, mut tell: impl FnMut(Said) -> bool) -> Option<Trouble> {
    let path = format!("/servers/{server}/websocket");
    let (token, at) = match a.json(client, &path, pass) {
        Ok(p) => p,
        Err(t) => return Some(t),
    };
    // Machines only listen to the page of their own panel.
    let line = match client.socket(&at, &format!("Origin: {}\r\n", a.panel)) {
        Ok(l) => Arc::new(l),
        Err(s) => return Some(s.map_or(Trouble::Silent, Trouble::Strange)),
    };
    {
        let over = own.over.lock().unwrap();
        if *over {
            line.hang_up();
            return None;
        }
        *own.line.lock().unwrap() = Some(line.clone());
    }
    line.say(&say("auth", Some(&token)));
    let mut inside = false;
    while let Some(text) = line.hear() {
        let Some(s) = heard(&text) else { continue };
        match &s {
            // Said again each time the pass is renewed.
            Said::In if std::mem::replace(&mut inside, true) => continue,
            Said::In => {
                line.say(&say("send logs", None));
                line.say(&say("send stats", None));
            }
            Said::Pass => {
                match a.json(client, &path, pass) {
                    Ok((token, _)) => line.say(&say("auth", Some(&token))),
                    Err(t) => return Some(t),
                };
                continue;
            }
            Said::Refused(why) => return Some(Trouble::Said(why.clone())),
            _ => {}
        }
        if !tell(s) {
            break;
        }
    }
    None
}
