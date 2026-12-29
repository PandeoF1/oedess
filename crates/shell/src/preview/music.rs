//! The music of the pictures.

use oedess_core::config::Config;
use oedess_core::spotify::{Card, Cover, Named, Now, Position, Song, Status};
use oedess_core::style::{System, Theme};
use oedess_core::text::Lang;

use super::cover;
use crate::gfx::icons::{CARD, IconId, LARGE, SIDE};
use crate::paint::Painter;
use crate::sys::spotify::Own;
use crate::sys::spotify::soloist::Engine;
use crate::views::music::{Account, Listing, Music, Place, accent_of};

pub struct Demo {
    pub m: Music,
    pub covers: Vec<[IconId; 3]>,
}

impl Demo {
    pub fn theme(&self, c: &Config, sys: &System) -> Theme {
        let dark = Theme::resolve(c, sys).dark;
        let mut c = c.clone();
        c.glass.windows = c.music.glass.over(&c.glass.windows);
        if c.music.accent == "cover" {
            let [r, g, b, _] = accent_of(self.m.tones[0], dark).array().map(|v| (v * 255.0) as u8);
            c.accent = format!("#{r:02x}{g:02x}{b:02x}");
        } else if c.music.accent != "auto" {
            c.accent = c.music.accent.clone();
        }
        Theme::resolve(&c, sys)
    }
}

/// Songs nobody has written, by people who do not exist.
pub fn demo(p: &mut Painter, scene: &str, lang: Lang) -> Demo {
    let covers: Vec<[IconId; 3]> = (0..9)
        .map(|n| [SIDE, CARD, if n == 0 { LARGE } else { CARD }].map(|side| p.icons.insert(&p.gfx, &cover(n, side)).unwrap()))
        .collect();
    let picture = |n: usize| Cover { small: n.to_string(), ..Cover::default() };
    let named = |kind: &str, name: &str| Named {
        name: name.into(),
        uri: format!("spotify:{kind}:{}", name.replace(|c: char| !c.is_ascii_alphanumeric(), "")),
    };
    let songs: Vec<Song> = [
        ("Night train", "Maren Holt", "Slow windows", 0, 214),
        ("Paper boats", "The Quiet Hours", "Low tide", 1, 187),
        ("Copper sky", "Ilo & Wren", "Copper sky", 2, 241),
        ("Second summer", "Maren Holt", "Slow windows", 0, 203),
        ("Glasshouse", "Vera Lund", "Orchard", 3, 262),
        ("Halfway home", "North Pier", "Harbour lights", 4, 178),
        ("Blue hour", "Sable", "Afterglow", 5, 229),
        ("Tangerine", "Ilo & Wren", "Copper sky", 2, 195),
        ("Lanterns", "Oda Finch", "Moss", 6, 246),
        ("Northern line", "The Quiet Hours", "Low tide", 1, 211),
        ("Afterglow", "Sable", "Afterglow", 5, 233),
        ("Salt", "Vera Lund", "Orchard", 3, 199),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (name, by, album, n, s))| Song {
        uri: format!("spotify:track:s{i}"),
        name: name.into(),
        artists: by.split(" & ").map(|b| named("artist", b)).collect(),
        album: named("album", album),
        cover: picture(n),
        ms: s * 1000,
        explicit: i == 4,
    })
    .collect();
    let card = |kind: &str, name: &str, by: &str, n: usize, mine: bool| {
        let Named { name, uri } = named(kind, name);
        Card { uri, name, by: by.into(), cover: picture(n), mine }
    };
    let say = |en: &'static str, fr: &'static str| if lang == Lang::Fr { fr } else { en };
    let library = vec![
        card("playlist", say("Evening drive", "Route du soir"), "Camille", 7, true),
        card("playlist", say("Sunday, slowly", "Dimanche, doucement"), "Camille", 6, true),
        card("playlist", "Focus", "Camille", 3, true),
        card("playlist", say("Kitchen dance floor", "Ça danse en cuisine"), "Noor", 8, false),
        card("playlist", say("Rain on the window", "Pluie au carreau"), "Camille", 5, true),
        card("playlist", say("Long run", "Footing long"), "Camille", 2, true),
        card("playlist", say("New finds", "Trouvailles"), "Camille", 4, true),
        card("album", "Slow windows", "Maren Holt", 0, false),
        card("album", "Orchard", "Vera Lund", 3, false),
        card("album", "Low tide", "The Quiet Hours", 1, false),
        card("album", "Afterglow", "Sable", 5, false),
        card("album", "Moss", "Oda Finch", 6, false),
    ];
    let open = library[0].uri.clone();
    let mut m = Music {
        account: Account::In("Camille Moreau".into()),
        engine: Engine::Ready,
        place: match scene {
            "songs-list" => Place::Open(open.clone()),
            "songs-stage" => Place::Stage,
            "songs-look" => Place::Look,
            "songs-setup" => Place::Setup,
            _ => Place::Home,
        },
        ..Music::default()
    };
    if scene == "songs-setup" {
        (m.account, m.engine) = (Account::Out, Engine::Missing);
    }
    let list = |from: usize| Listing {
        songs: songs.iter().cycle().skip(from).take(12).cloned().collect(),
        total: 12,
        read: 12,
        known: true,
        ..Listing::default()
    };
    m.lists.insert(Place::Own(Own::Recent), list(1));
    m.lists.insert(Place::Own(Own::TopSongs), list(5));
    m.lists.insert(Place::Open(open.clone()), Listing { card: Some(library[0].clone()), total: 86, read: 86, ..list(0) });
    m.artists = ["Maren Holt", "Sable", "Vera Lund", "Oda Finch", "North Pier"]
        .iter()
        .zip([8, 5, 3, 6, 4])
        .map(|(a, n)| card("artist", a, "", n, false))
        .collect();
    m.liked = [0, 3, 6].map(|n| (songs[n].uri.clone(), true)).into();
    m.now = Now {
        song: Some(songs[0].clone()),
        context: Named { name: library[0].name.clone(), uri: open },
        status: Status::Playing,
        position: Position { ms: 83_000.0, at: 0.0, speed: 1.0 },
        volume: 64,
        shuffle: true,
        quality: "lossless".into(),
        next: songs[1..8].to_vec(),
        here: true,
        ..Now::default()
    };
    m.library = library;
    m.tones = oedess_core::icon::palette(&cover(0, SIDE)).unwrap();
    Demo { m, covers }
}
