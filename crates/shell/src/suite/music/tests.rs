//! The real window, with everything around it made up: an account, a player, and a desktop nobody sees.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use windows::Win32::System::StationsAndDesktops::*;

use oedess_core::config::{Knob, LOOKS, Row};
use oedess_core::geom::Rect;

use super::*;
use crate::sys::spotify::FAKE;
use crate::views::settings::{ACCENTS, CLEAR, FROSTED, SMOKED};
use crate::window::SEEN;

type Asked = Arc<Mutex<Vec<String>>>;

fn song(at: &str, n: usize) -> String {
    let covers: Vec<String> = [64, 300, 640].map(|s| format!(r#"{{"url":"{at}img/{}/{s}","width":{s}}}"#, n % 9)).into();
    format!(
        r#"{{"uri":"spotify:track:t{n}","name":"Song {n}","duration_ms":200000,"artists":[{{"name":"Ada","uri":"spotify:artist:ada"}}],
        "album":{{"name":"Record","uri":"spotify:album:r{}","images":[{}]}}}}"#,
        n % 9,
        covers.join(",")
    )
}

fn list(at: &str, kind: &str, n: usize) -> String {
    let pictures = format!(r#"[{{"url":"{at}img/{}/300","width":300}}]"#, n % 9);
    let face = if n == 3 { " 😎👨‍👩‍👧" } else { "" };
    format!(
        r#"{{"uri":"spotify:{kind}:{kind}{n}","name":"{kind} {n}{face}","owner":{{"id":"me","display_name":"Me"}},"images":{pictures}}}"#
    )
}

/// What Spotify would answer.
fn answer(at: &str, line: &str) -> (u16, Vec<u8>) {
    let path = line.split(' ').nth(1).unwrap_or_default().trim_start_matches('/');
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let from = query.split('&').find_map(|q| q.strip_prefix("offset=")?.parse::<usize>().ok()).unwrap_or(0);
    let many = |all: usize, each: &dyn Fn(usize) -> String| {
        let items: Vec<String> = (from..(from + 50).min(all)).map(each).collect();
        format!(r#"{{"items":[{}],"total":{all}}}"#, items.join(","))
    };
    // One in seven is gone, and still counts.
    let boxed = |n: usize| if n % 7 == 6 { r#"{"track":null}"#.into() } else { format!(r#"{{"track":{}}}"#, song(at, n)) };
    let text = match path {
        "token" => r#"{"access_token":"k"}"#.into(),
        "me" => r#"{"id":"me","display_name":"Ada Lovelace"}"#.into(),
        "me/playlists" => many(60, &|n| list(at, "playlist", n)),
        "me/albums" => many(12, &|n| format!(r#"{{"album":{}}}"#, list(at, "album", n))),
        "me/following" => format!(r#"{{"artists":{}}}"#, many(3, &|n| list(at, "artist", n))),
        "me/top/artists" => many(5, &|n| list(at, "artist", n)),
        "me/top/tracks" => many(20, &|n| song(at, n)),
        "me/tracks" => many(230, &boxed),
        "me/player/recently-played" => many(30, &boxed),
        "me/player/devices" => {
            r#"{"devices":[{"id":"pc","name":"Oedess","type":"Computer"},{"id":"ph","name":"Phone","type":"Smartphone"}]}"#.into()
        }
        "me/library/contains" => "[true,false]".into(),
        "search" => format!(r#"{{"tracks":{},"artists":{{"items":[]}}}}"#, many(10, &|n| song(at, n + 100))),
        p if p.starts_with("playlists/") && p.ends_with("/items") => many(120, &boxed),
        p if p.starts_with("playlists/") => list(at, "playlist", 1),
        p if p.starts_with("img/") => {
            let mut p = p.split('/').skip(1).map(|v| v.parse::<usize>().unwrap());
            let (n, side) = (p.next().unwrap(), p.next().unwrap());
            let px = crate::preview::cover(n, side);
            let mut b = b"BM".to_vec();
            b.extend(
                [px.len() as u32 + 54, 0, 54, 40, side as u32, (side as i32).wrapping_neg() as u32, 1 | 32 << 16]
                    .iter()
                    .flat_map(|v| v.to_le_bytes()),
            );
            b.extend([0; 24]);
            b.extend(px);
            return (200, b);
        }
        _ => return (204, vec![]),
    };
    (200, text.into_bytes())
}

fn spotify_of_our_own() -> Asked {
    let door = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let at = format!("http://127.0.0.1:{}/", door.local_addr().unwrap().port());
    FAKE.set(at.clone()).unwrap();
    let asked = Asked::default();
    let log = asked.clone();
    std::thread::spawn(move || {
        for s in door.incoming() {
            let (mut s, at, log) = (s.unwrap(), at.clone(), log.clone());
            std::thread::spawn(move || {
                let (mut all, mut part) = (Vec::new(), [0u8; 8192]);
                loop {
                    let text = String::from_utf8_lossy(&all).into_owned();
                    if let Some((head, body)) = text.split_once("\r\n\r\n") {
                        let n = head
                            .lines()
                            .find_map(|l| l.to_lowercase().strip_prefix("content-length: ").map(|n| n.parse::<usize>().unwrap()));
                        if body.len() >= n.unwrap_or(0) {
                            let line = head.lines().next().unwrap_or_default();
                            if !line.contains("/img/") {
                                log.lock().unwrap().push(format!("{line} {body}"));
                            }
                            let (status, b) = answer(&at, line);
                            let _ = write!(s, "HTTP/1.1 {status} x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b.len());
                            let _ = s.write_all(&b);
                            return;
                        }
                    }
                    match s.read(&mut part) {
                        Ok(n) if n > 0 => all.extend_from_slice(&part[..n]),
                        _ => return,
                    }
                }
            });
        }
    });
    asked
}

/// The player: says what it is told to, and keeps what it hears.
fn soloist_of_our_own() -> (std::net::SocketAddr, std::sync::mpsc::Sender<String>, Asked) {
    let door = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let at = door.local_addr().unwrap();
    let (tx, rx) = channel::<String>();
    let heard = Asked::default();
    let log = heard.clone();
    std::thread::spawn(move || {
        let (mut s, _) = door.accept().unwrap();
        let mut part = [0u8; 4096];
        let _ = s.read(&mut part).unwrap();
        s.write_all(b"HTTP/1.1 101 Switching Protocols\r\n\r\n").unwrap();
        let mut ear = s.try_clone().unwrap();
        std::thread::spawn(move || {
            let mut one = |n: usize| {
                let mut b = vec![0u8; n];
                ear.read_exact(&mut b).ok().map(|()| b)
            };
            while let Some(h) = one(2) {
                let (Some(mask), n) = (one(4), (h[1] & 0x7f) as usize) else { break };
                let Some(b) = one(n) else { break };
                log.lock().unwrap().push(b.iter().enumerate().map(|(i, b)| (b ^ mask[i % 4]) as char).collect());
            }
        });
        for t in rx {
            let mut f = vec![0x81, 126];
            f.extend((t.len() as u16).to_be_bytes());
            f.extend(t.as_bytes());
            if s.write_all(&f).is_err() {
                break;
            }
        }
    });
    (at, tx, heard)
}

struct Hand {
    s: Suite,
    h: isize,
}

impl Hand {
    fn beat(&mut self) {
        let mut m = MSG::default();
        while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&m) };
        }
        self.s.events();
        self.s.timers();
        self.s.paint();
        std::thread::sleep(Duration::from_millis(5));
    }

    #[track_caller]
    fn until(&mut self, what: &str, mut ok: impl FnMut(&mut Player) -> bool) {
        let end = Instant::now() + Duration::from_secs(15);
        while !ok(self.s.player(0).unwrap()) {
            if Instant::now() > end {
                let m = &self.s.player(0).unwrap().m;
                let (account, kept, seen) = (&m.account, m.library.len(), &m.toast);
                panic!("never: {what} ({account:?}, {kept} kept, {seen:?}, {:?})", m.now);
            }
            self.beat();
        }
        // And one sees it.
        (0..3).for_each(|_| self.beat());
    }

    /// Lets everything that moves come to rest.
    fn rest(&mut self) {
        for _ in 0..400 {
            self.beat();
            let w = &self.s.wins[0];
            let mut seen = std::collections::HashSet::new();
            let twin = w.s.nodes.iter().find(|n| !seen.insert(n.id));
            assert!(twin.is_none(), "two of the same: {twin:?}");
            if !w.s.dirty && !w.s.moving {
                break;
            }
        }
    }

    #[track_caller]
    fn spot(&self, label: &str) -> (f32, f32) {
        let n =
            self.s.wins[0].s.nodes.iter().rev().find(|n| n.label == label && (n.action.is_some() || n.range.is_some()) && n.rect.w > 4.0);
        let names = || self.s.wins[0].s.nodes.iter().map(|n| n.label.clone()).collect::<Vec<_>>();
        n.unwrap_or_else(|| panic!("no {label} in {:?}", names())).rect.center()
    }

    fn put(&mut self, at: (f32, f32)) {
        let k = self.s.wins[0].s.scale;
        self.s.event(Event::Move(self.h, (at.0 * k) as i32, (at.1 * k) as i32));
    }

    fn click_at(&mut self, at: (f32, f32), right: bool) {
        self.put(at);
        self.beat();
        self.s.event(Event::Down(self.h, right));
        self.s.event(Event::Up(self.h, right));
        self.rest();
    }

    #[track_caller]
    fn click(&mut self, label: &str) {
        let at = self.spot(label);
        self.click_at(at, false);
    }

    /// Goes down the page until it is there.
    #[track_caller]
    fn reach(&mut self, what: &str, want: &Tune) -> Rect {
        let at = |s: &Suite| {
            let n = s.wins[0].s.nodes.iter().find(|n| n.action.as_ref() == Some(&crate::views::music::act(want.clone())));
            n.map(|n| n.rect).filter(|r| r.y > 60.0 && r.bottom() < 560.0)
        };
        for turn in 0..80 {
            if let Some(r) = at(&self.s) {
                return r;
            }
            self.put((700.0, 400.0));
            // To the top first: it may be behind us.
            self.s.event(Event::Wheel(self.h, if turn == 0 { 200.0 } else { -1.0 }));
            self.rest();
        }
        panic!("{what} is nowhere on the page");
    }

    /// Everything that can be set is set, one after the other: it is in the file, one sees it, and all is still in its place.
    fn every_look(&mut self) {
        let text = |k: &'static str, v: &str| Tune::Put(k, Put::Text(v.into()));
        let mut all: Vec<(String, Tune)> = LOOKS.iter().enumerate().map(|(i, _)| (format!("look-{i}"), Tune::Theme(i))).collect();
        let kinds = [Some(&CLEAR), Some(&FROSTED), Some(&SMOKED), None];
        all.extend(kinds.into_iter().enumerate().map(|(i, k)| (format!("glass-{i}"), Tune::Kind(k))));
        for (k, values) in [
            ("ambience", &["accent", "none", "cover"][..]),
            ("accent", &["auto", "cover"]),
            ("glass.tint_color", &["auto"]),
            ("side", &["slim", "off", "wide"]),
            ("player", &["top", "bottom"]),
        ] {
            all.extend(values.iter().map(|v| (format!("{k}-{v}"), text(k, v))));
        }
        for path in ["accent", "glass.tint_color"] {
            all.extend(ACCENTS.iter().map(|a| (String::new(), text(path, a.0))));
        }
        all.push(("compact".into(), Tune::Put("compact", Put::Flag(true))));
        all.push((String::new(), Tune::Put("compact", Put::Flag(false))));
        for r in Row::ALL.iter().chain(Row::ALL) {
            all.push((String::new(), Tune::Row(*r)));
        }
        for (name, t) in all {
            self.click("Appearance");
            let before = self.s.cfg.music.clone();
            let at = self.reach(&format!("{t:?}"), &t).center();
            self.click_at(at, false);
            let now = self.s.cfg.music.clone();
            match &t {
                Tune::Theme(i) => assert!(now.wears(&LOOKS[*i]), "{t:?}"),
                Tune::Kind(k) => assert_eq!(now.glass.number(Knob::Tint).is_some(), k.is_some(), "{t:?}"),
                Tune::Row(r) => assert_ne!(before.rows.contains(r), now.rows.contains(r), "{t:?}"),
                Tune::Put(k, v) => {
                    let (k, file) = (k.rsplit('.').next().unwrap(), std::fs::read_to_string(config_dir().join("config.toml")).unwrap());
                    let v = match v {
                        Put::Text(v) => format!("\"{v}\""),
                        Put::Flag(v) => v.to_string(),
                        Put::Number(v) => v.to_string(),
                    };
                    let there = file.lines().any(|l| l.starts_with(k) && l.contains(&v));
                    assert!(there, "{t:?} not in {file}");
                }
                _ => {}
            }
            let (w, h) = self.s.wins[0].s.size();
            // What is further down the page has no height left.
            let can = |n: &&Node| (n.action.is_some() || n.range.is_some()) && n.rect.w > 0.5 && n.rect.h > 0.5;
            for n in self.s.wins[0].s.nodes.iter().filter(can) {
                let r = n.rect;
                assert!(r.x >= -1.0 && r.right() <= w + 1.0 && r.y >= -1.0 && r.bottom() <= h + 1.0, "{t:?}: {n:?} is outside");
            }
            if !name.is_empty() {
                self.keep(&format!("{name}-page"));
                self.s.player(0).unwrap().m.place = Place::Home;
                self.s.wins[0].s.dirty = true;
                self.keep(&name);
            }
        }
        // The sliders, from one end to the other.
        for (name, k) in [
            ("Strength", "strength"),
            ("Size of the covers", "covers"),
            ("Refraction", "refraction"),
            ("Tint", "tint"),
            ("Dispersion", "dispersion"),
        ] {
            for end in [0.0, 1.0] {
                self.click("Appearance");
                self.put((700.0, 400.0));
                self.s.event(Event::Wheel(self.h, 200.0));
                self.rest();
                let r = loop {
                    let n = self.s.wins[0].s.nodes.iter().find(|n| n.label == name && n.range.is_some()).map(|n| n.rect);
                    if let Some(r) = n.filter(|r| r.y > 60.0 && r.bottom() < 560.0) {
                        break r;
                    }
                    self.s.event(Event::Wheel(self.h, -1.0));
                    self.rest();
                };
                self.click_at((r.x + 1.0 + (r.w - 2.0) * end, r.center().1), false);
                assert!(std::fs::read_to_string(config_dir().join("config.toml")).unwrap().contains(&format!("{k} = ")), "{name}");
                self.s.player(0).unwrap().m.place = Place::Home;
                self.s.wins[0].s.dirty = true;
                self.keep(&format!("{k}-{end}"));
            }
        }
        self.click("Appearance");
        let at = self.reach("oedess", &Tune::Theme(0)).center();
        self.click_at(at, false);
        self.s.player(0).unwrap().m.place = Place::Home;
    }

    fn write(&mut self, t: &str) {
        for c in t.chars() {
            self.s.event(Event::Key(self.h, c.to_ascii_uppercase() as u16));
            self.s.event(Event::Char(self.h, c));
        }
        self.beat();
    }

    fn keep(&mut self, name: &str) {
        self.rest();
        if let (Some(to), Some(i)) = (std::env::var_os("OEDESS_SEEN"), SEEN.take()) {
            crate::gfx::image::save_png(&i, &PathBuf::from(to).join(name).with_extension("png")).unwrap();
        }
        self.s.wins[0].s.dirty = true;
    }
}

#[track_caller]
fn hears(log: &Asked, what: &str) {
    let end = Instant::now() + Duration::from_secs(10);
    while !log.lock().unwrap().iter().any(|l| l.contains(what)) {
        assert!(Instant::now() < end, "{what} not in {:#?}", log.lock().unwrap());
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn one_can_listen_to_music() {
    // Whoever runs the tests may be playing: nothing of this may show, nor take the keyboard.
    let desk = unsafe { CreateDesktopW(w!("oedess-test"), None, None, DESKTOP_CONTROL_FLAGS(0), GENERIC_ALL.0, None) }.unwrap();
    unsafe { SetThreadDesktop(desk) }.unwrap();
    std::fs::create_dir_all(config_dir()).unwrap();
    let file = config_dir().join("config.toml");
    std::fs::write(
        &file,
        format!("# mine\nlanguage = \"en\"\n[motion]\nmode = \"reduced\"\n[music]\nclient_id = \"{}\"\n", "a".repeat(32)),
    )
    .unwrap();
    let asked = spotify_of_our_own();
    spotify::sign_in_for_a_test();

    let mut s = Suite::new().unwrap();
    s.open(Kind::Music, "").unwrap();
    let h = s.wins[0].id();
    // That of a small screen, whatever the one of this computer is.
    let k = s.wins[0].s.scale;
    let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
    unsafe { SetWindowPos(s.wins[0].s.hwnd, None, 0, 0, (984.0 * k) as i32, (688.0 * k) as i32, flags) }.unwrap();
    let mut hand = Hand { s, h };
    hand.until("the library", |p| p.m.library.len() == 75 && p.m.artists.len() == 5);
    hand.until("covers", |p| p.covers.all[1].values().filter(|s| s.id.is_some()).count() >= 4);
    assert!(hand.s.player(0).unwrap().m.account == Account::In("Ada Lovelace".into()));
    hand.keep("home");

    // The third playlist goes first, by hand, and stays there. It has not been opened for that.
    let (from, to) = (hand.spot("playlist 2"), hand.spot("playlist 0"));
    hand.put(from);
    hand.s.event(Event::Down(h, false));
    hand.put((from.0, from.1 - 30.0));
    hand.beat();
    hand.keep("carried");
    hand.put(to);
    hand.beat();
    hand.s.event(Event::Up(h, false));
    hand.rest();
    let names = |p: &Player| p.m.library.iter().take(3).map(|c| c.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(hand.s.player(0).unwrap()), ["playlist 2", "playlist 0", "playlist 1"]);
    assert!(hand.s.player(0).unwrap().m.place == Place::Home && hand.s.player(0).unwrap().m.carry.is_none());
    hand.s.player(0).unwrap().ask(Ask::Library);
    let p = hand.s.player(0).unwrap();
    p.m.library.clear();
    hand.until("the library again", |p| p.m.library.len() == 75);
    assert_eq!(names(hand.s.player(0).unwrap()), ["playlist 2", "playlist 0", "playlist 1"]);

    // The web player: there is only one once there is something to play, and then the whole order reaches it.
    let p = hand.s.player(0).unwrap();
    assert!(p.m.engine == Engine::Ready && p.hidden.is_none());
    p.start("spotify:album:web".into(), "spotify:track:t1".into());
    assert!(p.hidden.is_some() && p.device().is_none());
    p.tell.say(Told::Device("hidden".into()));
    hand.until("the web player", |p| p.device() == Some("hidden"));
    hears(
        &asked,
        r#"PUT /me/player/play?device_id=hidden HTTP/1.1 {"context_uri":"spotify:album:web","offset":{"uri":"spotify:track:t1"}}"#,
    );
    let p = hand.s.player(0).unwrap();
    // An account of before it was asked for the sound: one button brings everything back.
    p.tell.say(Told::SignAgain);
    hand.until("the way in", |p| p.m.account == Account::Out && p.hidden.is_none() && p.m.place == Place::Setup);
    hand.keep("sign-again");
    hand.spot("Sign in to Spotify");
    let p = hand.s.player(0).unwrap();
    p.begin(&"a".repeat(32), Sound::Soloist);
    (p.m.trouble, p.m.now) = (None, says::Now::default());
    hand.until("the account again", |p| p.m.account == Account::In("Ada Lovelace".into()));

    // The other one, chosen from afar for the first time.
    let (at, says, heard) = soloist_of_our_own();
    let tell = hand.s.player(0).unwrap().tell.clone();
    hand.s.player(0).unwrap().soloist = Some(Soloist::meet(at, tell));
    says.send(r#"{"type":"auth_state","logged_in":true,"is_active":false,"device_name":"Oedess"}"#.into()).unwrap();
    hand.until("the player", |p| p.m.engine == Engine::Ready);
    hand.until("its name among the devices", |p| p.device() == Some("pc"));

    // A list, then a song of it.
    hand.click("playlist 1, Me");
    hand.until("its songs", |p| p.m.songs(From::Page).len() >= 40);
    hand.keep("list");
    hand.click("Song 2, Ada");
    hears(
        &asked,
        r#"PUT /me/player/play?device_id=pc HTTP/1.1 {"context_uri":"spotify:playlist:playlist1","offset":{"uri":"spotify:track:t2"}}"#,
    );
    assert_eq!(hand.s.player(0).unwrap().m.now.song.as_ref().unwrap().name, "Song 2");

    // The player says so itself, and the window takes on the colours of the cover.
    let at = FAKE.get().unwrap();
    let state = |uri: &str, name: &str, cover: usize| {
        format!(
            r#"{{"type":"playback_state","status":"playing","item":{{"uri":"{uri}","decorations":{{"identity":{{"name":"{name}"}},
            "visual_identity":{{"cover":[{{"url":"{at}img/{cover}/300","size":"default"}},{{"url":"{at}img/{cover}/640","size":"xlarge"}}]}},
            "creators":[{{"entity":{{"uri":"spotify:artist:ada","decorations":{{"identity":{{"name":"Ada"}}}}}}}}],"playback":{{"duration_ms":200000}}}}}},
            "context":{{"uri":"spotify:playlist:playlist1"}},"position":{{"position_ms":1000,"timestamp_ms":{},"speed":1.0}},"volume":60,"is_active":true,
            "options":{{"shuffle":false,"repeat":"off"}}}}"#,
            spotify::now()
        )
    };
    let before = hand.s.player(0).unwrap().m.tones;
    says.send(state("spotify:track:t2", "Song 2", 2)).unwrap();
    hand.until("the colours", |p| p.m.now.here && p.m.tones != before);
    assert_ne!(hand.s.music.as_ref().unwrap().accent, hand.s.theme.accent);

    // The buttons go to it, and to nobody else.
    hand.click("Play or pause");
    hears(&heard, r#""command":"pause""#);
    hand.click("Shuffle");
    hears(&heard, r#""command":"set_shuffle","enabled":true"#);
    // The one of the list has the same colour, and what the player said before it heard of it changes nothing.
    says.send(state("spotify:track:t2", "Song 2", 2)).unwrap();
    says.send(r#"{"type":"playback_changed","status":"paused"}"#.into()).unwrap();
    hand.until("the pause", |p| p.m.now.status == Status::Paused);
    hand.rest();
    let lit: Vec<_> = hand.s.wins[0].s.nodes.iter().filter(|n| n.label == "Shuffle").map(|n| n.checked).collect();
    assert_eq!(lit, [Some(true), Some(true)]);
    hand.keep("shuffled");
    // To play the list is to play any song of it.
    let songs = hand.s.player(0).unwrap().m.lists[&Place::Open("spotify:playlist:playlist1".into())].songs.len();
    assert!(songs > 1 && !hand.s.player(0).unwrap().any_of("spotify:playlist:playlist1").is_empty());
    hand.click("Next");
    hears(&heard, r#""command":"skip_next""#);
    let (x, y) = hand.spot("Volume");
    hand.put((x, y));
    hand.s.event(Event::Down(h, false));
    hand.put((x + 400.0, y + 90.0));
    hand.s.event(Event::Up(h, false));
    hears(&heard, r#""command":"set_volume","volume":100"#);
    let (x, y) = hand.spot("Position in the song");
    hand.click_at((x, y), false);
    hears(&heard, r#""command":"seek","position_ms":"#);
    // The keyboard too.
    hand.s.event(Event::Key(h, VK_SPACE.0));
    hears(&heard, r#""command":"play""#);

    // A long list is read as one goes down.
    hand.click("Liked Songs");
    hand.until("what one likes", |p| p.m.songs(From::Page).len() == 43);
    for _ in 0..60 {
        hand.put((700.0, 400.0));
        hand.s.event(Event::Wheel(h, -3.0));
        hand.beat();
    }
    hand.until("the rest of it", |p| p.m.songs(From::Page).len() == 230 - 32);
    hand.keep("liked");
    let first = hand.s.wins[0].s.nodes.iter().filter(|n| n.label.starts_with("Song ")).count();
    assert!((5..40).contains(&first), "only what is in sight: {first}");

    // Any letter looks for something.
    hand.write("moon");
    assert_eq!(hand.s.player(0).unwrap().m.place, Place::Search);
    hand.until("something", |p| p.m.found.is_some());
    hears(&asked, "GET /search?q=moon&");
    assert_eq!(asked.lock().unwrap().iter().filter(|l| l.contains("GET /search")).count(), 1);
    hand.keep("search");
    hand.click("Song 101, Ada");
    hears(&asked, r#"{"uris":["spotify:track:t100","spotify:track:t101""#);

    // The menu of a song.
    let at = hand.spot("Song 103, Ada");
    hand.click_at(at, true);
    hand.keep("menu");
    hand.click("Like");
    hears(&asked, "PUT /me/library?uris=spotify%3Atrack%3At103 ");
    let at = hand.spot("Song 103, Ada");
    hand.click_at(at, true);
    hand.click("Add to a playlist…");
    hand.click("playlist 4");
    hears(&asked, r#"POST /playlists/playlist4/items HTTP/1.1 {"uris":["spotify:track:t103"]}"#);

    // A theme, a slider: in the file, next to what was there.
    hand.click("Appearance");
    hand.click("Midnight");
    hand.keep("midnight");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.starts_with("# mine") && text.contains("#7c9cff") && text.contains("tint_color"), "{text}");
    // That of oedess follows the settings, those that change afterwards too.
    hand.click("Œdess");
    let same = |s: &Suite| {
        let (m, t) = (s.music.as_ref().unwrap(), &s.theme);
        (m.accent, m.window) == (t.accent, t.window)
    };
    assert!(same(&hand.s) && !std::fs::read_to_string(&file).unwrap().contains("tint_color"));
    let (accent, frost) = (hand.s.theme.accent, hand.s.theme.window.frost);
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("accent = \"#d65cc6\"\n{text}\n[glass.windows]\nblur = 0.9\n")).unwrap();
    hand.s.reload();
    assert!(hand.s.theme.accent != accent && hand.s.theme.window.frost != frost && same(&hand.s));
    hand.keep("oedess");
    // A glass of its own, then that of the others again.
    let at = hand.spot("Strength");
    hand.put(at);
    hand.s.event(Event::Wheel(h, -4.0));
    hand.rest();
    hand.keep("glass");
    hand.click("Smoked");
    assert!(!same(&hand.s));
    hand.click("Follow");
    assert!(same(&hand.s));
    hand.s.event(Event::Wheel(h, 9.0));
    hand.rest();
    hand.click("Strength");
    assert!(std::fs::read_to_string(&file).unwrap().contains("strength = 0.5"));

    // The library is as wide as one likes, down to its covers, and goes away.
    let side = |hand: &Hand| {
        let (w, c) = (&hand.s.wins[0], &hand.s.cfg.music);
        crate::views::music::layout(w.s.size(), c, true).side.map(|r| r.w)
    };
    let carry = |hand: &mut Hand, to: f32| {
        let from = hand.spot("Width of the library");
        hand.put(from);
        hand.beat();
        hand.s.event(Event::Down(h, false));
        for k in 1..=5 {
            hand.put((from.0 + (to - from.0) * k as f32 / 5.0, from.1));
            hand.beat();
        }
        hand.s.event(Event::Up(h, false));
        hand.rest();
        side(hand)
    };
    assert_eq!(side(&hand), Some(244.0));
    let wider = carry(&mut hand, 340.0).unwrap();
    assert!((wider - 328.0).abs() <= 3.0, "{wider}");
    hand.keep("library-wider");
    let file_says = |what: &str| std::fs::read_to_string(&file).unwrap().contains(what);
    assert!(file_says(&format!("side_width = {wider:?}")));
    hand.click("Show or hide the library");
    assert!(side(&hand).is_none() && file_says("side = \"off\""));
    hand.keep("library-away");
    hand.click("Show or hide the library");
    assert_eq!(side(&hand), Some(wider));
    assert_eq!(carry(&mut hand, 90.0), Some(72.0));
    assert_eq!(carry(&mut hand, 260.0).map(|w| w > 200.0), Some(true));
    // Put away by hand, it comes back as wide as it was, not as narrow as it became on the way.
    let before = carry(&mut hand, 256.0);
    assert!(before.is_some_and(|w| w > 240.0));
    assert_eq!(carry(&mut hand, 5.0), None);
    hand.click("Show or hide the library");
    assert_eq!(side(&hand), before);

    hand.every_look();

    // The full view, then closed: the music goes on, and gives back what it no longer needs.
    hand.s.still = false;
    says.send(state("spotify:track:t0", "Song 0", 0)).unwrap();
    hand.until("another song", |p| p.m.now.song.as_ref().is_some_and(|s| s.name == "Song 0"));
    // One gives way to the other, and does not take its place at once.
    let m = &hand.s.player(0).unwrap().m;
    assert!(m.last.as_ref().is_some_and(|s| s.name != "Song 0") && m.turn.value < 1.0 && m.face.value < 1.0);
    if let (Some(to), Some(i)) = (std::env::var_os("OEDESS_SEEN"), SEEN.take()) {
        crate::gfx::image::save_png(&i, &PathBuf::from(to).join("between.png")).unwrap();
    }
    // Each frame of the screen has one of ours.
    assert!(hand.s.wins[0].s.moving && hand.s.sleep().0 == 0);
    hand.rest();
    let p = hand.s.player(0).unwrap();
    assert!(p.m.face.settled() && p.m.face.target == 1.0 && p.faceless.is_none());
    // Then it rests: twice a second for the time that passes, and no more.
    let (end, mut drawn) = (Instant::now() + Duration::from_secs(2), 0);
    while Instant::now() < end {
        drawn += hand.s.wins[0].s.dirty as u32;
        assert!(!hand.s.wins[0].s.moving);
        hand.beat();
    }
    println!("{drawn} frames in two seconds");
    assert!(drawn <= 8, "{drawn} frames in two seconds");
    hand.s.still = true;
    // Another window had the whole screen, and ours was not to be drawn for a while. It comes to the front: that is over.
    (hand.s.wins[0].not_before, hand.s.game) = (Some(Instant::now() + Duration::from_millis(700)), true);
    hand.s.wins[0].s.dirty = true;
    hand.s.event(Event::Focus(h));
    hand.beat();
    assert!(!hand.s.wins[0].s.dirty && !hand.s.game);
    // In the list of Alt+Tab, its glass shows the wallpaper: here a black one, and something green between the two.
    let plain = |hand: &Hand, px: [u8; 4]| {
        let image = crate::gfx::image::Image { w: 64, h: 64, px: px.repeat(64 * 64) };
        crate::gfx::backdrop::Backdrop::from_image(&hand.s.p.gfx, &image, 0.0).unwrap()
    };
    let (black, green) = (plain(&hand, [0, 0, 0, 255]), plain(&hand, [0, 255, 0, 255]));
    let n = hand.s.wall(0);
    hand.s.walls[n].picture = Some(black);
    let mut b = crate::behind::Behind::new(&hand.s.p.gfx, hand.s.wins[0].s.hwnd, 0).unwrap();
    (b.picture, b.area, b.resting) = (Some(green), hand.s.wins[0].s.screen_rect(), true);
    let had = hand.s.wins[0].behind.replace(b);
    let glass = hand.s.wins[0].s.picture.target;
    hand.s.wins[0].s.picture.jump(1.0);
    let greens = |hand: &mut Hand| {
        (hand.s.wins[0].s.dirty, hand.s.wins[0].s.stale) = (true, true);
        hand.rest();
        let i = SEEN.take().unwrap();
        i.px.chunks_exact(4).map(|p| p[1] as u64).sum::<u64>() / (i.w * i.h) as u64
    };
    let before = greens(&mut hand);
    let pose = crate::sys::suite::Pose::new();
    let during = greens(&mut hand);
    drop(pose);
    let after = greens(&mut hand);
    println!("green through the glass: {before}, {during} while it poses, then {after}");
    assert!(during + 20 < before && after.abs_diff(before) <= 2);
    // About to come to the front, it is drawn at once with what will be behind it there: nothing but the wallpaper.
    hand.s.wins[0].front = false;
    SEEN.take();
    hand.s.event(Event::Message(WM_READY, h as usize, 0));
    let i = SEEN.take().expect("drawn before it answers");
    let ready = i.px.chunks_exact(4).map(|p| p[1] as u64).sum::<u64>() / (i.w * i.h) as u64;
    assert!(ready.abs_diff(during) <= 4, "{ready}, not {during}");
    hand.s.wins[0].front = true;
    hand.s.wins[0].behind = had;
    hand.s.wins[0].s.picture.jump(glass);
    hand.click("Full view");
    hand.until("the large cover", |p| p.covers.all[2].values().any(|s| s.id.is_some()));
    hand.keep("stage");
    // Unless one has asked for it to stop.
    hand.s.cfg.music.background = false;
    assert!(!hand.s.music_hides(0) && !hand.s.wins[0].hidden);
    hand.s.cfg.music.background = true;
    hand.s.event(Event::Close(h));
    hand.beat();
    assert!(hand.s.wins.len() == 1 && hand.s.wins[0].hidden && !unsafe { IsWindowVisible(hand.s.wins[0].s.hwnd) }.as_bool());
    assert!(hand.s.player(0).unwrap().covers.all.iter().all(|a| a.is_empty()));
    // Nothing is left to do until somebody speaks.
    let end = Instant::now() + Duration::from_secs(8);
    while hand.s.sleep().0 < 60_000 {
        assert!(Instant::now() < end, "still busy: {}", hand.s.sleep().0);
        hand.beat();
    }
    hand.s.open(Kind::Music, "").unwrap();
    hand.beat();
    assert!(hand.s.wins.len() == 1 && !hand.s.wins[0].hidden);
    hand.until("its covers again", |p| p.covers.all.iter().flat_map(|a| a.values()).any(|s| s.id.is_some()));

    // Paused, it has no reason to stay.
    says.send(r#"{"type":"playback_changed","status":"paused"}"#.into()).unwrap();
    hand.until("silence", |p| !p.m.now.status.on());
    hand.s.event(Event::Close(h));
    hand.s.events();
    assert!(hand.s.wins.is_empty());
    std::mem::forget(hand);
}
