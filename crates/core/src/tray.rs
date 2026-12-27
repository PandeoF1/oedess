//! The message applications send to the taskbar to add, change or remove an icon in the notification area.
//!
//! `Shell_NotifyIcon` packs its arguments into this structure with 32-bit handles, whatever the bitness of the caller.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Add,
    Modify,
    Delete,
    SetVersion,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub change: Change,
    pub window: u32,
    pub id: u32,
    pub guid: Option<[u8; 16]>,
    /// The fields below are only there when the application chose to send them.
    pub callback: Option<u32>,
    pub icon: Option<u32>,
    pub tip: Option<String>,
    pub hidden: Option<bool>,
    pub version: u32,
}

const SIGNATURE: u32 = 0x3475_3423;
const NIF_MESSAGE: u32 = 1;
const NIF_ICON: u32 = 2;
const NIF_TIP: u32 = 4;
const NIF_STATE: u32 = 8;
const NIF_GUID: u32 = 0x20;
const NIS_HIDDEN: u32 = 1;

pub fn parse(data: &[u8]) -> Option<Notice> {
    let u = |o: usize| data.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if u(0)? != SIGNATURE {
        return None;
    }
    let change = match u(4)? {
        0 => Change::Add,
        1 => Change::Modify,
        2 => Change::Delete,
        4 => Change::SetVersion,
        _ => return None, // focus requests and the like
    };
    const NID: usize = 8;
    let flags = u(NID + 12)?;
    let has = |f: u32| flags & f != 0;
    let tip = || {
        let raw = data.get(NID + 24..NID + 24 + 256)?;
        let wide: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
        Some(String::from_utf16_lossy(&wide))
    };
    let hidden = || (u(NID + 284)? & NIS_HIDDEN != 0).then_some(u(NID + 280)? & NIS_HIDDEN != 0);
    Some(Notice {
        change,
        window: u(NID + 4)?,
        id: u(NID + 8)?,
        guid: has(NIF_GUID).then(|| data.get(NID + 936..NID + 952)?.try_into().ok()).flatten(),
        callback: if has(NIF_MESSAGE) { u(NID + 16) } else { None },
        icon: if has(NIF_ICON) { u(NID + 20) } else { None },
        tip: if has(NIF_TIP) { tip() } else { None },
        hidden: if has(NIF_STATE) { hidden() } else { None },
        version: u(NID + 800).unwrap_or(0),
    })
}

/// An application asking where its icon is, to open something next to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Whereabouts {
    pub window: u32,
    pub id: u32,
    pub guid: Option<[u8; 16]>,
    /// It asks twice: for the top left corner, then for the bottom right one.
    pub far: bool,
}

pub fn whereabouts(data: &[u8]) -> Option<Whereabouts> {
    let u = |o: usize| data.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if u(0)? != SIGNATURE {
        return None;
    }
    let far = match u(4)? {
        1 => false,
        2 => true,
        _ => return None,
    };
    let guid: [u8; 16] = data.get(24..40)?.try_into().ok()?;
    Some(Whereabouts { window: u(16)?, id: u(20)?, guid: (guid != [0; 16]).then_some(guid), far })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_where_an_icon_is() {
        let mut m = vec![0u8; 40];
        for (o, v) in [(0, SIGNATURE), (4, 2), (8, 40), (16, 0x1234), (20, 7)] {
            m[o..o + 4].copy_from_slice(&u32::to_le_bytes(v));
        }
        assert_eq!(whereabouts(&m), Some(Whereabouts { window: 0x1234, id: 7, guid: None, far: true }));
        m[4] = 9;
        assert_eq!(whereabouts(&m), None);
        assert_eq!(whereabouts(&m[..20]), None);
    }

    fn message(change: u32, flags: u32) -> Vec<u8> {
        let mut m = vec![0u8; 8 + 956];
        let mut put = |o: usize, v: u32| m[o..o + 4].copy_from_slice(&v.to_le_bytes());
        put(0, SIGNATURE);
        put(4, change);
        put(8, 956);
        put(12, 0x1234);
        put(16, 7);
        put(20, flags);
        put(24, 0x8001);
        put(28, 0xabcd);
        put(8 + 800, 4);
        for (i, c) in "Été".encode_utf16().enumerate() {
            m[32 + i * 2..34 + i * 2].copy_from_slice(&c.to_le_bytes());
        }
        m
    }

    #[test]
    fn reads_what_was_sent_and_nothing_else() {
        let n = parse(&message(0, NIF_MESSAGE | NIF_ICON | NIF_TIP)).unwrap();
        assert_eq!((n.change, n.window, n.id), (Change::Add, 0x1234, 7));
        assert_eq!((n.callback, n.icon, n.tip.as_deref()), (Some(0x8001), Some(0xabcd), Some("Été")));
        assert_eq!(parse(&message(1, NIF_ICON)).unwrap().tip, None);
        assert_eq!(parse(&message(4, 0)).unwrap().version, 4);
    }

    #[test]
    fn foreign_or_short_messages_are_ignored() {
        assert_eq!(parse(&[]), None);
        assert_eq!(parse(&[0; 964]), None);
        let m = message(0, 0xff);
        for n in 0..m.len() {
            parse(&m[..n]);
        }
    }
}
