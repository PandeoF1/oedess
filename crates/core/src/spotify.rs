//! Spotify: what to ask its Web API and Soloist, the player it makes for programs like this one, and what their answers mean.
//! Nothing here talks to anybody.
//!
//! The sign-in is the one Spotify wants for a program without a server: the browser of the user, and a proof that whoever comes
//! back is whoever left. The sound comes from Soloist: we never see a key, nor a note of music.

use crate::json::Json;
use crate::outlook::form;

/// Where one declares an application of one's own.
pub const DASHBOARD: &str = "https://developer.spotify.com/dashboard";
/// Where one asks for the key of the player.
pub const KEYS: &str = "https://developer.spotify.com/dashboard/soloist";
/// What Spotify says of the player. Nobody else may hand it out: we get it from them, on the computer of whoever asks for it.
pub const DOWNLOADS: &str = "https://developer.spotify.com/personal/documentation/soloist/reference/downloads-and-updates";
/// What the file is called, and who it must come from.
pub const ARCHIVE: &str = "soloist_release_windows_x86_64";
pub const SOURCE: &str = "https://soloist-builds.spotifycdn.com/";
pub const PLAYER: &str = "https://soloist-builds.spotifycdn.com/soloist_release_windows_x86_64.zip";

/// To be declared with the application. Any other port of this computer is as good for Spotify.
pub const RETURN: &str = "http://127.0.0.1:8017/callback";
pub const TOKEN: &str = "https://accounts.spotify.com/api/token";
const SIGN_IN: &str = "https://accounts.spotify.com/authorize";
pub const API: &str = "https://api.spotify.com/v1/";

const SCOPE: &str = "user-read-private user-library-read user-library-modify user-follow-read user-follow-modify user-top-read \
                     user-read-recently-played user-read-playback-state user-modify-playback-state user-read-currently-playing \
                     playlist-read-private playlist-read-collaborative playlist-modify-private playlist-modify-public \
                     streaming user-read-email";

/// How many songs are asked for at once.
pub const PAGE: usize = 50;

fn back(port: u16) -> String {
    format!("http://127.0.0.1:{port}/callback")
}

/// The identifiers of Spotify: 32 digits, of those that go up to f.
pub fn is_client(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The page where the user signs in. `challenge`: the SHA-256 of what `first` will show.
pub fn sign_in(client: &str, port: u16, state: &str, challenge: &str) -> String {
    let fields = [
        ("client_id", client),
        ("response_type", "code"),
        ("redirect_uri", &back(port)),
        ("scope", SCOPE),
        ("state", state),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256"),
    ];
    format!("{SIGN_IN}?{}", form(&fields))
}

pub fn first(client: &str, port: u16, code: &str, verifier: &str) -> String {
    form(&[
        ("client_id", client),
        ("code", code),
        ("redirect_uri", &back(port)),
        ("grant_type", "authorization_code"),
        ("code_verifier", verifier),
    ])
}

pub fn renew(client: &str, refresh: &str) -> String {
    form(&[("client_id", client), ("refresh_token", refresh), ("grant_type", "refresh_token")])
}

/// Whether a key that Spotify gives also opens the sound. Those of before were not asked to.
pub fn plays(answer: &str) -> bool {
    let scope = Json::parse(answer).map(|j| text(&j, "scope")).unwrap_or_default();
    scope.is_empty() || scope.split(' ').any(|s| s == "streaming")
}

/// What to look for, as it goes into an address.
pub fn search(words: &str) -> String {
    format!("search?{}", form(&[("q", words), ("type", "track,artist,album,playlist"), ("limit", "10")]))
}

/// Any address with one thing in it.
pub fn with(path: &str, key: &str, value: &str) -> String {
    format!("{path}?{}", form(&[(key, value)]))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Named {
    pub name: String,
    pub uri: String,
}

/// The addresses of a picture, by size: a row, a card, and as large as there is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cover {
    pub small: String,
    pub medium: String,
    pub large: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub uri: String,
    pub name: String,
    pub artists: Vec<Named>,
    pub album: Named,
    pub cover: Cover,
    pub ms: u32,
    pub explicit: bool,
}

impl Song {
    pub fn by(&self) -> String {
        self.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")
    }
}

/// Something that holds songs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub uri: String,
    pub name: String,
    /// Who made it.
    pub by: String,
    pub cover: Cover,
    /// It is one's own, and can be added to.
    pub mine: bool,
}

