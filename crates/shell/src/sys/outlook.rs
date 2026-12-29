//! The calendar of Outlook and Teams, asked to Microsoft once the user has signed in, in their own browser. We never see the
//! password: only a key to the calendar, for reading, which Windows encrypts for this user on this computer.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use oedess_core::calendar::Date;
use oedess_core::ics::Event;
use oedess_core::outlook::{self, CLIENT_ID, Tokens, Trouble};
use oedess_core::text::{Lang, S};
use windows::Win32::Foundation::{HLOCAL, HWND, LPARAM, LocalFree, WPARAM};
use windows::Win32::Security::Cryptography::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::PCWSTR;

use super::{agenda, apps, http};

/// How long the browser may take: a second factor, a password to look for.
const PATIENCE: Duration = Duration::from_secs(10 * 60);
/// Days before and after today.
const AROUND: (i64, i64) = (31, 42);

pub type Answer = Result<Vec<Event>, Trouble>;

/// Held while the key is written or thrown away.
static KEY: Mutex<()> = Mutex::new(());

/// A question on its way. Dropped, it is given up, and leaves no key behind.
pub struct Job {
    stop: Arc<AtomicBool>,
    answer: Receiver<Answer>,
}

impl Job {
    fn start(window: HWND, message: u32, work: impl FnOnce(&AtomicBool) -> Answer + Send + 'static) -> Self {
        let (tx, answer) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (window, stopped) = (window.0 as isize, stop.clone());
        std::thread::spawn(move || {
            let _ = tx.send(work(&stopped));
            let _ = unsafe { PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0)) };
        });
        Self { stop, answer }
    }

    pub fn answer(&self) -> Option<Answer> {
        self.answer.try_recv().ok()
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

/// This copy has been declared at Microsoft.
pub fn offered() -> bool {
    !CLIENT_ID.is_empty()
}

/// Not with the settings: it is worth nothing on another computer.
fn key_file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("oedess").join("microsoft.key"))
}

/// Somebody has signed in.
pub fn known() -> bool {
    offered() && key_file().is_some_and(|f| f.is_file())
}

pub fn forget() {
    let _held = KEY.lock();
    if let Some(f) = key_file() {
        let _ = std::fs::remove_file(f);
    }
}

fn keep(key: &str, stop: &AtomicBool) -> Option<()> {
    let sealed = seal(key.as_bytes())?;
    let file = key_file()?;
    let _held = KEY.lock();
    if stop.load(Ordering::Acquire) {
        return None;
    }
    std::fs::create_dir_all(file.parent()?).ok()?;
    // Never half of it.
    let new = file.with_extension("new");
    std::fs::write(&new, sealed).and_then(|()| std::fs::rename(&new, &file)).ok()
}

fn key() -> Option<String> {
    String::from_utf8(unseal(&std::fs::read(key_file()?).ok()?)?).ok()
}

/// Opens the page of Microsoft, waits for the user to come back from it, then reads the calendar.
pub fn connect(lang: Lang, today: Date, window: HWND, message: u32) -> Option<Job> {
    // Only this computer can knock here.
    let door = TcpListener::bind(("127.0.0.1", 0)).ok()?;
    let port = door.local_addr().ok()?.port();
    let (state, verifier) = (secret()?, secret()?);
    apps::open(&outlook::sign_in(port, &state, &outlook::base64(&sha256(verifier.as_bytes())?)));
    Some(Job::start(window, message, move |stop| {
        let code = wait(&door, &state, lang, stop)?;
        drop(door);
        let t = tokens(&outlook::first(port, &code, &verifier)).map_err(said)?;
        keep(t.refresh.as_deref().ok_or(Trouble::Failed)?, stop).ok_or(Trouble::Failed)?;
        meetings(&t.access, today)
    }))
}

/// Reads the calendar again.
pub fn ask(today: Date, window: HWND, message: u32) -> Job {
    Job::start(window, message, move |stop| {
        // Said once: this one ends there, the others come back every time.
        let t = tokens(&outlook::renew(&key().ok_or(Trouble::Again)?)).map_err(|e| if e.0 == Trouble::Again { said(e) } else { e.0 })?;
        if let Some(k) = &t.refresh {
            // Should this fail, the one we have still works.
            let _ = keep(k, stop);
        }
        meetings(&t.access, today)
    })
}

fn tokens(body: &str) -> Result<Tokens, (Trouble, Option<u32>)> {
    let form = "Content-Type: application/x-www-form-urlencoded\r\n";
    let (_, text) = http::ask(outlook::TOKEN, form, Some(body), 1 << 18).ok_or((Trouble::Offline, None))?;
    outlook::tokens(&text)
}

/// The number of an error of Microsoft says nothing about the user.
fn said((trouble, number): (Trouble, Option<u32>)) -> Trouble {
    if let Some(n) = number {
        crate::log(&format!("the calendar of Microsoft: AADSTS{n}"));
    }
    trouble
}

