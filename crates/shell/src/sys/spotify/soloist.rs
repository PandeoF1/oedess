//! Soloist, the player that Spotify makes for programs like this one: it has no window, and does what it is told over a line that
//! never leaves this computer. We neither hand it out nor change it: when the user asks for it, it comes straight from Spotify, and needs a
//! key of their own.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use oedess_core::outlook::base64;
use oedess_core::socket::{self, Message, Reader};
use oedess_core::spotify::{self as says, Said};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::core::PCWSTR;

use super::{Tell, Told, now};
use crate::sys::{http, local_dir};

/// What the devices of Spotify call this computer.
pub const DEVICE: &str = "Oedess";
/// It says so when it is too old: Spotify wants a new one every three months.
const TOO_OLD: i32 = 10;

/// How the player is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Engine {
    /// Not on this computer yet.
    #[default]
    Missing,
    /// On its way from Spotify.
    Fetching,
    NoKey,
    Starting,
    /// It waits for the user to choose it in Spotify, once.
    Pairing,
    Ready,
    TooOld,
    Broken,
}

fn dir() -> PathBuf {
    local_dir().join("soloist")
}

fn program() -> PathBuf {
    dir().join("bin").join("soloist.exe")
}

/// Where it keeps the key and the session. Only it knows how.
fn data() -> PathBuf {
    dir().join("data")
}

/// Left there once it has taken a key.
fn mark() -> PathBuf {
    dir().join("keyed")
}

pub fn state() -> Engine {
    if !program().is_file() {
        Engine::Missing
    } else if !mark().is_file() {
        Engine::NoKey
    } else {
        Engine::Starting
    }
}

/// Why there is no player to put in place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotThere,
    /// Nothing says that it comes from Spotify.
    Stranger,
    Broken,
}

/// Whether browsers wrote next to a file that it was downloaded from Spotify.
fn is_from_spotify(zone: &str) -> bool {
    zone.lines().any(|l| l.trim().strip_prefix("HostUrl=").is_some_and(|u| u.starts_with(says::SOURCE)))
}

/// The latest one among the downloads.
fn downloaded(folder: &Path) -> Result<PathBuf, Refusal> {
    let all = std::fs::read_dir(folder).map_err(|_| Refusal::NotThere)?.flatten();
    let ours = all.filter(|e| {
        let n = e.file_name().to_string_lossy().to_lowercase();
        n.starts_with(says::ARCHIVE) && n.ends_with(".zip")
    });
    let last = ours.max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok()).ok_or(Refusal::NotThere)?.path();
    let mut zone = last.clone().into_os_string();
    zone.push(":Zone.Identifier");
    // A name can be anybody's.
    let zone = std::fs::read(zone).unwrap_or_default();
    if is_from_spotify(&String::from_utf8_lossy(&zone)) { Ok(last) } else { Err(Refusal::Stranger) }
}

fn quiet(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(program);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0);
    c
}

/// Gets it from Spotify, and puts it in its place. What the user has downloaded by hand will do when that fails.
pub fn install(downloads: Option<&Path>) -> Result<(), Refusal> {
    let got = dir().join("soloist.zip");
    if fetch(says::PLAYER, &got) {
        let done = place(&got, &dir());
        let _ = std::fs::remove_file(&got);
        return done;
    }
    place(&downloaded(downloads.ok_or(Refusal::NotThere)?)?, &dir())
}

fn fetch(url: &str, to: &Path) -> bool {
    // With a header, an answer that sends elsewhere is not followed: it comes from there, or not at all.
    let a = http::Client::new().and_then(|c| c.send("GET", url, "Accept: application/zip\r\n", None, 200 << 20));
    let Some(a) = a.filter(|a| a.status == 200 && a.body.starts_with(b"PK")) else { return false };
    to.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && std::fs::write(to, a.body).is_ok()
}

fn place(file: &Path, root: &Path) -> Result<(), Refusal> {
    let (new, bin) = (root.join("new"), root.join("bin"));
    let _ = std::fs::remove_dir_all(&new);
    std::fs::create_dir_all(&new).map_err(|_| Refusal::Broken)?;
    let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join("System32").join("tar.exe");
    let done = quiet(tar).arg("-xf").arg(file).arg("-C").arg(&new).status();
    let found = find(&new, 3).filter(|_| done.is_ok_and(|s| s.success())).ok_or(Refusal::Broken)?;
    // The one that was there may take a moment to let go of its file.
    for _ in 0..20 {
        let _ = std::fs::remove_dir_all(&bin);
        if !bin.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let done = std::fs::rename(found.parent().unwrap_or(&new), &bin);
    let _ = std::fs::remove_dir_all(&new);
    done.map_err(|_| Refusal::Broken)
}

fn find(folder: &Path, deep: u8) -> Option<PathBuf> {
    let here = folder.join("soloist.exe");
    if here.is_file() {
        return Some(here);
    }
    let all = std::fs::read_dir(folder).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir());
    all.take(20).filter(|_| deep > 0).find_map(|p| find(&p, deep - 1))
}