/// Some of a longer list.
#[derive(Clone, Debug, PartialEq)]
pub struct Part<T> {
    pub all: Vec<T>,
    pub total: usize,
    /// How many places of the list this is, those of what is gone from Spotify included.
    pub read: usize,
}

/// What stands between two colons of `spotify:playlist:37i9`.
pub fn kind(uri: &str) -> &str {
    uri.split(':').nth(1).unwrap_or_default()
}

/// What stands at its end. Only letters and digits: it goes into an address.
pub fn code(uri: &str) -> &str {
    let id = uri.rsplit(':').next().unwrap_or_default();
    if !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric()) { id } else { "" }
}

/// The page of the same thing at Spotify. Whoever shows what they know has to lead there.
pub fn page(uri: &str) -> Option<String> {
    let (k, id) = (kind(uri), code(uri));
    (["track", "album", "artist", "playlist", "show", "episode"].contains(&k) && !id.is_empty())
        .then(|| format!("https://open.spotify.com/{k}/{id}"))
}

fn text(j: &Json, key: &str) -> String {
    j.get(key).and_then(Json::text).unwrap_or_default().to_owned()
}

fn count(j: &Json, key: &str) -> usize {
    j.get(key).and_then(Json::number).unwrap_or(0.0).max(0.0) as usize
}

/// Pictures only ever come from Spotify: an address found in an answer is not one to be sent anywhere.
fn picture(url: &str) -> bool {
    // The one of the tests, on this computer.
    if cfg!(debug_assertions) && url.starts_with("http://127.0.0.1:") {
        return true;
    }
    let host = url.strip_prefix("https://").and_then(|u| u.split('/').next()).unwrap_or_default();
    [".scdn.co", ".spotifycdn.com"].iter().any(|h| host.ends_with(h))
}

fn cover(j: &Json) -> Cover {
    let list = j.get("images").map(Json::list).unwrap_or_default();
    let mut all: Vec<(usize, String)> = list.iter().map(|i| (count(i, "width"), text(i, "url"))).filter(|i| picture(&i.1)).collect();
    // Those of playlists do not say how wide they are: the only one there is does for everything.
    all.sort_by_key(|i| if i.0 == 0 { 640 } else { i.0 });
    let at_least = |w: usize| all.iter().find(|i| i.0 >= w || i.0 == 0).or(all.last()).map(|i| i.1.clone()).unwrap_or_default();
    Cover { small: at_least(60), medium: at_least(200), large: at_least(500) }
}

fn named(j: &Json) -> Named {
    Named { name: text(j, "name"), uri: text(j, "uri") }
}

/// A song. `album`: that of the page it is on, when the song does not say.
fn song(j: &Json, album: Option<&(Named, Cover)>) -> Option<Song> {
    let uri = text(j, "uri");
    // A file of one's own has neither page nor cover, and a song that is gone has no address at all.
    if !uri.starts_with("spotify:") {
        return None;
    }
    let of = j.get("album").or(j.get("show"));
    let (name, cover) = of.map(|a| (named(a), cover(a))).or(album.cloned()).unwrap_or_default();
    let mut artists: Vec<Named> = j.get("artists").map(Json::list).unwrap_or_default().iter().map(named).collect();
    if artists.is_empty() && !name.name.is_empty() {
        artists.push(name.clone());
    }
    Some(Song {
        uri,
        name: text(j, "name"),
        artists,
        album: name,
        cover,
        ms: count(j, "duration_ms") as u32,
        explicit: j.get("explicit") == Some(&Json::Bool(true)),
    })
}

fn card(j: &Json, me: &str) -> Option<Card> {
    let uri = text(j, "uri");
    if code(&uri).is_empty() {
        return None;
    }
    let owner = j.get("owner");
    let by = match (owner, j.get("artists")) {
        (Some(o), _) => text(o, "display_name"),
        (_, Some(a)) => a.list().iter().map(|a| text(a, "name")).collect::<Vec<_>>().join(", "),
        _ => String::new(),
    };
    let mine = !me.is_empty() && owner.is_some_and(|o| text(o, "id") == me);
    Some(Card { uri, name: text(j, "name"), by, cover: cover(j), mine })
}