fn meetings(access: &str, today: Date) -> Answer {
    let day = |by| Date::from_number(today.number() + by);
    let (mut next, mut all) = (Some(outlook::view(day(-AROUND.0), day(AROUND.1))), Vec::new());
    let key = format!("Authorization: Bearer {access}\r\n");
    // Nobody has this many meetings.
    for _ in 0..12 {
        let Some(url) = next else { break };
        let (status, text) = http::ask(&url, &key, None, 8 << 20).ok_or(Trouble::Offline)?;
        let (some, more) = match status {
            200 => outlook::meetings(&text, agenda::local).ok_or(Trouble::Failed)?,
            403 => return Err(Trouble::Approval),
            429 | 500.. => return Err(Trouble::Offline),
            _ => return Err(Trouble::Failed),
        };
        all.extend(some);
        next = more;
    }
    all.shrink_to_fit();
    Ok(all)
}

/// The code the browser comes back with.
pub(super) fn wait(door: &TcpListener, state: &str, lang: Lang, stop: &AtomicBool) -> Result<String, Trouble> {
    door.set_nonblocking(true).map_err(|_| Trouble::Failed)?;
    let end = Instant::now() + PATIENCE;
    while !stop.load(Ordering::Acquire) && Instant::now() < end {
        match door.accept() {
            Ok((s, _)) => {
                if let Some(answer) = greet(s, state, lang) {
                    return answer.map_err(said);
                }
            }
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
    Err(Trouble::Refused)
}

/// One visit. Browsers also come for an icon, or to warm up the line.
fn greet(mut s: TcpStream, state: &str, lang: Lang) -> Option<Result<String, (Trouble, Option<u32>)>> {
    s.set_nonblocking(false).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    s.set_write_timeout(Some(Duration::from_secs(2))).ok()?;
    let (mut asked, mut part) = (Vec::new(), [0u8; 2048]);
    while !asked.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = s.read(&mut part).ok().filter(|n| *n > 0 && asked.len() < 1 << 16)?;
        asked.extend_from_slice(&part[..n]);
    }
    let asked = String::from_utf8_lossy(&asked);
    let answer = outlook::returned(asked.lines().next()?, state);
    let (status, page) = if answer.is_some() { ("200 OK", S::BackToApp.get(lang)) } else { ("404 Not Found", "") };
    let page = format!(
        "<!doctype html><meta charset=utf-8><title>Œdess</title><body style=\"font:20px system-ui;display:grid;place-content:center;\
         height:90vh;color-scheme:light dark\">{page}"
    );
    let _ = write!(
        s,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         Connection: close\r\n\r\n{page}",
        page.len()
    );
    answer
}

/// Something nobody can guess.
pub(super) fn secret() -> Option<String> {
    let mut b = [0u8; 32];
    unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_ok().then(|| outlook::base64(&b))
}

pub(super) fn sha256(v: &[u8]) -> Option<[u8; 32]> {
    let mut out = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, v, &mut out) }.is_ok().then_some(out)
}

fn blob(v: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: v.len() as u32, pbData: v.as_ptr().cast_mut() }
}

/// Copies what Windows has made, and gives it back.
fn take(b: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    unsafe {
        let v = std::slice::from_raw_parts(b.pbData, b.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(b.pbData.cast())));
        v
    }
}

/// Only this user, on this computer, can read it back.
pub(super) fn seal(v: &[u8]) -> Option<Vec<u8>> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe { CryptProtectData(&blob(v), PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }.ok()?;
    Some(take(out))
}

pub(super) fn unseal(v: &[u8]) -> Option<Vec<u8>> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe { CryptUnprotectData(&blob(v), None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }.ok()?;
    Some(take(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_seals_the_key_and_gives_it_back() {
        let sealed = seal(b"a key").unwrap();
        assert!(!sealed.windows(5).any(|w| w == b"a key"));
        assert_eq!(unseal(&sealed).as_deref(), Some(&b"a key"[..]));
        assert_eq!(unseal(b"nonsense"), None);
    }

    #[test]
    fn the_proof_is_the_one_of_the_standard() {
        let sum = sha256(b"dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").unwrap();
        assert_eq!(outlook::base64(&sum), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert!(secret().unwrap().len() == 43 && secret() != secret());
    }

    #[test]
    fn the_browser_is_heard_among_others() {
        let door = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let at = door.local_addr().unwrap();
        let browser = std::thread::spawn(move || {
            let visit = |path: &str| {
                let mut s = TcpStream::connect(at).unwrap();
                write!(s, "GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
                let mut said = String::new();
                s.read_to_string(&mut said).unwrap();
                said
            };
            // A line that is opened and left there, an icon, an impostor.
            drop(TcpStream::connect(at).unwrap());
            [visit("/favicon.ico"), visit("/?code=bad&state=other"), visit("/?code=good&state=mine")]
        });
        assert_eq!(wait(&door, "mine", Lang::En, &AtomicBool::new(false)), Ok("good".into()));
        let said = browser.join().unwrap();
        assert!(said[0].starts_with("HTTP/1.1 404") && said[1].starts_with("HTTP/1.1 404"));
        assert!(said[2].starts_with("HTTP/1.1 200") && said[2].contains(S::BackToApp.get(Lang::En)));
        assert_eq!(wait(&door, "mine", Lang::En, &AtomicBool::new(true)), Err(Trouble::Refused));
    }
}