/// Hands the key over to it. It goes through a pipe: nobody can read it in the list of programs, and we do not keep it.
pub fn save_key(key: &str) -> bool {
    let key = key.trim();
    if key.is_empty() || key.len() > 4096 || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return false;
    }
    let mut c = quiet(program());
    let c = c.arg("setup-api-key").arg("--data-dir").arg(data()).stdin(Stdio::piped()).spawn();
    let Ok(mut c) = c else { return false };
    let given = c.stdin.take().is_some_and(|mut i| writeln!(i, "{key}").is_ok());
    let end = Instant::now() + Duration::from_secs(10);
    let taken = loop {
        match c.try_wait() {
            Ok(Some(s)) => break s.success(),
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = c.kill();
                break false;
            }
        }
    };
    given && taken && std::fs::write(mark(), "").is_ok()
}

/// Its key, and the account it was given. It stays on this computer, and can be given others.
pub fn forget() {
    let _ = std::fs::remove_file(mark());
    // One that has just been stopped may still hold them for a moment.
    std::thread::spawn(|| {
        for _ in 0..20 {
            let gone = std::fs::remove_dir_all(data());
            if gone.is_ok() || !data().exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    });
}

/// Whatever is in it goes when we do, even if we crash.
struct Job(HANDLE);

unsafe impl Send for Job {}

impl Job {
    fn new() -> Option<Self> {
        unsafe {
            let j = Self(CreateJobObjectW(None, PCWSTR::null()).ok()?);
            let mut i = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let size = size_of_val(&i) as u32;
            SetInformationJobObject(j.0, JobObjectExtendedLimitInformation, (&raw const i).cast(), size).ok()?;
            Some(j)
        }
    }

    fn hold(&self, c: &Child) {
        let _ = unsafe { AssignProcessToJobObject(self.0, HANDLE(c.as_raw_handle())) };
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(self.0) };
    }
}

/// The player, for as long as this lives.
pub struct Soloist {
    stop: Arc<AtomicBool>,
    line: Arc<Mutex<Option<TcpStream>>>,
}

impl Soloist {
    pub fn start(volume: u32, tell: Tell) -> Self {
        let (stop, line) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(None)));
        let me = Self { stop: stop.clone(), line: line.clone() };
        std::thread::spawn(move || run(volume, &stop, &line, &tell));
        me
    }

    /// One that has been started by somebody else, and listens there.
    #[cfg(test)]
    pub fn meet(at: std::net::SocketAddr, tell: Tell) -> Self {
        let (stop, line) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(None)));
        let me = Self { stop: stop.clone(), line: line.clone() };
        std::thread::spawn(move || listen(TcpStream::connect(at).unwrap(), &stop, &line, &tell));
        me
    }

    /// Returns whether it was there to hear it.
    pub fn say(&self, what: &str) -> bool {
        let Ok(mut l) = self.line.lock() else { return false };
        l.as_mut().is_some_and(|s| s.write_all(&socket::text(what, mask())).is_ok())
    }
}

