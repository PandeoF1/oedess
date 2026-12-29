//! Just enough of WebSocket (RFC 6455) to talk with a program of this computer: whole messages of text, and nothing else.

/// Nothing we listen to says this much at once.
const MOST: usize = 8 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Text(String),
    /// To be sent back as it is.
    Ping(Vec<u8>),
    Closed,
}

/// What opens the line. `key`: 16 bytes nobody has used before, in base 64.
pub fn hello(host: &str, key: &str) -> String {
    format!(
        "GET / HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\n\
         Sec-WebSocket-Version: 13\r\n\r\n"
    )
}

fn frame(kind: u8, body: &[u8], mask: [u8; 4]) -> Vec<u8> {
    let mut out = vec![0x80 | kind];
    match body.len() {
        n @ 0..126 => out.push(0x80 | n as u8),
        n @ 126..0x10000 => {
            out.push(0x80 | 126);
            out.extend((n as u16).to_be_bytes());
        }
        n => {
            out.push(0x80 | 127);
            out.extend((n as u64).to_be_bytes());
        }
    }
    out.extend(mask);
    out.extend(body.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    out
}

/// A message, as whoever called has to send it: disguised.
pub fn text(v: &str, mask: [u8; 4]) -> Vec<u8> {
    frame(1, v.as_bytes(), mask)
}

pub fn pong(v: &[u8], mask: [u8; 4]) -> Vec<u8> {
    frame(10, v, mask)
}

/// Puts back together what comes in pieces of any size.
#[derive(Default)]
pub struct Reader {
    buf: Vec<u8>,
    /// The head of the answer has gone by.
    open: bool,
    /// A message in several frames.
    long: Vec<u8>,
}

impl Reader {
    pub fn feed(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// The next message that is all there.
    pub fn read(&mut self) -> Option<Message> {
        if !self.open {
            let end = self.buf.windows(4).position(|w| w == b"\r\n\r\n")?;
            if !self.buf.starts_with(b"HTTP/1.1 101") {
                return Some(Message::Closed);
            }
            self.buf.drain(..end + 4);
            self.open = true;
        }
        loop {
            let b = &self.buf;
            let (head, small) = (*b.first()?, (*b.get(1)? & 0x7f) as usize);
            let (from, n) = match small {
                126 => (4, u16::from_be_bytes(b.get(2..4)?.try_into().ok()?) as usize),
                127 => (10, u64::from_be_bytes(b.get(2..10)?.try_into().ok()?) as usize),
                n => (2, n),
            };
            // Servers do not disguise what they say.
            if n > MOST || self.long.len() + n > MOST || b[1] & 0x80 != 0 {
                return Some(Message::Closed);
            }
            let body = b.get(from..from + n)?.to_vec();
            self.buf.drain(..from + n);
            match head & 15 {
                0 | 1 => {
                    self.long.extend(body);
                    if head & 0x80 != 0 {
                        return Some(Message::Text(String::from_utf8_lossy(&std::mem::take(&mut self.long)).into_owned()));
                    }
                }
                8 => return Some(Message::Closed),
                9 => return Some(Message::Ping(body)),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPEN: &[u8] = b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\r\n";

    /// As a server sends it.
    fn plain(kind: u8, last: bool, body: &[u8]) -> Vec<u8> {
        let mut f = frame(kind, body, [0; 4]);
        f[0] = kind | (last as u8) << 7;
        f[1] &= 0x7f;
        let at = f.len() - body.len() - 4;
        f.drain(at..at + 4);
        f
    }

    #[test]
    fn messages_come_out_whole_whatever_the_pieces() {
        let long = "é".repeat(40_000);
        let mut all = OPEN.to_vec();
        all.extend(plain(1, true, b"one"));
        all.extend(plain(1, false, b"tw"));
        all.extend(plain(9, true, b"hey"));
        all.extend(plain(0, true, b"o"));
        all.extend(plain(1, true, "x".repeat(300).as_bytes()));
        all.extend(plain(1, true, long.as_bytes()));
        all.extend(plain(8, true, b""));
        for size in [1, 7, 1000, all.len()] {
            let (mut r, mut got) = (Reader::default(), Vec::new());
            for c in all.chunks(size) {
                r.feed(c);
                while let Some(m) = r.read() {
                    let end = m == Message::Closed;
                    got.push(m);
                    if end {
                        break;
                    }
                }
            }
            let t = |s: &str| Message::Text(s.into());
            assert_eq!(got, [t("one"), Message::Ping(b"hey".into()), t("two"), t(&"x".repeat(300)), t(&long), Message::Closed], "{size}");
        }
    }

    #[test]
    fn somebody_who_refuses_is_not_listened_to() {
        let mut r = Reader::default();
        r.feed(b"HTTP/1.1 403 Forbidden\r\n\r\n");
        assert_eq!(r.read(), Some(Message::Closed));
        let mut r = Reader::default();
        r.feed(OPEN);
        r.feed(&[0x81, 127, 0xff, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(r.read(), Some(Message::Closed));
    }

    #[test]
    fn what_we_say_is_disguised_as_the_standard_wants() {
        // The example of the standard.
        let hello = [0x81, 0x85, 0x37, 0xfa, 0x21, 0x3d, 0x7f, 0x9f, 0x4d, 0x51, 0x58];
        assert_eq!(text("Hello", [0x37, 0xfa, 0x21, 0x3d]), hello);
        assert_eq!(text(&"a".repeat(200), [0; 4])[1..4], [0xfe, 0, 200]);
    }
}