/// The list in an answer, wherever it is, and how much there is in all.
fn part<T>(j: &Json, each: impl Fn(&Json) -> Option<T>) -> Option<Part<T>> {
    let j = j.get("artists").filter(|a| a.get("items").is_some()).unwrap_or(j);
    let items = j.get("items")?.list();
    Some(Part { all: items.iter().filter_map(each).collect(), total: count(j, "total").max(items.len()), read: items.len() })
}

/// The songs of a list: right there, or each in a box with the date it was put in.
pub fn songs(answer: &str) -> Option<Part<Song>> {
    part(&Json::parse(answer)?, |i| song(i.get("track").or(i.get("item")).filter(|t| t.get("uri").is_some()).unwrap_or(i), None))
}

/// The same for playlists, albums and artists. `me`: who one is at Spotify.
pub fn cards(answer: &str, me: &str) -> Option<Part<Card>> {
    part(&Json::parse(answer)?, |i| card(i.get("album").filter(|a| a.get("uri").is_some()).unwrap_or(i), me))
}

/// One playlist, album or artist, and the songs that came with it.
pub fn whole(answer: &str, me: &str) -> Option<(Card, Part<Song>)> {
    let j = Json::parse(answer)?;
    let c = card(&j, me)?;
    let own = (Named { name: c.name.clone(), uri: c.uri.clone() }, c.cover.clone());
    let list = j.get("tracks").or(j.get("items")).filter(|t| t.get("items").is_some());
    let inside = |i: &Json| song(i.get("track").or(i.get("item")).filter(|t| t.get("uri").is_some()).unwrap_or(i), Some(&own));
    let songs = list.and_then(|t| part(t, inside)).unwrap_or(Part { all: vec![], total: 0, read: 0 });
    Some((c, songs))
}

/// What was found for some words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub songs: Vec<Song>,
    pub artists: Vec<Card>,
    pub albums: Vec<Card>,
    pub playlists: Vec<Card>,
}

pub fn found(answer: &str, me: &str) -> Option<Found> {
    let j = Json::parse(answer)?;
    let of = |k: &str| j.get(k).and_then(|l| l.get("items")).map(Json::list).unwrap_or_default();
    let some = |k: &str| of(k).iter().filter_map(|c| card(c, me)).collect();
    j.get("tracks").or(j.get("artists"))?;
    Some(Found {
        songs: of("tracks").iter().filter_map(|s| song(s, None)).collect(),
        artists: some("artists"),
        albums: some("albums"),
        playlists: some("playlists"),
    })
}

/// Who has signed in: how Spotify calls them, and how they call themselves.
pub fn person(answer: &str) -> Option<(String, String)> {
    let j = Json::parse(answer)?;
    let id = text(&j, "id");
    let name = text(&j, "display_name");
    (!id.is_empty()).then(|| (id.clone(), if name.is_empty() { id } else { name }))
}

/// Something that plays, somewhere.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub active: bool,
}

pub fn devices(answer: &str) -> Option<Vec<Device>> {
    let j = Json::parse(answer)?;
    let one = |d: &Json| Device {
        id: text(d, "id"),
        name: text(d, "name"),
        kind: text(d, "type"),
        active: d.get("is_active") == Some(&Json::Bool(true)),
    };
    Some(j.get("devices")?.list().iter().map(one).filter(|d| !d.id.is_empty()).collect())
}

/// What to send to play something. `context`: the list it is in, that goes on after it.
pub fn play(context: &str, song: &str) -> String {
    let quote = |v: &str| Json::Text(v.into()).to_string();
    match (context.is_empty(), song.is_empty()) {
        (true, _) => format!("{{\"uris\":[{}]}}", quote(song)),
        (_, true) => format!("{{\"context_uri\":{}}}", quote(context)),
        _ => format!("{{\"context_uri\":{},\"offset\":{{\"uri\":{}}}}}", quote(context), quote(song)),
    }
}

/// Several songs that are no list of Spotify, from one of them on.
pub fn play_these(songs: &[String], at: usize) -> String {
    let all: Vec<String> = songs.iter().map(|s| Json::Text(s.clone()).to_string()).collect();
    format!("{{\"uris\":[{}],\"offset\":{{\"position\":{at}}}}}", all.join(","))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Idle,
    Playing,
    Paused,
    Buffering,
}

impl Status {
    fn of(v: &str) -> Self {
        match v {
            "playing" => Self::Playing,
            "paused" => Self::Paused,
            "buffering" => Self::Buffering,
            _ => Self::Idle,
        }
    }

