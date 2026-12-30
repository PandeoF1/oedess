//! One answer from the web, for the weather, the calendars and the new versions. Away from the interface: it takes as long as it takes.

use std::io::{Read, Write};

use oedess_core::pterodactyl::at_home;
use windows::Win32::Networking::WinHttp::*;
use windows::core::{PCWSTR, w};

use super::wide;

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

/// The text at an `https` address, if there are fewer than `most` bytes of it.
pub fn get(url: &str, most: usize) -> Option<String> {
    ask(url, "", None, most).filter(|a| a.0 == 200).map(|a| a.1)
}

/// The same for something that is not text.
pub fn fetch(url: &str, most: usize) -> Option<Vec<u8>> {
    exchange(url, "", None, most).filter(|a| a.0 == 200).map(|a| a.1)
}

/// The same as `get`, with headers, each ending its line, and something to post. Returns the status too.
pub fn ask(url: &str, headers: &str, body: Option<&str>, most: usize) -> Option<(u32, String)> {
    exchange(url, headers, body, most).map(|(status, all)| (status, String::from_utf8_lossy(&all).into_owned()))
}

fn exchange(url: &str, headers: &str, body: Option<&str>, most: usize) -> Option<(u32, Vec<u8>)> {
    let a = Client::new()?.send(if body.is_some() { "POST" } else { "GET" }, url, headers, body, most)?;
    Some((a.status, a.body))
}

/// Several questions in a row: the line stays open between two of them, which is most of the time each takes.
pub struct Client(Handle);

unsafe impl Send for Client {}

pub struct Answer {
    pub status: u32,
    pub body: Vec<u8>,
    /// Seconds before one may ask again.
    pub after: Option<u32>,
}

impl Client {
    pub fn new() -> Option<Self> {
        Self::waiting(15)
    }

