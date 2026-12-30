//! The servers of the pictures: nobody plays on them.

use oedess_core::editor::Editor;
use oedess_core::listing::Item;
use oedess_core::pterodactyl::{Entry, Kind, Rights, Server, State, Usage};
use oedess_core::racks::Racks;

use crate::views::servers::{Door, Folder, Paper, Servers};

const LOG: &str = "\x1b[36m[18:02:11 INFO]\x1b[m: Starting minecraft server version 1.21.8
\x1b[36m[18:02:11 INFO]\x1b[m: Loading properties
\x1b[36m[18:02:12 INFO]\x1b[m: Default game type: SURVIVAL
\x1b[36m[18:02:12 INFO]\x1b[m: Preparing level \"world\"
\x1b[33m[18:02:13 WARN]\x1b[m: 3 plugins were made for an older version
\x1b[36m[18:02:15 INFO]\x1b[m: Preparing spawn area: 84%
\x1b[36m[18:02:16 INFO]\x1b[m: \x1b[32mDone (4.812s)! For help, type \"help\"\x1b[m
\x1b[36m[18:07:40 INFO]\x1b[m: \x1b[33mLina joined the game\x1b[m
\x1b[36m[18:09:02 INFO]\x1b[m: <Lina> who built this bridge?
\x1b[36m[18:09:31 INFO]\x1b[m: \x1b[33mMarcus joined the game\x1b[m
\x1b[36m[18:09:44 INFO]\x1b[m: <Marcus> not me, it still stands
\x1b[36m[18:15:00 INFO]\x1b[m: Saved the game";

const PROPERTIES: &str = "# Minecraft server properties
difficulty=normal
enable-command-block=false
gamemode=survival
level-name=world
max-players=24
motd=The bridge still stands
online-mode=true
pvp=false
server-port=25565
view-distance=12
white-list=true
";

/// `scene`: `servers`, or that and `-files`, `-paper`, `-door`.
pub fn demo(scene: &str, (cols, rows): (usize, usize)) -> Servers {
    let mut m = Servers::default();
    if scene.ends_with("door") {
        return m;
    }
    m.door = Door::Open;
    let gib = 1u64 << 30;
    for (n, (name, port, state, cpu, memory)) in [
        ("Survival", 25565, State::Running, 46.0, 2_900_000_000),
        ("Creative", 25566, State::Running, 8.4, 1_300_000_000),
        ("Factory", 27015, State::Starting, 121.0, 640_000_000),
        ("Voice", 9987, State::Offline, 0.0, 0),
    ]
    .into_iter()
    .enumerate()
    {
        let id = n.to_string();
        let usage = Usage { state: Some(state), cpu, memory, disk: 7 * gib, uptime: 184_000, ..Usage::default() };
        m.usage.insert(id.clone(), usage);
        let address = format!("play.example.com:{port}");
        m.all.push(Server { id, name: name.into(), address, memory: 4 * gib, disk: 20 * gib, cpu: 200.0, ..Server::default() });
    }
    m.racks = Racks::read("open\tMinecraft\nserver\t0\nserver\t1\nopen\tOthers\nserver\t2\nserver\t3\nfolded\tOld events\n");
    (m.at, m.rights, m.on) = (Some(0), Rights::all(), true);
    let usage = m.usage["0"];
    for i in 0..90 {
        let t = i as f32 * 0.17;
        let u = Usage { cpu: 46.0 + 22.0 * (t.sin() + (t * 2.3).sin() * 0.6), memory: usage.memory - (89 - i) * 9_000_000, ..usage };
        m.past.add(&u, 310e3 + 180e3 * (t * 0.7).sin(), 120e3 + 60e3 * (t * 1.3).cos());
    }
    m.term.resize(cols, rows);
    m.term.feed(format!("\x1b[?25l{}", LOG.replace('\n', "\r\n")).as_bytes());
    m.files = !scene.ends_with("servers");
    m.folder = Folder::new("/");
    m.folder.state = Some(Ok(()));
    let day = 1_798_300_000;
    let one = |(name, kind, size, days): (&str, Kind, u64, i64)| Entry {
        item: Item { name: name.into(), folder: kind == Kind::Folder, size, modified: day - days * 86_400, hidden: false },
        kind,
    };
    m.folder.all = [
        ("config", Kind::Folder, 0, 9),
        ("logs", Kind::Folder, 0, 0),
        ("plugins", Kind::Folder, 0, 4),
        ("world", Kind::Folder, 0, 0),
        ("world_nether", Kind::Folder, 0, 1),
        ("backup.tar.gz", Kind::Archive, 812_000_000, 2),
        ("eula.txt", Kind::Text, 158, 60),
        ("ops.json", Kind::Text, 402, 31),
        ("server.jar", Kind::Other, 48_300_000, 17),
        ("server.properties", Kind::Text, 1_390, 6),
        ("whitelist.json", Kind::Text, 611, 12),
    ]
    .map(one)
    .into();
    m.folder.picked = [9].into();
    if scene.ends_with("paper") {
        let mut e = Editor::new(PROPERTIES);
        e.put((5, 14), false);
        e.insert(" ");
        e.backspace(false);
        let name = "server.properties".to_owned();
        m.paper = Some(Paper { path: format!("/{name}"), name, text: Some(e), saving: false, top: 0.0, left: 0, lost: false });
    }
    m
}