impl Drop for Soloist {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Ok(l) = self.line.lock()
            && let Some(s) = l.as_ref()
        {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
}

/// Meant for machines on the way, that there are none of here: any number will do.
fn mask() -> [u8; 4] {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or([7; 4], |d| d.subsec_nanos().to_le_bytes())
}

fn run(volume: u32, stop: &AtomicBool, line: &Mutex<Option<TcpStream>>, tell: &Tell) {
    let job = Job::new();
    let mut falls = 0;
    while !stop.load(Ordering::Acquire) {
        let _ = tell.say(Told::Engine(Engine::Starting));
        let port = data().join("ws.port");
        // Left by one that was not given the time to tidy up.
        let _ = std::fs::remove_file(&port);
        let mut c = quiet(program());
        c.arg("--device-name").arg(DEVICE).arg("--integrator-name").arg("oedess");
        c.arg("--data-dir").arg(data()).arg("--cache-dir").arg(dir().join("cache")).args(["--cache-size", "1024"]);
        c.args(["--initial-volume", &volume.to_string(), "--ws", "127.0.0.1:0"]);
        let Ok(mut child) = c.spawn() else {
            tell.say(Told::Engine(Engine::Broken));
            return;
        };
        if let Some(j) = &job {
            j.hold(&child);
        }
        let since = Instant::now();
        let at = || std::fs::read_to_string(&port).ok()?.trim().parse::<u16>().ok();
        let found = loop {
            if stop.load(Ordering::Acquire) || !matches!(child.try_wait(), Ok(None)) || since.elapsed().as_secs() > 20 {
                break None;
            }
            if let Some(s) = at().and_then(|p| TcpStream::connect(("127.0.0.1", p)).ok()) {
                break Some(s);
            }
            std::thread::sleep(Duration::from_millis(80));
        };
        if let Some(s) = found {
            let _ = listen(s, stop, line, tell);
        }
        if let Ok(mut l) = line.lock() {
            *l = None;
        }
        if stop.load(Ordering::Acquire) {
            let _ = child.kill();
            let _ = child.wait();
            return;
        }
        // It may have closed the line a moment before it goes.
        std::thread::sleep(Duration::from_millis(200));
        let code = match child.try_wait() {
            Ok(Some(s)) => s.code(),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                None
            }
        };
        if code == Some(TOO_OLD) {
            tell.say(Told::Engine(Engine::TooOld));
            return;
        }
        // One that lasted deserves another chance. One that falls right away will fall again.
        falls = if since.elapsed() > Duration::from_secs(60) { 0 } else { falls + 1 };
        if falls >= 3 {
            crate::log(&format!("the player of Spotify ends as soon as it starts: {code:?}"));
            tell.say(Told::Engine(Engine::Broken));
            return;
        }
    }
}

