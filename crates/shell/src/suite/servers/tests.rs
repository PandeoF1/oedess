//! The real window, in front of a panel made up for it, on a desktop nobody sees.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;

use oedess_core::json::Json;
use windows::Win32::Security::Cryptography::{BCRYPT_SHA1_ALG_HANDLE, BCryptHash};
use windows::Win32::System::StationsAndDesktops::*;

use super::*;
use crate::window::SEEN;

const KEY: &str = "ptlc_only_for_this_test";

#[derive(Default)]
struct World {
    asked: Vec<String>,
    /// What each file holds. A folder ends with `/`.
    files: BTreeMap<String, Vec<u8>>,
    lines: Vec<TcpStream>,
    /// What the console was told.
    heard: Vec<String>,
    logs: usize,
}

type Panel = Arc<Mutex<World>>;

fn frame(text: &str) -> Vec<u8> {
    let mut f = vec![0x81, text.len().min(126) as u8];
    // The long way of saying a short length is a mistake.
    if text.len() >= 126 {
        f.extend((text.len() as u16).to_be_bytes());
    }
    f.extend(text.as_bytes());
    f
}

impl World {
    fn tell(&mut self, event: &str, word: &str) {
        let f = frame(&oedess_core::pterodactyl::say(event, Some(word)));
        self.lines.retain_mut(|l| l.write_all(&f).is_ok());
    }