    /// The button shows a pause.
    pub fn on(self) -> bool {
        matches!(self, Self::Playing | Self::Buffering)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Again {
    #[default]
    Off,
    All,
    One,
}

impl Again {
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }

    /// As the Web API calls it.
    pub fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::All => "context",
            Self::One => "track",
        }
    }

    fn of(v: &str) -> Self {
        match v {
            "context" => Self::All,
            "track" => Self::One,
            _ => Self::Off,
        }
    }
}

/// Where a song was, when, and how fast it goes. When: by the clock of this computer, in milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Position {
    pub ms: f64,
    pub at: f64,
    pub speed: f64,
}

/// Everything about what is playing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Now {
    pub song: Option<Song>,
    /// The list it comes from.
    pub context: Named,
    pub status: Status,
    pub position: Position,
    /// 0..=100
    pub volume: u32,
    pub shuffle: bool,
    pub again: Again,
    /// `lossless`, `very_high`...
    pub quality: String,
    pub next: Vec<Song>,
    /// Our own player has the music, rather than a phone or another computer.
    pub here: bool,
    /// Who has it.
    pub device: String,
}

impl Now {
    /// Where the song is at this moment, in milliseconds.
    pub fn ms(&self, now: f64) -> f64 {
        let p = self.position;
        let run = if self.status == Status::Playing { (now - p.at).max(0.0) * p.speed } else { 0.0 };
        (p.ms + run).clamp(0.0, self.song.as_ref().map_or(0, |s| s.ms) as f64)
    }

    /// As if it were there already: the player says so a moment later.
    pub fn seek(&mut self, ms: f64, now: f64) {
        self.position = Position { ms, at: now, speed: 1.0 };
    }

    /// Stops or goes on, before the player has said that it has.
    pub fn toggle(&mut self, now: f64) {
        let ms = self.ms(now);
        self.status = if self.status.on() { Status::Paused } else { Status::Playing };
        self.seek(ms, now);
    }

    /// Takes in what our player says. Returns what to look at again.
    pub fn hear(&mut self, said: Said) {
        match said {
            Said::State(n) => {
                let (next, device) = (std::mem::take(&mut self.next), std::mem::take(&mut self.device));
                *self = Self { next, device, ..*n };
            }
            Said::Song(s) => self.song = s,
            Said::Status(s, now) => {
                // It says where it is after this, not before.
                let ms = self.ms(now);
                (self.status, self.position) = (s, Position { ms, at: now, speed: 1.0 });
            }
            Said::Volume(v) => self.volume = v,
            Said::Context(c) => self.context = c,
            Said::Options(shuffle, again) => (self.shuffle, self.again) = (shuffle, again),
            Said::Position(p) => self.position = p,
            Said::Next(l) => self.next = l,
            Said::Active(on) => self.here = on,
            Said::Signed(_) | Said::Refused(_) => {}
        }
    }
}

/// What our player says.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    /// Somebody has given it their account, or nobody yet.
    Signed(bool),
    Active(bool),
    State(Box<Now>),
    Song(Option<Song>),
    Status(Status, f64),
    Volume(u32),
    Context(Named),
    Options(bool, Again),
    Position(Position),
    Next(Vec<Song>),
    Refused(String),
}

/// Something as Soloist describes it, which is not how the Web API does.
fn entity(j: &Json) -> Option<Song> {
    let uri = text(j, "uri");
    let d = j.get("decorations")?;
    if uri.is_empty() {
        return None;
    }
    let name = |j: &Json| j.get("decorations").and_then(|d| d.get("identity")).map(|i| text(i, "name")).unwrap_or_default();
    let who = |j: &Json| j.get("entity").map(|e| Named { name: name(e), uri: text(e, "uri") });
    let looks = |d: &Json| -> Vec<(String, String)> {
        let list = d.get("visual_identity").and_then(|v| v.get("cover")).map(Json::list).unwrap_or_default();
        list.iter().map(|c| (text(c, "size"), text(c, "url"))).filter(|c| picture(&c.1)).collect()
    };
    let parent = d.get("parent").and_then(|p| p.get("entity"));
    let mut covers = looks(d);
    if covers.is_empty() {
        covers = parent.and_then(|p| p.get("decorations")).map(looks).unwrap_or_default();
    }
    let sized = |wanted: [&str; 4]| {
        wanted.iter().find_map(|w| covers.iter().find(|c| c.0 == *w)).or(covers.first()).map(|c| c.1.clone()).unwrap_or_default()
    };
    let play = d.get("playback");
    let ratings = play.and_then(|p| p.get("content_ratings")).map(Json::list).unwrap_or_default();
    Some(Song {
        uri,
        name: name(j),
        artists: d.get("creators").map(Json::list).unwrap_or_default().iter().filter_map(who).collect(),
        album: d.get("parent").and_then(who).unwrap_or_default(),
        cover: Cover {
            small: sized(["small", "default", "large", "xlarge"]),
            medium: sized(["default", "large", "xlarge", "small"]),
            large: sized(["xlarge", "large", "default", "small"]),
        },
        ms: play.map_or(0, |p| count(p, "duration_ms")) as u32,
        explicit: ratings.iter().any(|r| r.text() == Some("explicit")),
    })
}

