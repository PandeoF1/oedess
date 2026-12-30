//! What a Pterodactyl panel says to whoever has a server there. What it keeps for its administrators is never asked for.

use crate::calendar::Date;
use crate::json::Json;
use crate::listing::Item;

/// The address of a panel out of whatever was typed or pasted: its page of a server will do. In the clear only at home, where the
/// browser would not do better: the key goes with every question.
pub fn panel(typed: &str) -> Option<String> {
    let typed = typed.trim().to_lowercase();
    let (scheme, rest) = match typed.split_once("://") {
        Some((s @ ("https" | "http"), rest)) => (s, rest),
        Some(_) => return None,
        None => ("https", typed.as_str()),
    };
    let host = rest.split(['/', '?', '#']).next()?;
    let (name, port) = host.split_once(':').unwrap_or((host, "443"));
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '.' || c == '-';
    let good = !name.is_empty() && name.chars().all(plain) && port.parse::<u16>().is_ok_and(|p| p > 0);
    (good && (scheme == "https" || at_home(name))).then(|| format!("{scheme}://{host}"))
}

/// A machine nobody outside can listen to: this one, or one in the same house.
pub fn at_home(host: &str) -> bool {
    host.parse::<std::net::Ipv4Addr>().is_ok_and(|a| a.is_loopback() || a.is_private())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Offline,
    Starting,
    Running,
    Stopping,
}

impl State {
    pub fn from(s: &str) -> Option<Self> {
        Some(match s {
            "offline" | "stopped" => Self::Offline,
            "starting" => Self::Starting,
            "running" => Self::Running,
            "stopping" => Self::Stopping,
            _ => return None,
        })
    }
}

/// Why a server cannot be used at the moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    Suspended,
    Installing,
    Moving,
    Restoring,
    /// The machine it is on is being looked after.
    Maintenance,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Server {
    pub id: String,
    pub name: String,
    pub node: String,
    /// Where its players go.
    pub address: String,
    /// In bytes. 0: as much as there is.
    pub memory: u64,
    pub disk: u64,
    /// In percent of one core. 0: as much as there is.
    pub cpu: f32,
    pub closed: Option<Closed>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Usage {
    pub state: Option<State>,
    pub cpu: f32,
    pub memory: u64,
    /// 0 when nothing says so.
    pub most: u64,
    pub disk: u64,
    /// Since it has started.
    pub down: u64,
    pub up: u64,
    /// In seconds.
    pub uptime: u64,
}

/// What one may do on a server.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rights(Vec<String>);

impl Rights {
    pub fn all() -> Self {
        Self(vec!["*".into()])
    }

    pub fn can(&self, what: &str) -> bool {
        self.0.iter().any(|r| r == "*" || r == what)
    }
}

/// Why there is no answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Nobody answers there.
    Silent,
    /// The key is not one of this panel.
    Key,
    /// Asked too often.
    Slow,
    /// Not the words of a panel. With what a browser would show for it.
    Strange(u32),
    /// In the words of the panel.
    Said(String),
}

fn text(j: &Json, key: &str) -> String {
    j.get(key).and_then(Json::text).unwrap_or_default().to_owned()
}

fn number(j: &Json, key: &str) -> f64 {
    j.get(key).and_then(Json::number).unwrap_or(0.0)
}

fn count(j: &Json, key: &str) -> u64 {
    number(j, key).max(0.0) as u64
}

fn is(j: &Json, key: &str) -> bool {
    matches!(j.get(key), Some(Json::Bool(true)))
}

/// What an answer that is not a good one means.
pub fn trouble(status: u32, body: &str) -> Trouble {
    let said = Json::parse(body).and_then(|j| {
        let detail = j.get("errors")?.at(0)?.get("detail")?.text()?.trim().to_owned();
        (!detail.is_empty()).then_some(detail)
    });
    match (status, said) {
        (401, _) => Trouble::Key,
        (429, _) => Trouble::Slow,
        (_, Some(s)) => Trouble::Said(s),
        (s, None) => Trouble::Strange(s),
    }
}

/// The servers of one page of the list, and how many pages there are.
pub fn servers(j: &Json) -> Option<(Vec<Server>, usize)> {
    let Some(Json::List(all)) = j.get("data") else { return None };
    let pages = j.get("meta").and_then(|m| m.get("pagination")).map_or(1, |p| count(p, "total_pages") as usize);
    Some((all.iter().filter_map(|s| server(s.get("attributes")?)).collect(), pages))
}