    /// What the panel answers, and with which number.
    fn answer(&mut self, at: &str, line: &str, body: &[u8]) -> (u16, Vec<u8>) {
        let text = String::from_utf8_lossy(body).into_owned();
        let json = Json::parse(&text).unwrap_or(Json::Null);
        let word = |k: &str| json.get(k).and_then(Json::text).unwrap_or_default().to_owned();
        let some = || json.get("files").map(Json::list).unwrap_or_default().iter().filter_map(Json::text);
        let (verb, path) = line.split_once(' ').unwrap();
        let (path, query) = path.split(' ').next().unwrap().split_once('?').unwrap_or((path.split(' ').next().unwrap(), ""));
        let asked = |k: &str| {
            let v = query.split('&').find_map(|q| q.strip_prefix(k)?.strip_prefix('=')).unwrap_or_default();
            v.replace("%2F", "/").replace("%20", " ")
        };
        let ok = |s: String| (200, s.into_bytes());
        let done = (204, vec![]);
        let one = |id: &str, name: &str, status: &str| {
            format!(
                r#"{{"attributes":{{"identifier":"{id}","name":"{name}","node":"n","status":{status},"limits":{{"memory":2048,"disk":10240,"cpu":200}},
                "relationships":{{"allocations":{{"data":[{{"attributes":{{"ip":"10.0.0.1","ip_alias":"play.example.com","port":25565,"is_default":true}}}}]}}}}}}}}"#
            )
        };
        match (verb, path.trim_start_matches("/api/client")) {
            ("GET", "" | "/") => ok(format!(
                r#"{{"data":[{},{},{}],"meta":{{"pagination":{{"total_pages":1}}}}}}"#,
                one("aaaa1111", "Survival", "null"),
                one("bbbb2222", "Creative", "null"),
                one("cccc3333", "Old one", "\"suspended\"")
            )),
            ("GET", "/servers/aaaa1111" | "/servers/cccc3333") => {
                ok(r#"{"meta":{"is_server_owner":true,"user_permissions":["*"]}}"#.into())
            }
            // A guest there: may look, and start it.
            ("GET", "/servers/bbbb2222") => {
                ok(r#"{"meta":{"is_server_owner":false,"user_permissions":["websocket.connect","control.start"]}}"#.into())
            }
            ("GET", p) if p.ends_with("/resources") => {
                ok(r#"{"attributes":{"current_state":"running","resources":{"memory_bytes":734003200,
                "cpu_absolute":42.0,"disk_bytes":1,"network_rx_bytes":0,"network_tx_bytes":0,"uptime":60000}}}"#
                    .into())
            }
            ("GET", p) if p.ends_with("/websocket") => {
                ok(format!(r#"{{"data":{{"token":"pass","socket":"{}/line"}}}}"#, at.replace("http", "ws")))
            }
            ("POST", p) if p.ends_with("/power") => {
                match word("signal").as_str() {
                    "start" => {
                        self.tell("status", "starting");
                        self.tell("console output", "\u{1b}[32mLoading world\u{1b}[0m");
                        self.tell("status", "running");
                    }
                    _ => self.tell("status", "offline"),
                }
                done
            }
            ("POST", p) if p.ends_with("/command") => {
                self.tell("console output", &format!("> {}", word("command")));
                done
            }
            ("GET", p) if p.ends_with("/files/list") => {
                let folder = format!("{}/", asked("directory").trim_end_matches('/'));
                let inside = self.files.iter().filter_map(|(k, v)| {
                    let rest = k.strip_prefix(&folder).filter(|r| !r.is_empty())?;
                    let (name, file) = (rest.trim_end_matches('/'), !rest.ends_with('/'));
                    let kind = if name.ends_with(".zip") { "application/zip" } else { "text/plain" };
                    (!name.contains('/')).then(|| {
                        format!(
                            r#"{{"attributes":{{"name":"{name}","size":{},"is_file":{file},"mimetype":"{kind}","modified_at":"2026-12-01T10:00:00+00:00"}}}}"#,
                            v.len()
                        )
                    })
                });
                ok(format!(r#"{{"data":[{}]}}"#, inside.collect::<Vec<_>>().join(",")))
            }
            ("GET", p) if p.ends_with("/files/contents") => (200, self.files[&asked("file")].clone()),
            ("POST", p) if p.ends_with("/files/write") => {
                self.files.insert(asked("file"), body.to_vec());
                done
            }
            ("POST", p) if p.ends_with("/files/create-folder") => {
                self.files.insert(format!("{}/", join(&word("root"), &word("name"))), vec![]);
                done
            }
            ("PUT", p) if p.ends_with("/files/rename") => {
                let of = |k: &str| join(&word("root"), json.get("files").unwrap().at(0).unwrap().get(k).unwrap().text().unwrap());
                let old = self.files.remove(&of("from")).unwrap();
                self.files.insert(of("to"), old);
                done
            }
            ("POST", p) if p.ends_with("/files/delete") => {
                for f in some() {
                    self.files.remove(&join(&word("root"), f)).unwrap();
                }
                done
            }
            ("POST", p) if p.ends_with("/files/compress") => (403, br#"{"errors":[{"detail":"This server is out of space."}]}"#.to_vec()),
            ("GET", p) if p.ends_with("/files/upload") => ok(format!(r#"{{"attributes":{{"url":"{at}/up?token=t"}}}}"#)),
            ("POST", "/up") => {
                let head = text.find("\r\n\r\n").unwrap();
                let name = text[..head].split("filename=\"").nth(1).unwrap().split('"').next().unwrap();
                let end = body.windows(10).rposition(|w| w == b"\r\n--oedess").unwrap();
                self.files.insert(join(&asked("directory"), name), body[head + 4..end].to_vec());
                (200, vec![])
            }
            _ => (404, br#"{"errors":[{"detail":"Not found."}]}"#.to_vec()),
        }
    }

    /// The machine of the server, at the other end of its console.
    fn line(world: &Panel, mut s: TcpStream, head: &str) {
        let of = |k: &str| head.lines().find_map(|l| l.to_lowercase().starts_with(k).then(|| l.split_once(": ").unwrap().1.to_owned()));
        // It only listens to the page of its own panel.
        assert!(of("origin").unwrap().starts_with("http://127.0.0.1:"));
        let mut sum = [0u8; 20];
        let key = format!("{}258EAFA5-E914-47DA-95CA-C5AB0DC85B11", of("sec-websocket-key").unwrap());
        unsafe { BCryptHash(BCRYPT_SHA1_ALG_HANDLE, None, key.as_bytes(), &mut sum) }.ok().unwrap();
        let sum = oedess_core::outlook::base64(&sum).replace('-', "+").replace('_', "/");
        write!(s, "HTTP/1.1 101 x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {sum}=\r\n\r\n").unwrap();
        let mut known = false;
        loop {
            let mut one = |n: usize| {
                let mut b = vec![0u8; n];
                s.read_exact(&mut b).ok().map(|()| b)
            };
            let Some(h) = one(2) else { return };
            let n = match h[1] & 0x7f {
                126 => one(2).map_or(0, |b| u16::from_be_bytes([b[0], b[1]]) as usize),
                n => n as usize,
            };
            let (Some(mask), Some(b)) = (one(4), one(n)) else { return };
            let b: Vec<u8> = b.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]).collect();
            if h[0] & 0xf == 8 {
                // It has been said goodbye to.
                let _ = s.write_all(&[0x88, 0]);
                world.lock().unwrap().heard.push("bye".into());
                return;
            }
            let text = String::from_utf8(b).unwrap();
            let mut w = world.lock().unwrap();
            w.heard.push(text.clone());
            let mut say = |e: &str, t: &str| s.write_all(&frame(&oedess_core::pterodactyl::say(e, Some(t)))).unwrap();
            if text.contains(r#""auth""#) {
                say("auth success", "");
                if !std::mem::replace(&mut known, true) {
                    say("status", "offline");
                    w.lines.push(s.try_clone().unwrap());
                }
            } else if text.contains("send logs") {
                w.logs += 1;
                say("console output", "Done (3.2s)! For help, type \"help\"");
            } else if text.contains("send stats") {
                say(
                    "stats",
                    r#"{"memory_bytes":0,"cpu_absolute":0,"network":{"rx_bytes":0,"tx_bytes":0},"uptime":0,"state":"offline","disk_bytes":2147483648}"#,
                );
            }
        }
    }
}

fn panel_of_our_own() -> (String, Panel) {
    let door = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let at = format!("http://127.0.0.1:{}", door.local_addr().unwrap().port());
    let world = Panel::default();
    let (own, back) = (world.clone(), at.clone());
    std::thread::spawn(move || {
        for s in door.incoming() {
            let (mut s, at, world) = (s.unwrap(), at.clone(), own.clone());
            std::thread::spawn(move || {
                let (mut all, mut part) = (Vec::new(), [0u8; 8192]);
                let (head, body) = loop {
                    if let Some(i) = all.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8(all[..i].to_vec()).unwrap();
                        let n = head
                            .lines()
                            .find_map(|l| l.to_lowercase().strip_prefix("content-length: ").map(|n| n.parse::<usize>().unwrap()));
                        if all.len() - i - 4 >= n.unwrap_or(0) {
                            break (head, all[i + 4..].to_vec());
                        }
                    }
                    match s.read(&mut part) {
                        Ok(n) if n > 0 => all.extend_from_slice(&part[..n]),
                        _ => return,
                    }
                };
                let line = head.lines().next().unwrap();
                if line.contains("/line") {
                    return World::line(&world, s, &head);
                }
                let (status, b) = match line.contains("/up?") || head.contains(&format!("Bearer {KEY}")) {
                    true => {
                        let mut w = world.lock().unwrap();
                        w.asked.push(format!("{line} {}", String::from_utf8_lossy(&body)));
                        w.answer(&at, line, &body)
                    }
                    false => (401, vec![]),
                };
                let _ = write!(s, "HTTP/1.1 {status} x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b.len());
                let _ = s.write_all(&b);
            });
        }
    });
    (back, world)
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

    fn b(&mut self) -> &mut Board {
        self.s.board(0).unwrap()
    }

    #[track_caller]
    fn until(&mut self, what: &str, mut ok: impl FnMut(&mut Board) -> bool) {
        let end = Instant::now() + Duration::from_secs(12);
        while !ok(self.b()) {
            if Instant::now() > end {
                let m = &self.b().m;
                panic!("never: {what} ({:?}, {:?}, {:?}, {:?}, on {})", m.door, m.trouble, m.cut, m.toast, m.on);
            }
            self.beat();
        }
        (0..3).for_each(|_| self.beat());
    }

    /// What goes by this name, or begins with it.
    fn find(&self, label: &str) -> Option<(f32, f32)> {
        let all = || self.s.wins[0].s.nodes.iter().rev().filter(|n| n.action.is_some() && n.rect.w > 4.0);
        all().find(|n| n.label == label).or_else(|| all().find(|n| n.label.starts_with(label))).map(|n| n.rect.center())
    }

    #[track_caller]
    fn spot(&self, label: &str) -> (f32, f32) {
        let all = || self.s.wins[0].s.nodes.iter().map(|n| &n.label).collect::<Vec<_>>();
        self.find(label).unwrap_or_else(|| panic!("no {label} in {:?}", all()))
    }

    fn click_at(&mut self, at: (f32, f32), right: bool) {
        let k = self.s.wins[0].s.scale;
        self.s.event(Event::Move(self.h, (at.0 * k) as i32, (at.1 * k) as i32));
        self.beat();
        self.s.event(Event::Down(self.h, right));
        self.s.event(Event::Up(self.h, right));
        (0..3).for_each(|_| self.beat());
    }

    #[track_caller]
    fn click(&mut self, label: &str) {
        // What has just been asked for may take a frame or two to be there.
        let end = Instant::now() + Duration::from_secs(3);
        while Instant::now() < end && self.find(label).is_none() {
            self.beat();
        }
        // Not twice at the same place within a moment, unless it is meant.
        self.s.wins[0].clicks.2 = (-100.0, -100.0);
        self.click_at(self.spot(label), false);
    }

    #[track_caller]
    fn open(&mut self, label: &str) {
        self.click(label);
        // However long the pictures took in between, on a busy computer: the second click is a quick one.
        self.s.wins[0].clicks.1 = Instant::now();
        self.s.event(Event::Down(self.h, false));
        self.s.event(Event::Up(self.h, false));
        (0..3).for_each(|_| self.beat());
    }

    /// Takes something of the list along, and lets go of it further on. `seen`: what the picture taken on the way is called.
    #[track_caller]
    fn carry(&mut self, label: &str, by: (f32, f32), seen: &str) {
        let (at, k) = (self.spot(label), self.s.wins[0].s.scale);
        for n in 0..=4 {
            let (x, y) = (at.0 + by.0 * n as f32 * 0.25, at.1 + by.1 * n as f32 * 0.25);
            self.s.event(Event::Move(self.h, (x * k) as i32, (y * k) as i32));
            self.beat();
            if n == 0 {
                self.s.event(Event::Down(self.h, false));
            }
        }
        if !seen.is_empty() {
            self.beat();
            self.keep(seen);
        }
        self.s.event(Event::Up(self.h, false));
        (0..3).for_each(|_| self.beat());
    }

    /// The menu of a file, and a choice of it.
    #[track_caller]
    fn choose(&mut self, file: &str, what: &str) {
        self.click_at(self.spot(file), true);
        self.click(what);
    }

    fn key(&mut self, k: VIRTUAL_KEY) {
        self.s.event(Event::Key(self.h, k.0));
        self.beat();
    }

    fn write(&mut self, t: &str) {
        for c in t.chars() {
            self.s.event(Event::Key(self.h, 0xe8));
            self.s.event(Event::Char(self.h, c));
        }
        self.beat();
    }

    fn names(&mut self) -> Vec<String> {
        self.b().m.folder.all.iter().map(|e| e.item.name.clone()).collect()
    }

    fn screen(&mut self) -> String {
        let t = &self.b().m.term;
        t.copy((t.span().0, 0), (t.span().1 - 1, t.size().0 - 1))
    }

    fn keep(&mut self, name: &str) {
        if let (Some(to), Some(i)) = (std::env::var_os("OEDESS_SEEN"), SEEN.take()) {
            crate::gfx::image::save_png(&i, &std::path::PathBuf::from(to).join(name).with_extension("png")).unwrap();
        }
    }
}

#[test]
fn a_server_is_looked_after() {
    let desk = unsafe { CreateDesktopW(w!("oedess-test-servers"), None, None, DESKTOP_CONTROL_FLAGS(0), GENERIC_ALL.0, None) }.unwrap();
    unsafe { SetThreadDesktop(desk) }.unwrap();
    let (at, world) = panel_of_our_own();
    for (f, text) in
        [("/server.properties", "motd=Hi\r\nmax-players=20\r\n"), ("/old.log", "x"), ("/world/", ""), ("/world/level.dat", "\0\u{1}")]
    {
        world.lock().unwrap().files.insert(f.into(), text.into());
    }
    let asked = |what: &str| world.lock().unwrap().asked.iter().filter(|a| a.contains(what)).count();
    let file = |name: &str| world.lock().unwrap().files.get(name).map(|b| String::from_utf8_lossy(b).into_owned());

    let mut s = Suite::new().unwrap();
    (s.lang, s.still) = (Lang::En, true);
    s.open(Kind::Servers, "").unwrap();
    let h = s.wins[0].id();
    let k = s.wins[0].s.scale;
    let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
    unsafe { SetWindowPos(s.wins[0].s.hwnd, None, 0, 0, (984.0 * k) as i32, (688.0 * k) as i32, flags) }.unwrap();
    let mut hand = Hand { s, h };

    // At the door: a key of the administration is not even sent, a wrong one is refused, and neither is kept.
    hand.beat();
    hand.write(&at);
    hand.key(VK_TAB);
    hand.write("ptla_admin");
    hand.key(VK_RETURN);
    assert_eq!((hand.b().m.wrong, asked("")), (Some(S::PteroAdminKey), 0));
    hand.click("Client API key (ptlc_…)");
    hand.write("ptlc_wrong");
    hand.key(VK_RETURN);
    hand.until("a refusal", |b| b.m.trouble == Some(Trouble::Key));
    assert!(Account::load().is_none());
    hand.keep("door");
    hand.click("Client API key (ptlc_…)");
    hand.write(KEY);
    hand.click("Connect");
    hand.until("the servers", |b| b.m.all.len() == 3 && b.m.door == Door::Open);
    assert_eq!(Account::load().unwrap().panel, at);
    let sealed = std::fs::read(crate::sys::local_dir().join("pterodactyl.key")).unwrap();
    assert!(!sealed.windows(4).any(|w| w == b"ptlc"));

    // The console: what was there, then what comes. The others are asked how they are.
    hand.until("the console", |b| b.m.on && b.m.usage.get("aaaa1111").is_some_and(|u| u.disk > 0));
    hand.until("what one may do", |b| b.m.may(Power::Start));
    hand.until("the others", |b| b.m.usage.get("bbbb2222").is_some_and(|u| u.cpu == 42.0));
    assert!(hand.screen().contains("Done (3.2s)!"));
    // Nobody reads commands while it is off, and what was typed stays.
    hand.write("early");
    hand.key(VK_RETURN);
    assert_eq!((hand.b().m.words.as_str(), asked("/command")), ("early", 0));
    hand.key(VK_ESCAPE);
    hand.click("Start");
    hand.until("it runs", |b| b.m.may(Power::Stop) && !b.m.may(Power::Start));
    assert!(hand.screen().contains("Loading world") && hand.screen().contains("The server is running."));
    hand.write("say \"hi\"");
    hand.key(VK_RETURN);
    hand.until("the command", |b| b.m.words.is_empty() && b.said == ["say \"hi\""]);
    let end = Instant::now() + Duration::from_secs(5);
    while !hand.screen().contains("> say \"hi\"") {
        assert!(Instant::now() < end, "{}", hand.screen());
        hand.beat();
    }
    hand.key(VK_UP);
    assert_eq!(hand.b().m.words, "say \"hi\"");
    hand.key(VK_ESCAPE);
    for n in 0..60 {
        let stats = format!(
            r#"{{"memory_bytes":{},"cpu_absolute":{},"network":{{"rx_bytes":{},"tx_bytes":5}},"uptime":{n}000,"state":"running","disk_bytes":2147483648}}"#,
            (900 + n * 9) << 20,
            40 + n % 7 * 12,
            n * 90_000
        );
        let mut w = world.lock().unwrap();
        w.tell("stats", &stats);
        w.tell("console output", &format!("[12:00:{n:02}] line {n}"));
    }
    hand.until("the measures", |b| b.m.past.cpu.len() >= 60);
    hand.keep("console");
    // Up through what has gone by, and back to now.
    let over = {
        let l = hand.s.servers_layout(0);
        l.body.center()
    };
    hand.click_at(over, false);
    hand.s.event(Event::Wheel(h, 5.0));
    hand.beat();
    assert!(hand.b().m.first.is_some());
    hand.click("To the latest lines");
    assert!(hand.b().m.first.is_none());

    // A pass that ends is renewed, and nothing is said twice.
    world.lock().unwrap().tell("token expiring", "");
    let end = Instant::now() + Duration::from_secs(5);
    while world.lock().unwrap().heard.iter().filter(|t| t.contains(r#""auth""#)).count() < 2 {
        assert!(Instant::now() < end);
        hand.beat();
    }
    (0..20).for_each(|_| hand.beat());
    assert_eq!(world.lock().unwrap().logs, 1);
    // A line that is cut comes back by itself.
    for l in world.lock().unwrap().lines.drain(..) {
        l.shutdown(std::net::Shutdown::Both).unwrap();
    }
    hand.until("it is cut", |b| !b.m.on);
    hand.until("it is back", |b| b.m.on);

    // The last resort is asked about first.
    hand.until("how it is", |b| b.m.may(Power::Start));
    world.lock().unwrap().tell("status", "running");
    hand.until("it runs again", |b| b.m.may(Power::Kill));
    hand.click("Kill");
    assert_eq!((hand.s.wins[0].doubt, asked("kill")), (Some(Doubt::Kill), 0));
    hand.keep("kill");
    hand.click("Cancel");
    assert!(hand.s.wins[0].doubt.is_none() && asked("kill") == 0);
    hand.click("Kill");
    hand.click("Kill");
    hand.until("it is dead", |b| b.m.may(Power::Start));
    assert_eq!(asked(r#"{"signal":"kill"}"#), 1);

    // The files, and one of them.
    hand.click("Files");
    hand.until("the files", |b| b.m.folder.all.len() == 3);
    assert_eq!(hand.names(), ["world", "old.log", "server.properties"]);
    hand.keep("files");
    hand.open("server.properties");
    hand.until("the text", |b| b.m.paper.as_ref().is_some_and(|p| p.text.is_some()));
    hand.key(VK_DOWN);
    hand.key(VK_END);
    hand.key(VK_BACK);
    hand.write("5");
    hand.keep("paper");
    // Neither the window nor the file goes without a question.
    hand.s.event(Event::Close(h));
    hand.beat();
    assert!(hand.s.wins[0].doubt == Some(Doubt::CloseWindow) && !hand.s.wins[0].closing);
    hand.click("Cancel");
    hand.key(VK_ESCAPE);
    assert!(hand.s.wins[0].doubt == Some(Doubt::Drop) && hand.b().m.paper.is_some());
    hand.click("Cancel");
    hand.click("Save");
    hand.until("it is saved", |b| !b.changed() && b.m.paper.as_ref().is_some_and(|p| !p.saving));
    assert_eq!(file("/server.properties").unwrap(), "motd=Hi\r\nmax-players=25\r\n");
    hand.key(VK_ESCAPE);
    assert!(hand.b().m.paper.is_none());

    // What is no text is said to be none, and folders open.
    hand.open("world");
    hand.until("the folder", |b| b.m.folder.path == "/world" && b.m.folder.all.len() == 1);
    hand.open("level.dat");
    hand.until("no text", |b| b.m.paper.is_none() && b.m.toast.is_some());
    hand.key(VK_BACK);
    hand.until("back up", |b| b.m.folder.path == "/" && b.m.folder.chosen() == ["world"]);
    hand.click("New folder");
    hand.write("plug/ins");
    hand.key(VK_RETURN);
    hand.until("a new folder", |b| b.m.folder.chosen() == ["plugins"]);
    hand.choose("old.log", "Rename");
    hand.write("older");
    hand.key(VK_RETURN);
    hand.until("a new name", |b| b.m.folder.chosen() == ["older.log"]);
    hand.choose("older.log", "Compress");
    hand.until("the words of the panel", |b| b.m.toast.as_deref() == Some("This server is out of space."));
    hand.choose("older.log", "Delete");
    hand.keep("delete");
    assert!(hand.s.wins[0].doubt == Some(Doubt::Delete) && file("/older.log").is_some());
    hand.click("Delete");
    hand.until("it is gone", |b| b.m.folder.all.len() == 3);
    assert!(file("/older.log").is_none());

    // From this computer: two new ones, then one that would take the place of another.
    let folder = crate::sys::local_dir();
    let own = |n: &str, b: &[u8]| {
        std::fs::write(folder.join(n), b).unwrap();
        folder.join(n).to_string_lossy().into_owned()
    };
    let big: Vec<u8> = (0..300_000u32).map(|n| (n * 7 % 251) as u8).collect();
    let files = vec![own("big.zip", &big), own("empty.txt", b""), own("server.properties", b"new")];
    hand.s.event(Event::Files(h, (500, 400), files));
    hand.beat();
    assert_eq!(hand.s.wins[0].doubt, Some(Doubt::Over));
    hand.click("Cancel");
    hand.until("they are there", |b| b.m.folder.all.len() == 5 && b.loads.is_empty());
    assert!(world.lock().unwrap().files["/big.zip"] == big && file("/empty.txt").unwrap().is_empty());
    assert!(file("/server.properties").unwrap().starts_with("motd"));

    // A guest sees only what a guest may do. Nothing about a server that is suspended can be pressed.
    hand.click("Creative, Running");
    hand.until("the rights of a guest", |b| b.m.rights.can("control.start") && !b.m.rights.can("file.read"));
    let shown = |h: &Hand, l: &str| h.s.wins[0].s.nodes.iter().any(|n| n.label == l && n.action.is_some());
    assert!(!shown(&hand, "Files") && !shown(&hand, "Stop") && !shown(&hand, "Type a command…") && !hand.b().m.files);
    hand.click("Old one, Suspended");
    (0..40).for_each(|_| hand.beat());
    assert!(!shown(&hand, "Start") && !shown(&hand, "Kill"));
    // Only what a client may ask was asked.
    assert_eq!(asked("/api/application"), 0);

    // The list goes in the order one wants, by hand and by the menu, and in groups.
    let order = |h: &mut Hand| {
        let m = &h.b().m;
        let line = |l: &(Line, f32, f32)| match l.0 {
            Line::Server(n, _) => m.all[n].name.clone(),
            Line::Group(g) => format!("[{}]", m.racks.groups[g].name),
            Line::Empty(_) => "-".into(),
        };
        m.lines().iter().map(line).collect::<Vec<_>>()
    };
    assert_eq!(order(&mut hand), ["Survival", "Creative", "Old one"]);
    let at_first = hand.b().m.at;
    hand.carry("Old one,", (0.0, -300.0), "");
    assert_eq!(order(&mut hand), ["Old one", "Survival", "Creative"]);
    // Nothing was opened for that, and what is let go far away stays where it was.
    hand.carry("Creative,", (500.0, -300.0), "");
    assert!(order(&mut hand)[0] == "Old one" && hand.b().m.at == at_first);
    hand.click("New group");
    hand.write("Friends");
    hand.key(VK_RETURN);
    assert_eq!(order(&mut hand), ["Old one", "Survival", "Creative", "[Friends]", "-"]);
    let (from, to) = (hand.spot("Creative,"), hand.spot("Friends,"));
    hand.carry("Creative,", (0.0, to.1 - from.1), "carried");
    assert_eq!(order(&mut hand), ["Old one", "Survival", "[Friends]", "Creative"]);
    hand.choose("Old one,", "Move to “Friends”");
    assert_eq!(order(&mut hand), ["Survival", "[Friends]", "Creative", "Old one"]);
    hand.keep("groups");
    hand.click("Friends,");
    assert_eq!(order(&mut hand), ["Survival", "[Friends]"]);
    hand.click("Friends,");
    hand.choose("Old one,", "New group");
    hand.key(VK_ESCAPE);
    hand.choose("New group,", "Move up");
    assert_eq!(order(&mut hand), ["Survival", "[New group]", "Old one", "[Friends]", "Creative"]);
    hand.choose("New group,", "Ungroup");
    assert_eq!(order(&mut hand), ["Survival", "Old one", "[Friends]", "Creative"]);
    // The panel tells its list again, and another start reads what was kept.
    hand.b().ask(Ask::Servers);
    let end = Instant::now() + Duration::from_secs(1);
    while Instant::now() < end {
        hand.beat();
    }
    assert_eq!(order(&mut hand), ["Survival", "Old one", "[Friends]", "Creative"]);
    assert_eq!(Account::load().unwrap().racks(), hand.b().m.racks);

    // Then it rests until the next look at the others.
    hand.b().quiet_at = Some(Instant::now());
    hand.beat();
    let end = Instant::now() + Duration::from_secs(8);
    while hand.s.sleep().0 < 5_000 {
        assert!(Instant::now() < end, "still busy: {}", hand.s.sleep().0);
        hand.beat();
    }

    // Another start finds the key again; signing out leaves nothing.
    hand.click("Sign out");
    assert!(Account::load().is_some());
    hand.click("Sign out");
    assert!(Account::load().is_none() && hand.b().m.door == Door::Shut && hand.b().m.all.is_empty());
    let end = Instant::now() + Duration::from_secs(5);
    while !world.lock().unwrap().heard.iter().any(|t| t == "bye") {
        assert!(Instant::now() < end, "nobody has hung up");
        hand.beat();
    }
    hand.s.event(Event::Close(h));
    hand.s.events();
    assert!(hand.s.wins.is_empty());
    std::mem::forget(hand);
}

/// A console that says nothing for longer than an answer may take is not a dead line.
#[test]
fn silence_is_no_reason_to_hang_up() {
    let (at, world) = panel_of_our_own();
    let client = crate::sys::http::Client::waiting(1).unwrap();
    let line = client.socket(&format!("{}/line", at.replace("http", "ws")), &format!("Origin: {at}\r\n")).ok().unwrap();
    assert!(line.say(r#"{"event":"auth","args":["x"]}"#));
    assert!(line.hear().unwrap().contains("auth success") && line.hear().unwrap().contains("offline"));
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(4));
        world.lock().unwrap().tell("console output", "still here");
    });
    assert!(line.hear().is_some_and(|t| t.contains("still here")));
    line.hang_up();
    assert_eq!(line.hear(), None);
}