fn position(j: &Json) -> Position {
    let n = |k: &str, or: f64| j.get(k).and_then(Json::number).filter(|n| n.is_finite()).unwrap_or(or);
    Position { ms: n("position_ms", 0.0), at: n("timestamp_ms", 0.0), speed: n("speed", 1.0) }
}

/// The player for pages describes a song as the Web API does.
fn item(j: &Json) -> Option<Song> {
    entity(j).or_else(|| song(j, None))
}

/// A message of Soloist, or of the page that speaks as it does. `now`: the time, in milliseconds.
pub fn heard(message: &str, now: f64) -> Option<Said> {
    let j = Json::parse(message)?;
    let yes = |j: &Json, k: &str| j.get(k) == Some(&Json::Bool(true));
    let context = |j: &Json| {
        let e = j.get("context")?;
        let name = e.get("decorations").and_then(|d| d.get("identity")).map_or_else(|| text(e, "name"), |i| text(i, "name"));
        Some(Named { name, uri: text(e, "uri") })
    };
    let options = |j: &Json| {
        let o = j.get("options")?;
        Some((yes(o, "shuffle"), Again::of(&text(o, "repeat"))))
    };
    Some(match j.get("type")?.text()? {
        "auth_state" => Said::Signed(yes(&j, "logged_in")),
        "device_changed" => Said::Active(yes(&j, "is_active")),
        "playback_state" => {
            let (shuffle, again) = options(&j).unwrap_or_default();
            Said::State(Box::new(Now {
                song: j.get("item").and_then(item),
                context: context(&j).unwrap_or_default(),
                status: Status::of(&text(&j, "status")),
                position: j.get("position").map(position).unwrap_or_default(),
                volume: count(&j, "volume").min(100) as u32,
                shuffle,
                again,
                quality: j.get("audio_quality").map(|q| text(q, "tier")).unwrap_or_default(),
                next: vec![],
                here: yes(&j, "is_active"),
                device: String::new(),
            }))
        }
        "track_changed" => Said::Song(j.get("item").and_then(item)),
        "playback_changed" => Said::Status(Status::of(&text(&j, "status")), now),
        "volume_changed" => Said::Volume(count(&j, "volume").min(100) as u32),
        "context_changed" => Said::Context(context(&j)?),
        "options_changed" => options(&j).map(|(s, a)| Said::Options(s, a))?,
        "position_sync" => Said::Position(position(j.get("position")?)),
        "queue_changed" => Said::Next(j.get("upcoming")?.list().iter().filter_map(|e| item(e.get("item")?)).collect()),
        "error" => Said::Refused(text(&j, "message")),
        _ => return None,
    })
}

/// What plays on another device, as the Web API tells it. `now`: the time, in milliseconds.
pub fn elsewhere(answer: &str, now: f64) -> Option<Now> {
    let j = Json::parse(answer)?;
    let d = j.get("device")?;
    let playing = j.get("is_playing") == Some(&Json::Bool(true));
    Some(Now {
        song: j.get("item").and_then(|s| song(s, None)),
        context: j.get("context").map(|c| Named { name: String::new(), uri: text(c, "uri") }).unwrap_or_default(),
        status: if playing { Status::Playing } else { Status::Paused },
        position: Position { ms: count(&j, "progress_ms") as f64, at: now, speed: 1.0 },
        volume: count(d, "volume_percent").min(100) as u32,
        shuffle: j.get("shuffle_state") == Some(&Json::Bool(true)),
        again: Again::of(&text(&j, "repeat_state")),
        quality: String::new(),
        next: vec![],
        here: false,
        device: text(d, "name"),
    })
}