fn server(a: &Json) -> Option<Server> {
    const MIB: u64 = 1 << 20;
    let limits = a.get("limits").unwrap_or(&Json::Null);
    let doors = a.get("relationships").and_then(|r| r.get("allocations")?.get("data")).map_or(&[][..], Json::list);
    let doors = || doors.iter().filter_map(|d| d.get("attributes"));
    let door = doors().find(|d| is(d, "is_default")).or_else(|| doors().next());
    let address = door.and_then(|d| {
        // "Every address of the machine" leads nobody there. The name under which its files are reached does.
        let machine = a.get("sftp_details").map_or(String::new(), |s| text(s, "ip"));
        let host = [text(d, "ip_alias"), text(d, "ip"), machine].into_iter().find(|h| !matches!(h.as_str(), "" | "0.0.0.0" | "::"))?;
        Some(format!("{host}:{}", count(d, "port")))
    });
    let address = address.unwrap_or_default();
    let status = text(a, "status");
    let closed = match status.as_str() {
        _ if is(a, "is_suspended") || status == "suspended" => Some(Closed::Suspended),
        _ if is(a, "is_installing") => Some(Closed::Installing),
        "installing" | "install_failed" | "reinstall_failed" => Some(Closed::Installing),
        "restoring_backup" => Some(Closed::Restoring),
        _ if is(a, "is_transferring") => Some(Closed::Moving),
        _ if is(a, "is_node_under_maintenance") => Some(Closed::Maintenance),
        _ => None,
    };
    let id = text(a, "identifier");
    // It becomes a part of addresses.
    (!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).then(|| Server {
        id,
        name: text(a, "name"),
        node: text(a, "node"),
        address,
        memory: count(limits, "memory") * MIB,
        disk: count(limits, "disk") * MIB,
        cpu: number(limits, "cpu") as f32,
        closed,
    })
}

/// What the answer about one server allows.
pub fn rights(j: &Json) -> Option<Rights> {
    let m = j.get("meta")?;
    if is(m, "is_server_owner") {
        return Some(Rights::all());
    }
    Some(Rights(m.get("user_permissions")?.list().iter().filter_map(|p| Some(p.text()?.to_owned())).collect()))
}

/// What a server uses, as the panel says it now and then.
pub fn resources(j: &Json) -> Option<Usage> {
    let a = j.get("attributes")?;
    let r = a.get("resources")?;
    Some(Usage {
        state: State::from(&text(a, "current_state")),
        down: count(r, "network_rx_bytes"),
        up: count(r, "network_tx_bytes"),
        ..usage(r)
    })
}

/// The same, as its machine says it every second.
fn stats(j: &Json) -> Usage {
    let n = j.get("network").unwrap_or(&Json::Null);
    Usage { state: State::from(&text(j, "state")), down: count(n, "rx_bytes"), up: count(n, "tx_bytes"), ..usage(j) }
}

fn usage(r: &Json) -> Usage {
    Usage {
        cpu: number(r, "cpu_absolute") as f32,
        memory: count(r, "memory_bytes"),
        most: count(r, "memory_limit_bytes"),
        disk: count(r, "disk_bytes"),
        uptime: count(r, "uptime") / 1000,
        ..Usage::default()
    }
}

/// What the machine of a server says on the line of its console.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    /// The door is open.
    In,
    /// The pass is about to end, or has.
    Pass,
    /// It is not taken.
    Refused(String),
    State(State),
    Usage(Usage),
    /// Something the server has written.
    Line(String),
    /// Something its machine has to say about it.
    Machine(String),
    Error(String),
}

pub fn heard(message: &str) -> Option<Said> {
    let j = Json::parse(message)?;
    let word = || j.get("args").and_then(|a| a.at(0)?.text()).unwrap_or_default().to_owned();
    Some(match j.get("event")?.text()? {
        "auth success" => Said::In,
        "token expiring" | "token expired" => Said::Pass,
        "jwt error" => Said::Refused(word()),
        "status" => Said::State(State::from(&word())?),
        "stats" => Said::Usage(stats(&Json::parse(&word())?)),
        "console output" | "install output" | "transfer logs" => Said::Line(word()),
        "daemon message" => Said::Machine(word()),
        "daemon error" => Said::Error(word()),
        _ => return None,
    })
}