    /// `most`: the seconds an answer may take to begin.
    pub fn waiting(most: i32) -> Option<Self> {
        unsafe {
            let s = Handle::new(WinHttpOpen(w!("oedess"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
            let _ = WinHttpSetTimeouts(s.0, 5000, 5000, 8000, most * 1000);
            Some(Self(s))
        }
    }

    pub fn send(&self, verb: &str, url: &str, headers: &str, body: Option<&str>, most: usize) -> Option<Answer> {
        let r = Request::new(&self.0, verb, url, headers)?;
        r.ask(headers, body.map(str::as_bytes))?;
        let status = r.number(WINHTTP_QUERY_STATUS_CODE)?;
        let after = r.number(WINHTTP_QUERY_RETRY_AFTER);
        let mut all = Vec::new();
        r.each(|part| {
            all.extend_from_slice(part);
            all.len() <= most
        })?;
        Some(Answer { status, body: all, after })
    }

    /// Puts what is at an address in a file, as it comes. `tick`: how much there is so far, out of how much, or 0 when nobody
    /// says; and whether to go on. Returns the status.
    pub fn save(&self, url: &str, to: &mut impl Write, mut tick: impl FnMut(u64, u64) -> bool) -> Option<u32> {
        let r = Request::new(&self.0, "GET", url, "")?;
        r.ask("", None)?;
        let status = r.number(WINHTTP_QUERY_STATUS_CODE)?;
        if status != 200 {
            return Some(status);
        }
        let whole = r.long(WINHTTP_QUERY_CONTENT_LENGTH).unwrap_or(0);
        let mut so_far = 0;
        r.each(|part| {
            so_far += part.len() as u64;
            to.write_all(part).is_ok() && tick(so_far, whole)
        })?;
        // A line that is cut looks like the end.
        (whole == 0 || so_far == whole).then_some(status)
    }

    /// Posts something long, read as it goes, between two short pieces. Returns the status.
    pub fn pour(
        &self,
        url: &str,
        headers: &str,
        (head, from, size, tail): (&[u8], &mut dyn Read, u64, &[u8]),
        mut tick: impl FnMut(u64) -> bool,
    ) -> Option<u32> {
        let whole = u32::try_from(head.len() as u64 + size + tail.len() as u64).ok()?;
        let r = Request::new(&self.0, "POST", url, headers)?;
        let words: Vec<u16> = headers.encode_utf16().collect();
        unsafe { WinHttpSendRequest(r.0.0, Some(&words[..]), None, 0, whole, 0) }.ok()?;
        r.write(head)?;
        let (mut part, mut left) = (vec![0u8; 64 << 10], size);
        while left > 0 {
            let room = part.len().min(left as usize);
            // Nothing: it has been cut short meanwhile.
            let n = from.read(&mut part[..room]).ok().filter(|n| *n > 0)?;
            r.write(&part[..n])?;
            left -= n as u64;
            if !tick(size - left) {
                return None;
            }
        }
        r.write(tail)?;
        unsafe { WinHttpReceiveResponse(r.0.0, std::ptr::null_mut()) }.ok()?;
        r.number(WINHTTP_QUERY_STATUS_CODE)
    }

    /// A line that stays open, both ways. The status, when nobody takes it.
    pub fn socket(&self, url: &str, headers: &str) -> Result<Socket, Option<u32>> {
        let r = Request::new(&self.0, "GET", url, headers).ok_or(None)?;
        unsafe {
            WinHttpSetOption(Some(r.0.0), WINHTTP_OPTION_UPGRADE_TO_WEB_SOCKET, None).map_err(|_| None)?;
            r.ask(headers, None).ok_or(None)?;
            match r.number(WINHTTP_QUERY_STATUS_CODE) {
                Some(101) => {}
                s => return Err(s),
            }
            let line = Handle::new(WinHttpWebSocketCompleteUpgrade(r.0.0, None)).ok_or(None)?;
            // Nothing to say for hours is no reason to hang up.
            let _ = WinHttpSetOption(Some(line.0), WINHTTP_OPTION_RECEIVE_TIMEOUT, Some(&u32::MAX.to_ne_bytes()));
            Ok(Socket(line))
        }
    }
}

/// One end of a line. One thread listens; any may speak, or hang up.
pub struct Socket(Handle);

unsafe impl Send for Socket {}
unsafe impl Sync for Socket {}

impl Socket {
    pub fn say(&self, words: &str) -> bool {
        unsafe { WinHttpWebSocketSend(self.0.0, WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE, Some(words.as_bytes())) == 0 }
    }

    /// Waits for the next message, for as long as it takes. Nothing: the line is dead.
    pub fn hear(&self) -> Option<String> {
        const MOST: usize = 4 << 20;
        let (mut all, mut part) = (Vec::new(), [0u8; 8192]);
        loop {
            let (mut n, mut kind) = (0, WINHTTP_WEB_SOCKET_BUFFER_TYPE::default());
            let r = unsafe { WinHttpWebSocketReceive(self.0.0, part.as_mut_ptr().cast(), part.len() as u32, &mut n, &mut kind) };
            if r != 0 || kind == WINHTTP_WEB_SOCKET_CLOSE_BUFFER_TYPE || all.len() > MOST {
                return None;
            }
            all.extend_from_slice(&part[..n as usize]);
            if matches!(kind, WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE | WINHTTP_WEB_SOCKET_BINARY_MESSAGE_BUFFER_TYPE) {
                return Some(String::from_utf8_lossy(&all).into_owned());
            }
        }
    }

    /// Whoever listens hears the end of it once the other side has agreed.
    pub fn hang_up(&self) {
        unsafe { WinHttpWebSocketShutdown(self.0.0, WINHTTP_WEB_SOCKET_SUCCESS_CLOSE_STATUS.0 as u16, None, 0) };
    }
}

/// Where an address leads: its machine, its door, the rest, and whether nobody can listen on the way. In the clear only at home.
fn parts(url: &str) -> Option<(&str, u16, &str, bool)> {
    let (scheme, rest) = url.split_once("://")?;
    let secure = match scheme {
        "https" | "wss" => true,
        "http" | "ws" => false,
        _ => return None,
    };
    let (host, path) = rest.split_once('/')?;
    let usual = if secure { INTERNET_DEFAULT_HTTPS_PORT } else { INTERNET_DEFAULT_HTTP_PORT };
    let (name, port) = match host.split_once(':') {
        Some((name, port)) => (name, port.parse().ok()?),
        None => (host, usual),
    };
    let plain = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || "-._".contains(c));
    (plain && (secure || at_home(name))).then_some((name, port, path, secure))
}

/// A question on its way. The request, then what it hangs on: closed in that order.
struct Request(Handle, #[expect(dead_code)] Handle);

impl Request {
    fn new(s: &Handle, verb: &str, url: &str, headers: &str) -> Option<Self> {
        let (host, port, path, secure) = parts(url)?;
        unsafe {
            let c = Handle::new(WinHttpConnect(s.0, &wide(host), port, 0))?;
            let (path, verb) = (wide(format!("/{path}")), wide(verb));
            let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
            let r = Handle::new(WinHttpOpenRequest(c.0, &verb, &path, PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags))?;
            // What we show to one server is not for another.
            if !headers.is_empty() {
                WinHttpSetOption(Some(r.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes()))
                    .ok()?;
            }
            Some(Self(r, c))
        }
    }

    /// Sends it, and waits for the answer to begin.
    fn ask(&self, headers: &str, body: Option<&[u8]>) -> Option<()> {
        let headers: Vec<u16> = headers.encode_utf16().collect();
        let (body, size) = (body.map(|b| b.as_ptr().cast()), body.map_or(0, |b| b.len() as u32));
        unsafe {
            WinHttpSendRequest(self.0.0, (!headers.is_empty()).then_some(&headers[..]), body, size, size, 0).ok()?;
            WinHttpReceiveResponse(self.0.0, std::ptr::null_mut()).ok()
        }
    }

    fn write(&self, mut b: &[u8]) -> Option<()> {
        while !b.is_empty() {
            let mut n = 0;
            unsafe { WinHttpWriteData(self.0.0, Some(b.as_ptr().cast()), b.len() as u32, &mut n) }.ok()?;
            b = &b[n as usize..];
        }
        Some(())
    }

    fn number(&self, what: u32) -> Option<u32> {
        let (mut v, mut size) = (0u32, 4u32);
        let what = what | WINHTTP_QUERY_FLAG_NUMBER;
        let out = Some((&raw mut v).cast());
        unsafe { WinHttpQueryHeaders(self.0.0, what, PCWSTR::null(), out, &mut size, std::ptr::null_mut()) }.ok().map(|()| v)
    }

    /// The same for what may be more than four thousand million.
    fn long(&self, what: u32) -> Option<u64> {
        let (mut v, mut size) = ([0u16; 24], 48u32);
        let out = Some(v.as_mut_ptr().cast());
        unsafe { WinHttpQueryHeaders(self.0.0, what, PCWSTR::null(), out, &mut size, std::ptr::null_mut()) }.ok()?;
        super::from_wide(&v).trim().parse().ok()
    }

    /// The answer, piece by piece, for as long as it is wanted.
    fn each(&self, mut f: impl FnMut(&[u8]) -> bool) -> Option<()> {
        let mut part = vec![0u8; 16384];
        loop {
            let mut n = 0;
            unsafe { WinHttpReadData(self.0.0, part.as_mut_ptr().cast(), part.len() as u32, &mut n) }.ok()?;
            if n == 0 {
                return Some(());
            }
            if !f(&part[..n as usize]) {
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_leaves_home_in_the_clear() {
        assert_eq!(parts("https://api.spotify.com/v1/me?x=1"), Some(("api.spotify.com", 443, "v1/me?x=1", true)));
        assert_eq!(parts("http://127.0.0.1:8080/v1/me"), Some(("127.0.0.1", 8080, "v1/me", false)));
        assert_eq!(parts("wss://node.example.com:8080/api/ws"), Some(("node.example.com", 8080, "api/ws", true)));
        assert_eq!(parts("ws://192.168.1.4/x"), Some(("192.168.1.4", 80, "x", false)));
        for bad in [
            "http://api.spotify.com/v1",
            "ws://node.example.com/x",
            "http://127.0.0.1.evil.example/x",
            "http://127.0.0.1:80@evil.example/x",
            "https://a@evil.example/x",
            "ftp://a/b",
            "https://a",
        ] {
            assert_eq!(parts(bad), None, "{bad}");
        }
    }
}
