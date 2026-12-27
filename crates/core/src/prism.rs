//! What Prism Launcher writes about its Minecraft instances.

use crate::json::Json;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Instance {
    /// Name of its folder, which is how the launcher is told to start it.
    pub id: String,
    pub name: String,
    pub icon: String,
    /// Of the game.
    pub version: String,
    pub loader: &'static str,
    /// When it was last played, in milliseconds.
    pub played: u64,
}

impl Instance {
    /// `config` is its `instance.cfg`, `pack` its `mmc-pack.json`.
    pub fn read(id: &str, config: &str, pack: &str) -> Self {
        let mut me = Self {
            id: id.to_owned(),
            name: value(config, "name").filter(|n| !n.is_empty()).unwrap_or_else(|| id.to_owned()),
            icon: value(config, "iconKey").unwrap_or_default(),
            played: value(config, "lastLaunchTime").and_then(|v| v.parse().ok()).unwrap_or(0),
            ..Self::default()
        };
        let pack = Json::parse(pack);
        let parts = pack.as_ref().and_then(|p| p.get("components"));
        for c in (0..).map_while(|i| parts?.at(i)) {
            let uid = c.get("uid").and_then(|u| u.text()).unwrap_or_default();
            if uid == "net.minecraft" {
                me.version = c.get("version").and_then(|v| v.text()).unwrap_or_default().to_owned();
            }
            if let Some(l) = LOADERS.iter().find(|l| l.0 == uid) {
                me.loader = l.1;
            }
        }
        me
    }

    /// Everything somebody may type to find it, its name first.
    pub fn words(&self) -> String {
        let mut s = self.name.clone();
        for w in [self.id.as_str(), "Minecraft", &self.version, self.loader, "Prism"] {
            if !w.is_empty() && w != self.name {
                s.push(' ');
                s.push_str(w);
            }
        }
        s
    }

    /// What to call it among other programs: many are named after a version and nothing else.
    pub fn title(&self) -> String {
        if self.name.starts_with(|c: char| c.is_ascii_digit()) { format!("Minecraft {}", self.name) } else { self.name.clone() }
    }
}

const LOADERS: [(&str, &str); 5] = [
    ("net.fabricmc.fabric-loader", "Fabric"),
    ("org.quiltmc.quilt-loader", "Quilt"),
    ("net.neoforged", "NeoForge"),
    ("net.minecraftforge", "Forge"),
    ("com.mumfrey.liteloader", "LiteLoader"),
];

/// The value of a key in a file written by Qt: `key=value`, in quotes when it holds anything special.
pub fn value(src: &str, key: &str) -> Option<String> {
    let v = src.lines().find_map(|l| l.trim().strip_prefix(key)?.trim_start().strip_prefix('='))?.trim();
    let v = v.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(v);
    let mut out = String::with_capacity(v.len());
    let mut it = v.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('x') => {
                let mut n = 0;
                while let Some(d) = it.peek().and_then(|c| c.to_digit(16)).filter(|_| n < 0x1000) {
                    n = n * 16 + d;
                    it.next();
                }
                out.extend(char::from_u32(n));
            }
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(c) => out.push(c),
            None => {}
        }
    }
    Some(out)
}

/// The instance a game was started from: its command line names the folder, somewhere under `root`.
pub fn started(command: &str, root: &str) -> Option<String> {
    let even = |s: &str| s.replace('\\', "/").to_ascii_lowercase();
    let root = format!("{}/", even(root).trim_end_matches('/'));
    let at = even(command).find(&root)? + root.len();
    let id = command[at..].split(['/', '\\', '"', ';']).next()?;
    (!id.is_empty()).then(|| id.to_owned())
}

/// Where the assets of the game hold its largest icon: they are stored by fingerprint.
pub fn picture(index: &str) -> Option<String> {
    let index = Json::parse(index)?;
    let hash = index.get("objects")?.get("icons/icon_256x256.png")?.get("hash")?.text()?;
    (hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then(|| format!("{}/{hash}", &hash[..2]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PACK: &str = r#"{"components": [
        {"uid": "org.lwjgl3", "version": "3.4.3"},
        {"cachedName": "Minecraft", "uid": "net.minecraft", "version": "26.4.1"},
        {"uid": "net.fabricmc.fabric-loader", "version": "0.20.1"}], "formatVersion": 1}"#;

    #[test]
    fn an_instance_is_read_from_its_two_files() {
        let i = Instance::read("26.4.1 Test", "[General]\r\niconKey=default\r\nlastLaunchTime=1798374300401\r\nname=26.4.1\r\n", PACK);
        assert_eq!((i.name.as_str(), i.version.as_str(), i.loader, i.played), ("26.4.1", "26.4.1", "Fabric", 1798374300401));
        assert_eq!((i.words().as_str(), i.title().as_str()), ("26.4.1 26.4.1 Test Minecraft Fabric Prism", "Minecraft 26.4.1"));
        // Neither file is there: what is left is its folder.
        let i = Instance::read("Pack", "", "");
        assert_eq!((i.name.as_str(), i.title().as_str(), i.words().as_str()), ("Pack", "Pack", "Pack Minecraft Prism"));
    }

    #[test]
    fn typing_a_version_finds_it() {
        use crate::search::{fold, score};
        let i = Instance::read("26.4.1", "name=26.4.1", PACK);
        assert!(score(&fold(&i.words()), &fold("26.4.1")).unwrap() > 900);
        assert!(score(&fold(&i.words()), "minecraft").is_some() && score(&fold(&i.words()), "26 3").is_none());
    }

    #[test]
    fn values_lose_what_qt_adds() {
        assert_eq!(value("name=\"Caf\\xe9, \\\"et\\\" plus\"", "name").unwrap(), "Café, \"et\" plus");
        assert_eq!(value("nameX=1\nname = b", "name").unwrap(), "b");
        assert_eq!(value("a=1", "b"), None);
    }

    #[test]
    fn a_game_tells_where_it_comes_from() {
        let root = "C:\\Users\\Me\\AppData\\Roaming\\PrismLauncher\\instances";
        let line = r#""C:\java\javaw.exe" -Xmx4G "-Djava.library.path=C:/Users/me/AppData/Roaming/PrismLauncher/instances/26.4.1 Test/natives" -cp x"#;
        assert_eq!(started(line, root).as_deref(), Some("26.4.1 Test"));
        assert_eq!(started("javaw.exe -jar other.jar", root), None);
    }

    #[test]
    fn the_large_icon_is_found_by_its_fingerprint() {
        let hash = "8030dd9dc315c0381d52c4782ea36c6baf6e8135";
        let index = format!(r#"{{"objects": {{"icons/icon_256x256.png": {{"hash": "{hash}", "size": 19642}}}}}}"#);
        assert_eq!(picture(&index), Some(format!("80/{hash}")));
        assert_eq!(picture(r#"{"objects": {"icons/icon_256x256.png": {"hash": "../../x"}}}"#), None);
    }
}