/// What is said to it.
pub fn say(event: &str, word: Option<&str>) -> String {
    let args = word.into_iter().map(|w| Json::Text(w.into())).collect();
    Json::Object(vec![("event".into(), Json::Text(event.into())), ("args".into(), Json::List(args))]).to_string()
}

/// The pass for that line, and where it is.
pub fn pass(j: &Json) -> Option<(String, String)> {
    let d = j.get("data")?;
    Some((d.get("token")?.text()?.to_owned(), d.get("socket")?.text()?.to_owned()))
}

/// Where a file can be fetched from or sent to for a few minutes.
pub fn signed(j: &Json) -> Option<String> {
    Some(j.get("attributes")?.get("url")?.text()?.to_owned())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    Folder,
    /// Can be read, and written again.
    Text,
    /// Can be unpacked where it is.
    Archive,
    #[default]
    Other,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub item: Item,
    pub kind: Kind,
}

/// What a folder holds.
pub fn files(j: &Json) -> Option<Vec<Entry>> {
    let Some(Json::List(all)) = j.get("data") else { return None };
    Some(all.iter().filter_map(|f| entry(f.get("attributes")?)).collect())
}

fn entry(a: &Json) -> Option<Entry> {
    const PACKED: [&str; 13] = [
        "application/vnd.rar",
        "application/x-rar-compressed",
        "application/x-tar",
        "application/x-br",
        "application/x-bzip2",
        "application/gzip",
        "application/x-gzip",
        "application/x-lzip",
        "application/x-sz",
        "application/x-xz",
        "application/zstd",
        "application/zip",
        "application/x-7z-compressed",
    ];
    let (name, mime) = (text(a, "name"), text(a, "mimetype"));
    // A name is one step of a path, and never more.
    if name.is_empty() || name == "." || name == ".." || name.contains('/') {
        return None;
    }
    let mime = mime.split(';').next().unwrap_or_default();
    let folder = !is(a, "is_file");
    let kind = match mime {
        _ if folder => Kind::Folder,
        m if PACKED.contains(&m) => Kind::Archive,
        "application/jar" | "application/octet-stream" | "inode/directory" => Kind::Other,
        "image/svg+xml" => Kind::Text,
        m if ["image/", "audio/", "video/", "font/"].iter().any(|k| m.starts_with(k)) => Kind::Other,
        _ => Kind::Text,
    };
    let modified = moment(&text(a, "modified_at")).unwrap_or(0);
    let item = Item { hidden: name.starts_with('.'), name, folder, size: if folder { 0 } else { count(a, "size") }, modified };
    Some(Entry { item, kind })
}

/// Seconds since 1970 out of `2020-06-30T12:26:32+02:00`.
pub fn moment(s: &str) -> Option<i64> {
    let part = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let day = Date::new(part(0, 4)? as i32, part(5, 7)? as u32, part(8, 10)? as u32);
    let days = day.number() - Date::new(1970, 1, 1).number();
    let zone = s.get(19..).unwrap_or_default().trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let off = match zone.as_bytes().first() {
        Some(sign @ (b'+' | b'-')) => {
            let of = |a: usize, b: usize| zone.get(a..b).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            (of(1, 3) * 3600 + of(4, 6) * 60) * if *sign == b'-' { -1 } else { 1 }
        }
        _ => 0,
    };
    Some(days * 86400 + part(11, 13)? * 3600 + part(14, 16)? * 60 + part(17, 19)? - off)
}

/// A name inside of a folder. Folders start with `/`, and only the first one ends with it.
pub fn join(folder: &str, name: &str) -> String {
    format!("{}/{name}", folder.trim_end_matches('/'))
}

pub fn above(folder: &str) -> Option<String> {
    let (up, last) = folder.trim_end_matches('/').rsplit_once('/')?;
    (!last.is_empty()).then(|| if up.is_empty() { "/".into() } else { up.into() })
}

/// Each folder on the way to this one, with its path. The first of all has no name.
pub fn steps(folder: &str) -> Vec<(String, String)> {
    let mut out = vec![(String::new(), "/".to_owned())];
    for name in folder.split('/').filter(|n| !n.is_empty()) {
        let to = join(&out[out.len() - 1].1, name);
        out.push((name.into(), to));
    }
    out
}

/// For what comes after a `?`.
pub fn encoded(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { out.push(b as char) } else { out.push_str(&format!("%{b:02X}")) }
    }
    out
}