fn listen(mut s: TcpStream, stop: &AtomicBool, line: &Mutex<Option<TcpStream>>, tell: &Tell) -> std::io::Result<()> {
    let _ = s.set_nodelay(true);
    let key: Vec<u8> = (0..4).flat_map(|_| mask()).collect();
    // The standard wants all of it, and base 64 the way it is written in letters.
    let key = base64(&key).replace('-', "+").replace('_', "/") + "==";
    s.write_all(socket::hello(&s.peer_addr()?.to_string(), &key).as_bytes())?;
    if let Ok(mut l) = line.lock() {
        *l = Some(s.try_clone()?);
    }
    let (mut r, mut part) = (Reader::default(), vec![0u8; 16384]);
    loop {
        let n = s.read(&mut part)?;
        if n == 0 || stop.load(Ordering::Acquire) {
            return Ok(());
        }
        r.feed(&part[..n]);
        while let Some(m) = r.read() {
            match m {
                Message::Text(t) => {
                    let Some(said) = says::heard(&t, now()) else { continue };
                    match said {
                        Said::Signed(on) => tell.say(Told::Engine(if on { Engine::Ready } else { Engine::Pairing })),
                        said => tell.say(Told::Said(said)),
                    };
                }
                Message::Ping(p) => s.write_all(&socket::pong(&p, mask()))?,
                Message::Closed => return Ok(()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use windows::Win32::Foundation::HWND;

    #[test]
    fn only_what_comes_from_spotify_is_ever_run() {
        let zone = |host: &str| format!("[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl=https://developer.spotify.com/\r\nHostUrl={host}\r\n");
        assert!(is_from_spotify(&zone("https://soloist-builds.spotifycdn.com/soloist_release_windows_x86_64.zip")));
        for bad in [
            "https://evil.example/https://soloist-builds.spotifycdn.com/x.zip",
            "https://soloist-builds.spotifycdn.com.evil.example/x",
            "about:internet",
            "",
        ] {
            assert!(!is_from_spotify(&zone(bad)), "{bad}");
        }
        assert!(!is_from_spotify(""));
    }

    #[test]
    fn the_latest_download_is_the_one_and_a_name_is_not_enough() {
        let folder = std::env::temp_dir().join(format!("oedess-downloads-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(downloaded(&folder), Err(Refusal::NotThere));
        let file = folder.join("soloist_release_windows_x86_64 (1).zip");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(downloaded(&folder), Err(Refusal::Stranger));
        std::fs::write(
            folder.join("soloist_release_windows_x86_64 (1).zip:Zone.Identifier"),
            "HostUrl=https://soloist-builds.spotifycdn.com/a.zip",
        )
        .unwrap();
        assert_eq!(downloaded(&folder), Ok(file));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn it_is_put_in_place_and_a_newer_one_after_it() {
        let root = std::env::temp_dir().join(format!("oedess-player-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("made")).unwrap();
        let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32").join("tar.exe");
        let archive = |words: &str| {
            std::fs::write(root.join("made").join("soloist.exe"), words).unwrap();
            let zip = root.join("made.zip");
            assert!(quiet(&tar).arg("-acf").arg(&zip).arg("-C").arg(root.join("made")).arg("soloist.exe").status().unwrap().success());
            std::fs::read(zip).unwrap()
        };
        let answers = [
            ("200 OK", "", archive("old")),
            ("200 OK", "", archive("new")),
            ("200 OK", "", b"<html>".to_vec()),
            ("302 Found", "Location: /elsewhere\r\n", vec![]),
            ("404 Not Found", "", b"PK".to_vec()),
        ];
        let door = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let url = format!("http://{}/player.zip", door.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for (status, more, body) in answers {
                let (mut s, _) = door.accept().unwrap();
                let (mut all, mut part) = (Vec::new(), [0u8; 1024]);
                while !all.ends_with(b"\r\n\r\n") {
                    let n = s.read(&mut part).unwrap();
                    all.extend_from_slice(&part[..n]);
                }
                assert!(all.starts_with(b"GET /player.zip "));
                write!(s, "HTTP/1.1 {status}\r\n{more}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
                s.write_all(&body).unwrap();
            }
        });
        let got = root.join("got").join("soloist.zip");
        for words in ["old", "new"] {
            assert!(fetch(&url, &got));
            assert_eq!(place(&got, &root), Ok(()));
            assert_eq!(std::fs::read_to_string(root.join("bin").join("soloist.exe")).unwrap(), words);
        }
        // Neither a page, nor an address that leads elsewhere, nor an error.
        assert!((0..3).all(|_| !fetch(&url, &got)));
        server.join().unwrap();
        // One that cannot be opened leaves the one that is there.
        std::fs::write(&got, "PK, or so it says").unwrap();
        assert_eq!(place(&got, &root), Err(Refusal::Broken));
        assert!(root.join("bin").join("soloist.exe").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn one_can_talk_with_it() {
        let door = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let at = door.local_addr().unwrap();
        let plain = |t: &str| {
            let mut f = vec![0x81, 126];
            f.extend((t.len() as u16).to_be_bytes());
            f.extend(t.as_bytes());
            f
        };
        let server = std::thread::spawn(move || {
            let (mut s, _) = door.accept().unwrap();
            let (mut all, mut part) = (Vec::new(), [0u8; 512]);
            while !all.ends_with(b"\r\n\r\n") {
                let n = s.read(&mut part).unwrap();
                all.extend_from_slice(&part[..n]);
            }
            let hello = String::from_utf8(all).unwrap();
            // 16 bytes make 24 letters.
            let key = hello.lines().find_map(|l| l.strip_prefix("Sec-WebSocket-Key: ")).unwrap();
            assert!(key.len() == 24 && key.ends_with("=="), "{key}");
            s.write_all(b"HTTP/1.1 101 Switching Protocols\r\n\r\n").unwrap();
            s.write_all(&plain(r#"{"type":"auth_state","logged_in":true,"is_active":false,"device_name":"Oedess"}"#)).unwrap();
            s.write_all(&plain(r#"{"type":"volume_changed","volume":42}"#)).unwrap();
            let mut n = 0;
            while n < 6 {
                n += s.read(&mut part[n..]).unwrap();
            }
            (part[0], part[1] & 0x7f)
        });
        let (stop, line) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(None)));
        let (tell, rx) = Tell::new(HWND::default(), 0);
        let me = Soloist { stop: stop.clone(), line: line.clone() };
        let ear = std::thread::spawn(move || listen(TcpStream::connect(at).unwrap(), &stop, &line, &tell));
        let next = || rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(matches!(next(), Told::Engine(Engine::Ready)));
        assert!(matches!(next(), Told::Said(Said::Volume(42))));
        let pause = says::command("pause", &[]);
        assert!(me.say(&pause));
        assert_eq!(server.join().unwrap(), (0x81, pause.len() as u8));
        // Let go of, it does not wait for another word.
        drop(me);
        let _ = ear.join().unwrap();
    }
}