/// Something to tell Soloist, with what goes with it.
pub fn command(name: &str, more: &[(&str, Json)]) -> String {
    let mut all = vec![("type".to_owned(), Json::Text("command".into())), ("command".to_owned(), Json::Text(name.into()))];
    all.extend(more.iter().map(|(k, v)| ((*k).to_owned(), v.clone())));
    Json::Object(all).to_string()
}

/// `3:07`, `1:02:07`
pub fn clock(ms: f64) -> String {
    let s = (ms.max(0.0) / 1000.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SONG: &str = r#"{"uri":"spotify:track:2JRo0gjbX4GrCqBYdRohoo","name":"Clair de lune","duration_ms":301000,"explicit":false,
        "artists":[{"name":"Claude Debussy","uri":"spotify:artist:1Uff91EOsvd99rtAupatMP"}],
        "album":{"name":"Suite bergamasque","uri":"spotify:album:4aawyAB9vmqN3uQ7FjRGTy","images":[
            {"url":"https://i.scdn.co/image/a640","width":640,"height":640},{"url":"https://i.scdn.co/image/a300","width":300,"height":300},
            {"url":"https://i.scdn.co/image/a64","width":64,"height":64}]}}"#;

    #[test]
    fn the_page_and_soloist_are_heard_alike() {
        let t = r#"{"type":"playback_state","item":{"uri":"spotify:track:a","name":"Lune","duration_ms":9000,"artists":[{"name":"Ada","uri":"spotify:artist:b"}],
            "album":{"uri":"spotify:album:c","name":"Suite","images":[{"url":"https://i.scdn.co/image/x","width":300,"height":300}]}},"context":{"uri":"spotify:album:c",
            "name":"Suite"},"status":"playing","position":{"position_ms":1200,"timestamp_ms":5,"speed":1},"volume":40,"options":{"shuffle":true,"repeat":"track"},"is_active":true}"#;
        let Some(Said::State(n)) = heard(t, 0.0) else { panic!() };
        let s = n.song.unwrap();
        assert_eq!((s.name.as_str(), s.by().as_str(), s.ms, n.context.name.as_str()), ("Lune", "Ada", 9000, "Suite"));
        assert!(n.here && n.shuffle && n.again == Again::One && n.status.on() && n.position.ms == 1200.0 && !s.cover.medium.is_empty());
        let Some(Said::Next(l)) = heard(r#"{"type":"queue_changed","upcoming":[{"item":{"uri":"spotify:track:a","name":"Lune"}}]}"#, 0.0)
        else {
            panic!()
        };
        assert_eq!(l.len(), 1);
        // A key of before the sound was asked for.
        assert!(
            !plays(r#"{"access_token":"k","scope":"user-top-read"}"#) && plays(r#"{"scope":"user-top-read streaming"}"#) && plays("{}")
        );
    }

    #[test]
    fn a_song_is_the_same_in_every_box_it_comes_in() {
        let bare = songs(&format!(r#"{{"items":[{SONG}],"total":1}}"#)).unwrap();
        for key in ["track", "item"] {
            let boxed = songs(&format!(r#"{{"items":[{{"added_at":"x","{key}":{SONG}}}],"total":240}}"#)).unwrap();
            assert_eq!((&boxed.all, boxed.total), (&bare.all, 240));
        }
        let s = &bare.all[0];
        assert_eq!((s.by().as_str(), s.album.name.as_str(), s.ms), ("Claude Debussy", "Suite bergamasque", 301_000));
        let c = &s.cover;
        assert!(c.small.ends_with("a64") && c.medium.ends_with("a300") && c.large.ends_with("a640"));
    }

    #[test]
    fn what_is_gone_leaves_no_hole() {
        let l = songs(&format!(r#"{{"items":[{{"track":null}},{{"track":{{"uri":"local","name":"x"}}}},{{"track":{SONG}}}],"total":3}}"#))
            .unwrap();
        assert_eq!((l.all.len(), l.total, l.read), (1, 3, 3));
        assert_eq!(cards(r#"{"items":[null,{"uri":"spotify:playlist:"}],"total":2}"#, "").unwrap().all, []);
    }

    #[test]
    fn pictures_only_come_from_spotify() {
        for bad in ["https://evil.example/a.jpg", "http://i.scdn.co/a", "https://i.scdn.co.evil.example/a", "file:///c:/x"] {
            let c = cards(&format!(r#"{{"items":[{{"uri":"spotify:album:a1","name":"x","images":[{{"url":"{bad}"}}]}}]}}"#), "").unwrap();
            assert_eq!(c.all[0].cover, Cover::default(), "{bad}");
        }
    }

    #[test]
    fn a_playlist_knows_whose_it_is() {
        let p = r#"{"items":[{"uri":"spotify:playlist:p1","name":"Matin","owner":{"id":"me","display_name":"Moi"},
            "images":[{"url":"https://mosaic.scdn.co/640/x","width":null,"height":null}]}],"total":61}"#;
        let l = cards(p, "me").unwrap();
        assert!(l.all[0].mine && l.all[0].by == "Moi" && l.total == 61);
        assert_eq!(l.all[0].cover.small, l.all[0].cover.large);
        assert!(!cards(p, "").unwrap().all[0].mine);
    }

    #[test]
    fn the_songs_of_an_album_have_its_cover() {
        let a = r#"{"uri":"spotify:album:a1","name":"Suite","artists":[{"name":"Debussy","uri":"spotify:artist:d1"}],
            "images":[{"url":"https://i.scdn.co/image/a300","width":300}],
            "tracks":{"items":[{"uri":"spotify:track:t1","name":"Prélude","duration_ms":1000,"artists":[]}],"total":4}}"#;
        let (c, s) = whole(a, "").unwrap();
        assert_eq!((c.by.as_str(), s.total), ("Debussy", 4));
        assert_eq!((s.all[0].album.name.as_str(), &s.all[0].cover), ("Suite", &c.cover));
    }

    #[test]
    fn everything_found_has_its_place() {
        let f = found(
            &format!(
                r#"{{"tracks":{{"items":[{SONG}]}},"artists":{{"items":[{{"uri":"spotify:artist:a1","name":"D"}}]}},
            "playlists":{{"items":[null]}}}}"#
            ),
            "",
        )
        .unwrap();
        assert_eq!((f.songs.len(), f.artists.len(), f.albums.len(), f.playlists.len()), (1, 1, 0, 0));
        assert_eq!(found(r#"{"error":{"status":401}}"#, ""), None);
    }

    #[test]
    fn an_address_is_made_of_nothing_else() {
        assert_eq!(page("spotify:track:2JRo0gjb").as_deref(), Some("https://open.spotify.com/track/2JRo0gjb"));
        for bad in ["spotify:track:../x", "spotify:user:me", "spotify:track:", "calc.exe"] {
            assert_eq!(page(bad), None, "{bad}");
        }
        assert_eq!(search("où & quand?"), "search?q=o%C3%B9%20%26%20quand%3F&type=track%2Cartist%2Calbum%2Cplaylist&limit=10");
        assert_eq!(play("spotify:album:a", "spotify:track:b"), r#"{"context_uri":"spotify:album:a","offset":{"uri":"spotify:track:b"}}"#);
        assert_eq!(play("", "spotify:track:b"), r#"{"uris":["spotify:track:b"]}"#);
        assert_eq!(play_these(&["a".into(), "b\"".into()], 1), r#"{"uris":["a","b\""],"offset":{"position":1}}"#);
    }

    #[test]
    fn the_sign_in_carries_no_secret() {
        let u = sign_in(&"a".repeat(32), 54321, "s", "c");
        assert!(u.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A54321%2Fcallback") && u.contains("code_challenge_method=S256"));
        assert!(!first("id", 1, "code", "proof").contains("secret") && RETURN.ends_with("/callback"));
        assert!(is_client("0123456789abcdef0123456789ABCDEF") && !is_client("0123") && !is_client(&"g".repeat(32)));
    }

    /// As in the documentation of Soloist.
    const STATE: &str = r#"{"type":"playback_state","status":"playing","audio_quality":{"tier":"lossless","source_bit_depth":24},
        "item":{"uri":"spotify:track:2JRo","entity_type":"track","decorations":{"identity":{"name":"My Song"},
            "visual_identity":{"cover":[{"url":"https://i.scdn.co/image/l","size":"large"},{"url":"https://i.scdn.co/image/s","size":"small"}]},
            "parent":{"entity":{"uri":"spotify:album:4aaw","entity_type":"album","decorations":{"identity":{"name":"Album"}}}},
            "creators":[{"entity":{"uri":"spotify:artist:x","decorations":{"identity":{"name":"Artist"}}}}],
            "playback":{"duration_ms":210000,"content_ratings":["explicit"]}}},
        "context":{"uri":"spotify:playlist:37i9","entity_type":"playlist","decorations":{"identity":{"name":"Hits"}}},
        "position":{"position_ms":45000,"timestamp_ms":1000,"speed":1.0},"volume":65,"is_active":true,
        "options":{"shuffle":true,"repeat":"track","playback_speed":1.0,"modes":{}},"available_actions":{"pause":{}}}"#;

    #[test]
    fn the_player_is_followed_from_afar() {
        let mut n = Now { device: "PC".into(), ..Default::default() };
        n.hear(heard(STATE, 0.0).unwrap());
        let s = n.song.clone().unwrap();
        assert_eq!(
            (s.name.as_str(), s.by().as_str(), s.album.name.as_str(), s.ms, s.explicit),
            ("My Song", "Artist", "Album", 210_000, true)
        );
        assert!(s.cover.small.ends_with("/s") && s.cover.large.ends_with("/l"));
        assert_eq!((n.volume, n.shuffle, n.again, n.here, n.quality.as_str()), (65, true, Again::One, true, "lossless"));
        assert_eq!((n.context.name.as_str(), n.device.as_str()), ("Hits", "PC"));
        // It goes on by itself between two messages, and not past the end.
        assert_eq!((n.ms(3000.0), n.ms(1e9)), (47_000.0, 210_000.0));
        n.hear(heard(r#"{"type":"playback_changed","status":"paused"}"#, 3000.0).unwrap());
        assert_eq!(n.ms(9000.0), 47_000.0);
        n.toggle(9000.0);
        assert_eq!((n.status, n.ms(10_000.0)), (Status::Playing, 48_000.0));
        n.hear(heard(r#"{"type":"position_sync","position":{"position_ms":5,"timestamp_ms":10000,"speed":0.0}}"#, 0.0).unwrap());
        assert_eq!(n.ms(20_000.0), 5.0);
    }

    #[test]
    fn what_comes_next_and_what_went_wrong() {
        let q = r#"{"type":"queue_changed","previous":[],"upcoming":[{"uid":"u","source":"queue",
            "item":{"uri":"spotify:track:n","entity_type":"track","decorations":{"identity":{"name":"Next"}}}}]}"#;
        assert!(matches!(heard(q, 0.0), Some(Said::Next(l)) if l.len() == 1 && l[0].name == "Next"));
        assert_eq!(heard(r#"{"type":"auth_state","logged_in":false,"is_active":false,"device_name":"x"}"#, 0.0), Some(Said::Signed(false)));
        assert_eq!(heard(r#"{"type":"error","message":"no"}"#, 0.0), Some(Said::Refused("no".into())));
        for other in [r#"{"type":"command_result","command":"pause"}"#, "nonsense", "{}"] {
            assert_eq!(heard(other, 0.0), None);
        }
    }

    #[test]
    fn a_command_is_what_soloist_expects() {
        assert_eq!(
            command("seek", &[("position_ms", Json::Number(30000.0))]),
            r#"{"type":"command","command":"seek","position_ms":30000}"#
        );
        assert_eq!(
            command("set_shuffle", &[("enabled", Json::Bool(true))]),
            r#"{"type":"command","command":"set_shuffle","enabled":true}"#
        );
    }

    #[test]
    fn a_phone_can_have_the_music() {
        let n = elsewhere(
            &format!(
                r#"{{"device":{{"name":"Pixel","volume_percent":40}},"is_playing":true,"progress_ms":1000,
            "shuffle_state":false,"repeat_state":"context","context":{{"uri":"spotify:album:a"}},"item":{SONG}}}"#
            ),
            500.0,
        )
        .unwrap();
        assert_eq!((n.device.as_str(), n.here, n.volume, n.again, n.ms(1500.0)), ("Pixel", false, 40, Again::All, 2000.0));
        assert_eq!(elsewhere("", 0.0), None);
    }

    #[test]
    fn time_is_written_as_on_a_record() {
        assert_eq!([187_000.0, 0.0, 3_727_999.0].map(clock), ["3:07", "0:00", "1:02:07"]);
        assert_eq!([Again::Off, Again::All, Again::One].map(Again::next), [Again::All, Again::One, Again::Off]);
    }
}