/// A list of names, as questions about files want them.
pub fn names(root: &str, files: &[String]) -> String {
    let files = files.iter().map(|f| Json::Text(f.clone())).collect();
    Json::Object(vec![("root".into(), Json::Text(root.into())), ("files".into(), Json::List(files))]).to_string()
}

/// Several words with their names.
pub fn words(all: &[(&str, &str)]) -> String {
    Json::Object(all.iter().map(|(k, v)| ((*k).into(), Json::Text((*v).into()))).collect()).to_string()
}

pub fn renamed(root: &str, from: &str, to: &str) -> String {
    let one = Json::Object(vec![("from".into(), Json::Text(from.into())), ("to".into(), Json::Text(to.into()))]);
    Json::Object(vec![("root".into(), Json::Text(root.into())), ("files".into(), Json::List(vec![one]))]).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_is_found_in_what_is_pasted() {
        for (typed, wanted) in [
            ("panel.example.com", Some("https://panel.example.com")),
            (" https://Panel.example.com/server/1a2b3c4d/files#/x ", Some("https://panel.example.com")),
            ("https://panel.example.com:8443/", Some("https://panel.example.com:8443")),
            ("http://192.168.1.20:8000", Some("http://192.168.1.20:8000")),
            ("http://127.0.0.1", Some("http://127.0.0.1")),
            // The key would go through many hands.
            ("http://panel.example.com", None),
            ("http://192.168.1.20.example.com", None),
            ("https://panel.example.com@evil.example", None),
            ("ftp://panel.example.com", None),
            ("two words", None),
            ("host:99999", None),
            ("", None),
        ] {
            assert_eq!(panel(typed).as_deref(), wanted, "{typed}");
        }
    }

    #[test]
    fn the_list_says_what_each_server_is() {
        let j = Json::parse(
            r#"{"object":"list","data":[
            {"object":"server","attributes":{"server_owner":true,"identifier":"1a7ce997","uuid":"1a7ce997-259b","name":"Survival","node":"paris",
              "limits":{"memory":4096,"swap":0,"disk":10240,"io":500,"cpu":200},"status":null,"is_suspended":false,"is_installing":false,
              "relationships":{"allocations":{"object":"list","data":[
                {"object":"allocation","attributes":{"id":1,"ip":"10.0.0.2","ip_alias":null,"port":25566,"is_default":false}},
                {"object":"allocation","attributes":{"id":2,"ip":"10.0.0.2","ip_alias":"play.example.com","port":25565,"is_default":true}}]}}}},
            {"object":"server","attributes":{"identifier":"b","name":"Old","status":"suspended","limits":{"memory":0,"disk":0,"cpu":0}}},
            {"object":"server","attributes":{"identifier":"../x","name":"Odd"}}],
            "meta":{"pagination":{"total":3,"count":3,"per_page":100,"current_page":1,"total_pages":2}}}"#,
        )
        .unwrap();
        let (all, pages) = servers(&j).unwrap();
        assert_eq!((all.len(), pages), (2, 2));
        assert_eq!((all[0].address.as_str(), all[0].memory, all[0].cpu, all[0].closed), ("play.example.com:25565", 4 << 30, 200.0, None));
        assert_eq!(all[1].closed, Some(Closed::Suspended));
        assert_eq!(servers(&Json::parse("[]").unwrap()), None);
        // A machine that listens everywhere, with and without a name.
        for (sftp, wanted) in [(r#""sftp_details":{"ip":"node.example.com","port":2022},"#, "node.example.com:25593"), ("", "")] {
            let j = format!(
                r#"{{"data":[{{"attributes":{{"identifier":"a","name":"A",{sftp}"relationships":{{"allocations":{{"data":[
                {{"attributes":{{"ip":"0.0.0.0","ip_alias":null,"port":25593,"is_default":true}}}}]}}}}}}}}]}}"#
            );
            assert_eq!(servers(&Json::parse(&j).unwrap()).unwrap().0[0].address, wanted);
        }
    }

    #[test]
    fn both_ways_of_telling_the_use_agree() {
        let panel = Json::parse(
            r#"{"attributes":{"current_state":"running","is_suspended":false,"resources":{"memory_bytes":5,"cpu_absolute":12.5,"disk_bytes":7,
            "network_rx_bytes":1,"network_tx_bytes":2,"uptime":61000}}}"#,
        );
        let line = heard(
            r#"{"event":"stats","args":["{\"memory_bytes\":5,\"memory_limit_bytes\":0,\"cpu_absolute\":12.5,\"network\":{\"rx_bytes\":1,\"tx_bytes\":2},\"uptime\":61000,\"state\":\"running\",\"disk_bytes\":7}"]}"#,
        );
        let a = resources(&panel.unwrap()).unwrap();
        assert_eq!((a.state, a.uptime, a.up), (Some(State::Running), 61, 2));
        assert_eq!(line, Some(Said::Usage(a)));
    }

    #[test]
    fn the_console_is_understood() {
        assert_eq!(heard(r#"{"event":"auth success"}"#), Some(Said::In));
        assert_eq!(heard(r#"{"event":"token expiring"}"#), Some(Said::Pass));
        assert_eq!(heard(r#"{"event":"status","args":["starting"]}"#), Some(Said::State(State::Starting)));
        assert_eq!(heard(r#"{"event":"console output","args":["\u001b[33mhi"]}"#), Some(Said::Line("\u{1b}[33mhi".into())));
        assert_eq!(heard(r#"{"event":"backup completed","args":["{}"]}"#), None);
        assert_eq!(heard("nonsense"), None);
        assert_eq!(say("auth", Some("a\"b")), r#"{"event":"auth","args":["a\"b"]}"#);
        assert_eq!(say("send logs", None), r#"{"event":"send logs","args":[]}"#);
    }

    #[test]
    fn only_what_is_allowed_can_be_done() {
        let of = |s: &str| rights(&Json::parse(s).unwrap()).unwrap();
        let guest = of(r#"{"meta":{"is_server_owner":false,"user_permissions":["websocket.connect","control.start"]}}"#);
        assert!(guest.can("control.start") && !guest.can("control.stop"));
        assert!(of(r#"{"meta":{"is_server_owner":true,"user_permissions":[]}}"#).can("file.delete"));
    }

    #[test]
    fn a_folder_is_read() {
        let one = |name: &str, file: bool, mime: &str| {
            format!(
                r#"{{"attributes":{{"name":"{name}","size":12,"is_file":{file},"mimetype":"{mime}","modified_at":"2020-06-30T14:26:32+02:00"}}}}"#
            )
        };
        let all = [
            one("world", false, "inode/directory"),
            one("server.properties", true, "text/plain; charset=utf-8"),
            one("server.jar", true, "application/zip"),
            one("icon.png", true, "image/png"),
            one("../../etc", true, "text/plain"),
        ];
        let all = files(&Json::parse(&format!(r#"{{"data":[{}]}}"#, all.join(","))).unwrap()).unwrap();
        let kinds: Vec<Kind> = all.iter().map(|e| e.kind).collect();
        assert_eq!(kinds, [Kind::Folder, Kind::Text, Kind::Archive, Kind::Other]);
        assert_eq!((all[0].item.size, all[1].item.size, all[1].item.modified), (0, 12, 1_593_519_992));
        assert_eq!(moment("2020-06-30T12:26:32Z"), Some(1_593_519_992));
        assert_eq!(moment("2020-06-30T12:26:32.000000Z"), Some(1_593_519_992));
        assert_eq!(moment("soon"), None);
    }

    #[test]
    fn paths_go_up_and_down() {
        assert_eq!(join("/", "a"), "/a");
        assert_eq!(join("/a", "b"), "/a/b");
        assert_eq!((above("/a/b").as_deref(), above("/a").as_deref(), above("/")), (Some("/a"), Some("/"), None));
        let way: Vec<String> = steps("/a/b").into_iter().map(|s| s.1).collect();
        assert_eq!(way, ["/", "/a", "/a/b"]);
        assert_eq!(encoded("/a b/é&"), "%2Fa%20b%2F%C3%A9%26");
        assert_eq!(names("/", &["a\"".into()]), r#"{"root":"/","files":["a\""]}"#);
    }

    #[test]
    fn a_refusal_is_told_in_the_words_of_the_panel() {
        assert_eq!(trouble(401, ""), Trouble::Key);
        let said = r#"{"errors":[{"code":"HttpForbiddenException","status":"403","detail":"This action is unauthorized."}]}"#;
        assert_eq!(trouble(403, said), Trouble::Said("This action is unauthorized.".into()));
        assert_eq!(trouble(503, "<html>"), Trouble::Strange(503));
    }
}
