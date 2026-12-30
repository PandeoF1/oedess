//! The music: an account at Spotify, in a window of glass.
//!
//! Spotify asks for its covers to be left alone: never cut, blurred, moved or written on. The light on the window is made of
//! their colours instead, and what one clicks stands next to them.

mod look;
mod setup;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::Instant;

use oedess_core::color::Color;
use oedess_core::config::{Ambience, Deck, Glass, Music as Wishes, Row, Side, Sound};
use oedess_core::field::Field;
use oedess_core::geom::Rect;
use oedess_core::motion::Spring;
use oedess_core::spotify::{self as says, Again, Card, Cover, Device, Found, Named, Now, Song};
use oedess_core::style::Theme;
use oedess_core::text::S;

use super::frame::{self, STRIP};
use crate::gfx::atlas::{TextStyle, Weight};
use crate::gfx::draw::{Align, GlassSpec, IconDraw};
use crate::gfx::glyphs::Glyph;
use crate::gfx::icons::IconId;
use crate::model::{Action, Do, Recipe};
use crate::sys::spotify::Own;
use crate::sys::spotify::soloist::Engine;
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, CAPTION_BOLD, DISPLAY, Node, Range, Role, STRONG, TITLE, Ui, id};

const GAP: f32 = 8.0;
const DECK: f32 = 84.0;
const LOW_DECK: f32 = 66.0;
const HEAD: TextStyle = TextStyle::new(17.0, Weight::Semibold);
/// As Spotify wants the corners of its covers.
const SMALL_CORNER: f32 = 4.0;
const CORNER: f32 = 8.0;

/// A page.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Home,
    Search,
    Own(Own),
    /// A playlist, an album or an artist.
    Open(String),
    Kept(Keep),
    Queue,
    Stage,
    Look,
    Setup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Keep {
    Playlists,
    Albums,
    Artists,
}

impl Keep {
    pub const ALL: [Self; 3] = [Self::Playlists, Self::Albums, Self::Artists];

    pub fn holds(self, c: &Card) -> bool {
        says::kind(&c.uri) == ["playlist", "album", "artist"][self as usize]
    }

    fn name(self) -> S {
        [S::MusicPlaylists, S::MusicAlbums, S::MusicArtists][self as usize]
    }
}

/// Where a song that is clicked stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum From {
    Page,
    Recent,
    Top,
    Found,
    Next,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Writing {
    Search,
    Client,
    Key,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Put {
    Text(String),
    Number(f32),
    Flag(bool),
}

/// Everything that can be done here.
#[derive(Clone, Debug, PartialEq)]
pub enum Tune {
    Go(Place),
    Travel(i32),
    Keep(Keep),
    Write(Writing),
    Toggle,
    Next,
    Previous,
    Shuffle,
    Again,
    /// Milliseconds.
    Seek(f32),
    Volume(f32),
    Mute,
    Song(From, usize),
    SongMenu(From, usize),
    /// Everything on this page, or in that list.
    All(String, bool),
    CardMenu(String),
    Like(String),
    Enqueue(String),
    /// The lists a song can go to, then one of them.
    Lists(String),
    AddTo(String, String),
    RemoveFrom(String, String),
    NewList(Option<String>),
    Devices,
    MoveTo(String),
    More,
    Sleep(u32),
    Link(String),
    Put(&'static str, Put),
    /// The library is this wide, from the edge of the window: narrow, it shows covers only, and then nothing.
    Side(f32),
    /// It goes, or comes back as it was.
    Fold,
    Theme(usize),
    /// A whole glass, or that of the other windows.
    Kind(Option<&'static Recipe>),
    Settings,
    Row(Row),

    Dashboard,
    CopyReturn,
    SignIn,
    SignOut,
    GetPlayer,
    Install,
    GetKey,
    /// The app of Spotify, where the player is chosen once.
    OpenSpotify,
    /// Another player.
    Sound(Sound),
    /// Another application of Spotify than the one that is known.
    OtherApp,
    SaveKey,
    Restart,
}

/// Starts and ends gently, between 0 and 1.
fn smooth(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

pub fn act(t: Tune) -> Action {
    Action::Suite(Do::Music(t))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Account {
    #[default]
    Out,
    /// In the browser.
    Leaving,
    /// Its name comes a moment later.
    In(String),
}

/// The songs of a page, as far as they have been read.
#[derive(Clone, Debug, Default)]
pub struct Listing {
    pub card: Option<Card>,
    pub songs: Vec<Song>,
    pub total: usize,
    /// How far they have been read. Some of them may be gone, and not be there.
    pub read: usize,
    /// More of them are on their way.
    pub waiting: bool,
    /// Spotify has answered, if only that there is nothing.
    pub known: bool,
    pub albums: Vec<Card>,
}

pub struct Music {
    pub account: Account,
    pub engine: Engine,
    pub now: Now,
    pub library: Vec<Card>,
    pub artists: Vec<Card>,
    /// By the address of Spotify, or the name of our own.
    pub lists: HashMap<Place, Listing>,
    pub found: Option<(String, Found)>,
    pub liked: HashMap<String, bool>,
    pub devices: Vec<Device>,
    pub place: Place,
    pub back: Vec<(Place, f32)>,
    pub forward: Vec<(Place, f32)>,
    pub scroll: Spring,
    pub side_scroll: Spring,
    /// How high the page and the library are, as drawn last.
    pub depth: Cell<(f32, f32)>,
    pub keep: Keep,
    pub writing: Option<(Writing, Field)>,
    pub words: String,
    pub client: String,
    pub key: String,
    /// Where the hand holds the song.
    pub seek: Option<f32>,
    pub before_mute: u32,
    pub toast: Option<(S, Instant)>,
    pub trouble: Option<S>,
    pub sleep: Option<Instant>,
    pub thumbs: RefCell<HashMap<&'static str, Spring>>,
    /// The two colours of the cover, and where they are on their way from the last ones.
    pub tones: [Color; 2],
    pub last_tones: [Color; 2],
    pub dawn: Spring,
    /// The song on display, the one before it, and how far one has given way to the other.
    pub shown: Option<Song>,
    pub last: Option<Song>,
    pub turn: Spring,
    /// The same for the cover, which may take a moment to come: until then the last one stays.
    pub face: Spring,
    /// Something of the library that is on its way to another place.
    pub carry: Option<Carry>,
    /// Where the first of them is, and how far it is to the next.
    pub rows: Cell<(f32, f32)>,
}

pub struct Carry {
    pub uri: String,
    /// Where it was taken.
    pub from: (f32, f32),
    /// The hand, and how far below the top of the row it holds it.
    pub y: f32,
    pub grab: f32,
    /// It has left its place: this is no click.
    pub on: bool,
}

impl Default for Music {
    fn default() -> Self {
        let plain = [Color::hex(0x3d6f8f), Color::hex(0x6a5a9a)];
        let still = |v| Spring::new(v, 0.32, 1.0);
        Self {
            account: Account::Out,
            engine: Engine::Missing,
            now: Now { volume: 50, ..Now::default() },
            library: vec![],
            artists: vec![],
            lists: HashMap::new(),
            found: None,
            liked: HashMap::new(),
            devices: vec![],
            place: Place::Home,
            back: vec![],
            forward: vec![],
            scroll: still(0.0),
            side_scroll: still(0.0),
            depth: Cell::new((0.0, 0.0)),
            keep: Keep::Playlists,
            writing: None,
            words: String::new(),
            client: String::new(),
            key: String::new(),
            seek: None,
            before_mute: 50,
            toast: None,
            trouble: None,
            sleep: None,
            thumbs: RefCell::new(HashMap::new()),
            tones: plain,
            last_tones: plain,
            dawn: Spring::new(1.0, 1.3, 1.0),
            shown: None,
            last: None,
            turn: Spring::new(1.0, 0.7, 1.0),
            face: Spring::new(1.0, 0.8, 1.0),
            carry: None,
            rows: Cell::new((0.0, 50.0)),
        }
    }
}

impl Music {
    pub fn songs(&self, from: From) -> &[Song] {
        let of = |p: &Place| self.lists.get(p).map_or(&[][..], |l| &l.songs);
        match from {
            From::Page => of(&self.place),
            From::Recent => of(&Place::Own(Own::Recent)),
            From::Top => of(&Place::Own(Own::TopSongs)),
            From::Found => self.found.as_ref().map_or(&[], |f| &f.1.songs),
            From::Next => &self.now.next,
        }
    }

    /// The colours of the light at this moment.
    pub fn light(&self) -> [Color; 2] {
        let k = self.dawn.value.clamp(0.0, 1.0);
        [0, 1].map(|i| self.last_tones[i].mix(self.tones[i], k))
    }

    pub fn ms(&self, now: f64) -> f64 {
        self.seek.map_or_else(|| self.now.ms(now), f64::from)
    }

    fn likes(&self, uri: &str) -> bool {
        self.place == Place::Own(Own::Liked) && !self.liked.contains_key(uri) || self.liked.get(uri) == Some(&true)
    }

    /// Ends what is being typed. It is kept where it belongs already.
    pub fn stop_writing(&mut self) {
        self.writing = None;
    }

    /// Whether there is something else to show than how to begin.
    pub fn open(&self) -> bool {
        matches!(self.account, Account::In(_)) && self.place != Place::Setup
    }
}

/// The library with nothing but covers.
const SLIM: f32 = 72.0;
/// A window that is not even this wide has no room for a library.
const TIGHT: f32 = 520.0;
/// Names one line of which would hold nothing are better left out.
const NAMES: f32 = 200.0;

/// What becomes of the library when its edge is carried to `x`.
pub fn side_at(x: f32) -> (Side, Option<f32>) {
    let wide = x - GAP;
    match () {
        _ if wide < SLIM * 0.6 => (Side::Off, None),
        _ if wide < (SLIM + NAMES) * 0.5 => (Side::Slim, None),
        _ => (Side::Wide, Some(wide.clamp(NAMES, 420.0).round())),
    }
}

/// The edge of the library, that one can carry.
pub fn side_edge() -> u64 {
    id("music-edge")
}

/// Where everything goes in a window of this size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub side: Option<Rect>,
    pub slim: bool,
    pub deck: Option<Rect>,
    /// What scrolls.
    pub body: Rect,
    /// The line of the title, right of the library.
    pub head: Rect,
}

pub fn layout((w, h): (f32, f32), c: &Wishes, open: bool) -> Layout {
    if !open {
        let head = Rect::new(0.0, 0.0, w, STRIP);
        return Layout { side: None, slim: false, deck: None, body: Rect::new(0.0, STRIP, w, (h - STRIP).max(0.0)), head };
    }
    let slim = c.side == Side::Slim || w < 860.0;
    let wide = match c.side {
        Side::Off => 0.0,
        _ if w < TIGHT => 0.0,
        _ if slim => SLIM,
        // What it takes more than usual, it takes from a window that has it.
        _ => c.side_width.min(w - 616.0),
    };
    let side = (wide > 0.0).then(|| Rect::new(GAP, GAP, wide, h - 2.0 * GAP));
    let x = side.map_or(0.0, |s| s.right());
    let tall = if w - x < 660.0 { LOW_DECK } else { DECK };
    let y = if c.player == Deck::Bottom { h - GAP - tall } else { STRIP };
    let deck = Rect::new(x + GAP, y, w - x - 2.0 * GAP, tall);
    let body = match c.player {
        Deck::Bottom => Rect::new(x, STRIP, w - x, (deck.y - GAP - STRIP).max(0.0)),
        Deck::Top => Rect::new(x, deck.bottom() + GAP, w - x, (h - deck.bottom() - GAP).max(0.0)),
    };
    Layout { side, slim, deck: Some(deck), body, head: Rect::new(x, 0.0, w - x, STRIP) }
}

/// Finds a cover that is on the graphics card, or has it fetched. The number: how many pixels wide it will be.
pub type Art<'a> = &'a dyn Fn(&Cover, f32) -> Option<IconId>;

pub struct MusicView<'a> {
    pub m: &'a Music,
    pub c: &'a Wishes,
    /// What the other windows are made of, that this one follows unless it is told otherwise.
    pub glass: &'a Glass,
    pub own: &'a Theme,
    pub art: Art<'a>,
    /// By the clock of Spotify.
    pub now: f64,
    /// Of the day.
    pub hour: u32,
    pub zoomed: bool,
    pub front: bool,
}

impl MusicView<'_> {
    /// The glass, its light, and the two panes that float on it: drawn once, and again only when one of them changes.
    pub fn ground(&self, ui: &mut Ui, size: (f32, f32)) {
        frame::ground(ui, size, self.zoomed, 0.18);
        let t = ui.t;
        let (w, h) = size;
        let force = if t.high_contrast { 0.0 } else { self.c.strength };
        let ends = match self.c.ambience {
            Ambience::None => None,
            Ambience::Accent => Some([t.accent, t.accent.mix(if t.dark { Color::hex(0x3b2f8f) } else { Color::hex(0xb8a8ff) }, 0.55)]),
            Ambience::Cover => Some(self.m.light()),
        };
        if let Some(ends) = ends.filter(|_| force > 0.0) {
            // Text is written on it: never too bright for white letters, nor too dark for black ones.
            let [a, b] = ends.map(|c| calm(c, t.dark));
            let big = w.max(h);
            let mut glow = |x: f32, y: f32, r: f32, c: Color| {
                let r = r * big;
                ui.d.glow(Rect::new(x * w - r, y * h - r * 0.8, r * 2.0, r * 1.6), c);
            };
            let k = (force * 1.7).min(1.0);
            glow(0.08, 0.05, 0.75, a.alpha(k));
            glow(1.00, 0.95, 0.80, b.alpha(k));
            glow(0.70, 0.02, 0.45, a.mix(b, 0.5).alpha(0.6 * k));
        }
        let l = layout(size, self.c, self.m.open());
        for (r, radius) in l.side.map(|r| (r, 16.0)).into_iter().chain(l.deck.map(|r| (r, r.h * 0.34))) {
            pane(ui, r, radius);
        }
    }

    pub fn draw(&self, ui: &mut Ui, size: (f32, f32)) {
        let l = layout(size, self.c, self.m.open());
        let margin = if l.body.w < 640.0 { 16.0 } else { 26.0 };
        ui.d.clip = Some(l.body);
        let top = l.body.y - self.m.scroll.value.round();
        let page = Rect::new(l.body.x + margin, top + 6.0, l.body.w - 2.0 * margin, 0.0);
        let bottom = if !self.m.open() {
            setup::draw(self, ui, page)
        } else {
            match &self.m.place {
                Place::Home => self.home(ui, page),
                Place::Search => self.search(ui, page),
                Place::Kept(k) => self.kept(ui, page, *k),
                Place::Queue => self.queue(ui, page),
                Place::Stage => self.stage(ui, page, l.body),
                Place::Look => look::draw(self, ui, page),
                Place::Own(_) | Place::Open(_) => self.listing(ui, page),
                Place::Setup => page.y,
            }
        };
        ui.d.clip = None;
        let mut depth = (bottom + 18.0 - top, 0.0);
        if let Some(r) = l.side {
            depth.1 = self.side(ui, r, l.slim);
            self.edge(ui, r, size.0);
        }
        self.m.depth.set(depth);
        self.bar(ui, l.body, depth.0, self.m.scroll.value);
        if let Some(r) = l.deck {
            self.deck(ui, r);
        }
        self.head(ui, l.head, size.0);
        if let Some((s, _)) = self.m.toast {
            let s = ui.tr(s);
            let w = ui.d.measure(s, BODY_MEDIUM, l.body.w - 60.0) + 32.0;
            let r = Rect::new(l.body.x + (l.body.w - w) * 0.5, l.body.bottom() - 46.0, w, 34.0);
            frame::sheet(ui, r, 17.0);
            ui.label(id("toast"), r, s.into());
            let ink = ui.t.text;
            ui.d.text(s, BODY_MEDIUM, r, Align::Center, ink);
        }
    }

    /// Where one is in a long page.
    fn bar(&self, ui: &mut Ui, r: Rect, depth: f32, at: f32) {
        if depth <= r.h + 1.0 || r.h < 60.0 {
            return;
        }
        let h = (r.h * r.h / depth).max(28.0);
        let y = r.y + (r.h - h) * (at / (depth - r.h)).clamp(0.0, 1.0);
        let c = ui.t.text.alpha(0.22);
        ui.d.fill(Rect::new(r.right() - 7.0, y + 2.0, 3.5, h - 4.0), 1.75, c);
    }

    // -- pieces

    /// A cover, whole, or its place until it is there. `r` is square.
    fn cover(&self, ui: &mut Ui, c: &Cover, r: Rect) {
        let radius = if r.w < 100.0 { SMALL_CORNER } else { CORNER };
        let r = ui.d.snap(r);
        match (self.art)(c, r.w * ui.d.scale) {
            Some(i) => ui.d.icon(IconDraw { id: i, rect: r, radius, glyph: 0.0, ink: Color::WHITE, opacity: 1.0 }),
            None => {
                let (c, side) = (ui.t.text, (r.w * 0.4).min(64.0));
                ui.d.fill(r, radius, c.alpha(0.08));
                let (x, y) = r.center();
                ui.d.glyph(Glyph::Music, Rect::new(x - side * 0.5, y - side * 0.5, side, side), c.alpha(0.25));
            }
        }
    }

    /// The cover of what plays, over the one of what played before.
    fn sleeve(&self, ui: &mut Ui, s: &Song, r: Rect) {
        let k = self.m.face.value.clamp(0.0, 1.0);
        if let Some(last) = self.m.last.as_ref().filter(|_| k < 1.0) {
            self.cover(ui, &last.cover, r);
        }
        let was = ui.d.opacity;
        ui.d.opacity = was * if self.m.last.is_some() { k } else { 1.0 };
        self.cover(ui, &s.cover, r);
        ui.d.opacity = was;
    }

    /// Words of a song that has just come: they rise into their place.
    fn rising<R>(&self, ui: &mut Ui, by: f32, f: impl FnOnce(&mut Ui) -> R) -> R {
        let (opacity, offset, k) = (ui.d.opacity, ui.d.offset, self.m.turn.value.clamp(0.0, 1.0));
        (ui.d.opacity, ui.d.offset.1) = (opacity * smooth((k - 0.1) / 0.8), offset.1 + by * (1.0 - k));
        let r = f(ui);
        (ui.d.opacity, ui.d.offset) = (opacity, offset);
        r
    }

    /// Words that lead somewhere: those of Spotify always do. Returns where they end.
    #[allow(clippy::too_many_arguments)]
    fn link(&self, ui: &mut Ui, nid: u64, text: &str, style: TextStyle, r: Rect, ink: Color, to: Option<Tune>) -> f32 {
        let w = ui.d.measure(text, style, r.w).min(r.w);
        let own = Rect::new(r.x, r.y, w, r.h);
        let mut hover = 0.0;
        if let Some(t) = to {
            hover = ui.button(nid, own, text, act(t)).hover;
            ui.focus_ring(nid, own, 4.0);
        }
        let c = ink.mix(ui.t.text, hover);
        ui.d.text(text, style, r, Align::Left, c);
        if hover > 0.02 {
            let y = r.y + r.h * 0.5 + style.size() * 0.58;
            ui.d.fill(Rect::new(r.x, y, w, 1.0), 0.0, c.fade(hover * 0.8));
        }
        r.x + w
    }

    /// Everyone who made it, one after the other.
    fn names(&self, ui: &mut Ui, key: u64, all: &[Named], style: TextStyle, r: Rect, ink: Color) -> f32 {
        let mut x = r.x;
        for (i, a) in all.iter().enumerate() {
            if i > 0 {
                x += ui.d.text(", ", style, Rect::new(x, r.y, (r.right() - x).max(0.0), r.h), Align::Left, ink);
            }
            if r.right() - x < 14.0 {
                break;
            }
            let to = (says::kind(&a.uri) == "artist").then(|| Tune::Go(Place::Open(a.uri.clone())));
            x = self.link(ui, id((key, i)), &a.name, style, Rect::new(x, r.y, r.right() - x, r.h), ink, to);
        }
        x
    }

    /// A round button. `on`: it is lit.
    fn round(&self, ui: &mut Ui, r: Rect, g: Glyph, size: f32, on: bool, label: S, t: Tune) {
        let (nid, label) = (id(("music", label as usize, r.x as i32)), ui.tr(label));
        let touch = ui.node(Node {
            id: nid,
            rect: r,
            role: Role::Button,
            label: label.into(),
            action: Some(act(t)),
            alt: None,
            checked: on.then_some(true),
            range: None,
        });
        ui.wash(r, r.h * 0.5, touch, ui.t.text);
        let (x, y) = r.center();
        let ink = if on { ui.t.accent } else { ui.t.text_dim.mix(ui.t.text, touch.hover) };
        ui.d.glyph(g, Rect::new(x - size * 0.5, y - size * 0.5, size, size), ink);
        ui.focus_ring(nid, r, r.h * 0.5);
    }

    /// The one that matters, in the colour of the window.
    fn loud(&self, ui: &mut Ui, r: Rect, g: Glyph, label: S, t: Tune) {
        let (nid, label) = (id(("loud", r.x as i32, r.y as i32)), ui.tr(label));
        let touch = ui.button(nid, r, label, act(t));
        let grow = r.inset(-1.5 * touch.hover + if touch.press { 1.5 } else { 0.0 });
        ui.d.shadow(grow, None, grow.h * 0.5, 10.0, 3.0, 0.0, ui.t.accent.alpha(0.35));
        ui.d.gradient(grow, grow.h * 0.5, ui.t.accent.mix(Color::WHITE, 0.14), ui.t.accent);
        let (side, (x, y)) = (r.h * 0.46, r.center());
        ui.d.glyph(g, Rect::new(x - side * 0.5, y - side * 0.5, side, side), ui.t.on_accent);
        ui.focus_ring(nid, r, r.h * 0.5);
    }

    /// A button with words. `strong`: in the colour of the window. Returns how wide it is.
    fn pill(&self, ui: &mut Ui, (x, y): (f32, f32), g: Option<Glyph>, label: S, strong: bool, t: Tune) -> f32 {
        let (nid, label) = (id(("pill", label as usize)), ui.tr(label));
        let lead = if g.is_some() { 24.0 } else { 0.0 };
        let r = Rect::new(x, y, ui.d.measure(label, BODY_MEDIUM, 400.0).ceil() + 32.0 + lead, 34.0);
        let touch = ui.button(nid, r, label, act(t));
        let ink = if strong { ui.t.on_accent } else { ui.t.text };
        ui.d.fill(r, 17.0, if strong { ui.t.accent } else { ui.t.text.alpha(0.10) });
        ui.wash(r, 17.0, touch, ui.t.text);
        if let Some(g) = g {
            ui.d.glyph(g, Rect::new(r.x + 13.0, r.y + 9.0, 16.0, 16.0), ink);
        }
        ui.d.text(label, BODY_MEDIUM, Rect::new(r.x + 16.0 + lead, r.y, r.w - 24.0 - lead, r.h), Align::Left, ink);
        ui.focus_ring(nid, r, 17.0);
        r.w
    }

    /// The heart of a song.
    fn heart(&self, ui: &mut Ui, r: Rect, uri: &str, shown: bool) {
        let on = self.m.likes(uri);
        let (nid, label) = (id(("heart", uri, r.x as i32)), ui.tr(S::MusicLike));
        let touch = ui.node(Node {
            id: nid,
            rect: r,
            role: Role::Toggle,
            label: label.into(),
            action: Some(act(Tune::Like(uri.into()))),
            alt: None,
            checked: Some(on),
            range: None,
        });
        ui.wash(r, r.h * 0.5, touch, ui.t.text);
        if on || shown || touch.hover > 0.0 {
            let (x, y) = r.center();
            let ink = if on { ui.t.accent } else { ui.t.text_dim };
            ui.d.glyph(if on { Glyph::Hearted } else { Glyph::Heart }, Rect::new(x - 8.0, y - 8.0, 16.0, 16.0), ink);
        }
        ui.focus_ring(nid, r, r.h * 0.5);
    }

    fn row_height(&self) -> f32 {
        if self.c.compact { 42.0 } else { 56.0 }
    }

    /// One song of a list.
    fn row(&self, ui: &mut Ui, r: Rect, from: From, n: usize, s: &Song) {
        let t = ui.t;
        let (dim, on) = (t.text_dim, self.m.now.song.as_ref().is_some_and(|p| p.uri == s.uri));
        let nid = id((from, n));
        let touch = ui.node(Node {
            id: nid,
            rect: r,
            role: Role::Button,
            label: format!("{}, {}", s.name, s.by()),
            action: Some(act(Tune::Song(from, n))),
            alt: Some(act(Tune::SongMenu(from, n))),
            checked: on.then_some(true),
            range: None,
        });
        // The hand may be on a word of the row.
        let over = ui.hovered(r) && ui.d.clip.is_none_or(|c| ui.hovered(c));
        if on {
            ui.d.fill(r, 10.0, t.accent.alpha(0.14));
        }
        ui.wash(r, 10.0, touch, t.text);
        let mid = |x: f32, w: f32, side: f32| Rect::new(x + (w - side) * 0.5, r.y + (r.h - side) * 0.5, side, side);
        if over {
            let playing = on && self.m.now.status.on();
            ui.d.glyph(if playing { Glyph::Pause } else { Glyph::Play }, mid(r.x + 4.0, 34.0, 14.0), t.text);
        } else if on {
            ui.d.glyph(Glyph::Speaker3, mid(r.x + 4.0, 34.0, 16.0), t.accent);
        } else {
            ui.d.text(&(n + 1).to_string(), BODY, Rect::new(r.x + 4.0, r.y, 34.0, r.h), Align::Center, dim);
        }
        let side = r.h - if self.c.compact { 10.0 } else { 14.0 };
        self.cover(ui, &s.cover, Rect::new(r.x + 44.0, r.y + (r.h - side) * 0.5, side, side));
        let x = r.x + 44.0 + side + 12.0;
        let end = r.right() - 58.0 - 34.0;
        // The album has a column of its own when there is room for it.
        let column = r.w > 620.0 && !s.album.name.is_empty();
        let split = if column { x + (end - x) * 0.58 } else { end };
        let ink = if on { t.accent.mix(t.text, 0.25) } else { t.text };
        let (first, second) = if self.c.compact { (r.y + 4.0, r.y + 20.0) } else { (r.y + 9.0, r.y + 28.0) };
        ui.d.text(&s.name, BODY_MEDIUM, Rect::new(x, first, split - x - 12.0, 18.0), Align::Left, ink);
        let mut at = x;
        if s.explicit {
            let e = Rect::new(x, second + 3.0, 13.0, 13.0);
            ui.d.fill(e, 3.0, dim.fade(0.45));
            ui.d.text("E", CAPTION_BOLD, e, Align::Center, t.text);
            at += 19.0;
        }
        self.names(ui, nid ^ 1, &s.artists, CAPTION_12, Rect::new(at, second, split - at - 12.0, 18.0), dim);
        if column {
            let to = (says::kind(&s.album.uri) == "album").then(|| Tune::Go(Place::Open(s.album.uri.clone())));
            self.link(ui, nid ^ 2, &s.album.name, BODY, Rect::new(split, r.y + (r.h - 18.0) * 0.5, end - split - 10.0, 18.0), dim, to);
        }
        self.heart(ui, mid(end, 34.0, 28.0), &s.uri, over);
        if over {
            let label = ui.tr(S::MusicMore);
            ui.icon_button(nid ^ 4, mid(r.right() - 48.0, 34.0, 28.0), Glyph::Dots, 16.0, label, act(Tune::SongMenu(from, n)));
        } else {
            let time = says::clock(s.ms as f64);
            ui.d.text(&time, BODY, Rect::new(r.right() - 58.0, r.y, 46.0, r.h), Align::Right, dim);
        }
        ui.focus_ring(nid, r, 10.0);
    }

    /// Only what is in sight is worth anything: a list may have thousands. Returns where it ends.
    fn rows(&self, ui: &mut Ui, page: Rect, y: f32, from: From, songs: &[Song]) -> f32 {
        let (h, clip) = (self.row_height(), ui.d.clip.unwrap_or(page));
        let first = ((clip.y - y) / h).floor().max(0.0) as usize;
        let last = (((clip.bottom() - y) / h).ceil().max(0.0) as usize).min(songs.len());
        for (n, s) in songs.iter().enumerate().take(last).skip(first) {
            self.row(ui, Rect::new(page.x - 8.0, y + n as f32 * h, page.w + 16.0, h - 2.0), from, n, s);
        }
        y + songs.len() as f32 * h
    }

    /// Where songs will be.
    fn ghosts(&self, ui: &mut Ui, page: Rect, y: f32, n: usize) -> f32 {
        let (h, c) = (self.row_height(), ui.t.text);
        for i in 0..n {
            let (y, k) = (y + i as f32 * h, 1.0 - i as f32 / n as f32);
            ui.d.fill(Rect::new(page.x + 36.0, y + 7.0, h - 16.0, h - 16.0), SMALL_CORNER, c.alpha(0.09 * k));
            ui.d.fill(Rect::new(page.x + 36.0 + h, y + 12.0, page.w * 0.28, 9.0), 4.5, c.alpha(0.09 * k));
            ui.d.fill(Rect::new(page.x + 36.0 + h, y + 29.0, page.w * 0.16, 7.0), 3.5, c.alpha(0.06 * k));
        }
        y + n as f32 * h
    }

    /// How many covers fit side by side, and how wide each then is.
    fn columns(&self, w: f32) -> (usize, f32) {
        const BETWEEN: f32 = 18.0;
        let n = (((w + BETWEEN) / (self.c.covers + BETWEEN)).floor() as usize).max(2);
        (n, (w - BETWEEN * (n - 1) as f32) / n as f32)
    }

    fn card(&self, ui: &mut Ui, r: Rect, c: &Card) {
        let t = ui.t;
        let nid = id(("card", &c.uri, r.y as i32));
        let touch = ui.node(Node {
            id: nid,
            rect: r,
            role: Role::Button,
            label: format!("{}, {}", c.name, c.by),
            action: Some(act(Tune::Go(Place::Open(c.uri.clone())))),
            alt: Some(act(Tune::CardMenu(c.uri.clone()))),
            checked: None,
            range: None,
        });
        if touch.hover > 0.0 {
            ui.d.fill(r.inset(-8.0), 14.0, t.text.alpha(0.07 * touch.hover));
        }
        self.cover(ui, &c.cover, Rect::new(r.x, r.y, r.w, r.w));
        let over = ui.hovered(r) && ui.d.clip.is_none_or(|c| ui.hovered(c));
        let end = if over { 40.0 } else { 0.0 };
        ui.d.text(&c.name, STRONG, Rect::new(r.x, r.y + r.w + 9.0, r.w - end, 18.0), Align::Left, t.text);
        let by = if c.by.is_empty() { ui.tr(kind_name(&c.uri)) } else { &c.by };
        ui.d.text(by, CAPTION_12, Rect::new(r.x, r.y + r.w + 27.0, r.w - end, 17.0), Align::Left, t.text_dim);
        if over {
            let b = Rect::new(r.right() - 33.0, r.y + r.w + 10.0, 32.0, 32.0);
            self.loud(ui, b, Glyph::Play, S::MusicPlay, Tune::All(c.uri.clone(), false));
        }
        ui.focus_ring(nid, r, CORNER);
    }

    /// All of these, or as many as one row holds.
    fn cards<'c>(&self, ui: &mut Ui, page: Rect, y: f32, all: impl Iterator<Item = &'c Card>, one_row: bool) -> f32 {
        let (n, w) = self.columns(page.w);
        let h = w + 64.0;
        let clip = ui.d.clip.unwrap_or(page);
        let mut count = 0;
        for (i, c) in all.enumerate().take(if one_row { n } else { usize::MAX }) {
            count = i + 1;
            let r = Rect::new(page.x + (i % n) as f32 * (w + 18.0), y + (i / n) as f32 * h, w, w + 46.0);
            if r.bottom() > clip.y - 20.0 && r.y < clip.bottom() + 20.0 {
                self.card(ui, r, c);
            }
        }
        y + count.div_ceil(n) as f32 * h
    }

    /// The name of what comes, and where there is more of it.
    fn shelf(&self, ui: &mut Ui, page: Rect, y: f32, name: S, more: Option<Place>) -> f32 {
        let text = ui.tr(name);
        ui.label(id(("shelf", name as usize)), Rect::new(page.x, y, page.w * 0.6, 26.0), text.into());
        ui.d.text(text, HEAD, Rect::new(page.x, y, page.w - 90.0, 26.0), Align::Left, ui.t.text);
        if let Some(p) = more {
            let all = ui.tr(S::MusicSeeAll);
            let w = ui.d.measure(all, BODY_MEDIUM, 200.0);
            let r = Rect::new(page.right() - w, y + 3.0, w + 1.0, 20.0);
            self.link(ui, id(("more", name as usize)), all, BODY_MEDIUM, r, ui.t.text_dim, Some(Tune::Go(p)));
        }
        y + 38.0
    }

    // -- pages

    fn home(&self, ui: &mut Ui, page: Rect) -> f32 {
        let hello = ui.tr(if (5..18).contains(&self.hour) { S::MusicMorning } else { S::MusicEvening });
        let name = if let Account::In(n) = &self.m.account { n.split(' ').next().unwrap_or_default() } else { "" };
        let hello = if name.is_empty() { hello.to_owned() } else { format!("{hello}, {name}") };
        ui.label(id("hello"), Rect::new(page.x, page.y, page.w, 40.0), hello.clone());
        ui.d.text(&hello, TextStyle::new(28.0, Weight::Semibold), Rect::new(page.x, page.y, page.w, 40.0), Align::Left, ui.t.text);
        let mut y = page.y + 56.0;
        for row in &self.c.rows {
            let kept = |k: Keep| self.m.library.iter().filter(move |c| k.holds(c));
            y = match row {
                Row::Recent => self.tiles(ui, page, y, From::Recent, S::MusicRecent, Own::Recent),
                Row::Songs => self.tiles(ui, page, y, From::Top, S::MusicTop, Own::TopSongs),
                Row::Playlists => self.shelf_of(ui, page, y, Keep::Playlists, kept(Keep::Playlists)),
                Row::Albums => self.shelf_of(ui, page, y, Keep::Albums, kept(Keep::Albums)),
                Row::Artists if self.m.artists.is_empty() => self.shelf_of(ui, page, y, Keep::Artists, kept(Keep::Artists)),
                Row::Artists => self.shelf_of(ui, page, y, Keep::Artists, self.m.artists.iter()),
            };
        }
        y
    }

    fn shelf_of<'c>(&self, ui: &mut Ui, page: Rect, y: f32, k: Keep, all: impl Iterator<Item = &'c Card>) -> f32 {
        let mut all = all.peekable();
        if all.peek().is_none() {
            return y;
        }
        let y = self.shelf(ui, page, y, k.name(), Some(Place::Kept(k)));
        self.cards(ui, page, y, all, true) + 10.0
    }

    /// Songs one goes back to, as large as a hand.
    fn tiles(&self, ui: &mut Ui, page: Rect, y: f32, from: From, name: S, own: Own) -> f32 {
        const H: f32 = 62.0;
        let songs = self.m.songs(from);
        if songs.is_empty() {
            return y;
        }
        let y = self.shelf(ui, page, y, name, Some(Place::Own(own)));
        let n = ((page.w / 250.0).floor() as usize).clamp(1, 4);
        let w = (page.w - 10.0 * (n - 1) as f32) / n as f32;
        let t = ui.t;
        let count = songs.len().min(n * 2);
        for (i, s) in songs.iter().enumerate().take(count) {
            let r = Rect::new(page.x + (i % n) as f32 * (w + 10.0), y + (i / n) as f32 * (H + 10.0), w, H);
            let on = self.m.now.song.as_ref().is_some_and(|p| p.uri == s.uri);
            let nid = id(("tile", from, i));
            let touch = ui.node(Node {
                id: nid,
                rect: r,
                role: Role::Button,
                label: format!("{}, {}", s.name, s.by()),
                action: Some(act(Tune::Song(from, i))),
                alt: Some(act(Tune::SongMenu(from, i))),
                checked: on.then_some(true),
                range: None,
            });
            ui.d.fill(r, 12.0, if on { t.accent.alpha(0.20) } else { t.text.alpha(0.07) });
            ui.d.stroke(r, 12.0, 1.0, t.text.alpha(0.06));
            ui.wash(r, 12.0, touch, t.text);
            self.cover(ui, &s.cover, Rect::new(r.x + 7.0, r.y + 7.0, H - 14.0, H - 14.0));
            let room = w - H - 14.0 - if on { 24.0 } else { 0.0 };
            ui.d.text(&s.name, BODY_MEDIUM, Rect::new(r.x + H + 5.0, r.y + 13.0, room, 18.0), Align::Left, t.text);
            ui.d.text(&s.by(), CAPTION_12, Rect::new(r.x + H + 5.0, r.y + 31.0, room, 17.0), Align::Left, t.text_dim);
            if on {
                ui.d.glyph(Glyph::Speaker3, Rect::new(r.right() - 28.0, r.y + 23.0, 16.0, 16.0), t.accent);
            }
            ui.focus_ring(nid, r, 12.0);
        }
        y + count.div_ceil(n) as f32 * (H + 10.0) + 18.0
    }

    fn kept(&self, ui: &mut Ui, page: Rect, k: Keep) -> f32 {
        let y = self.title(ui, page, k.name());
        self.cards(ui, page, y, self.m.library.iter().filter(|c| k.holds(c)), false)
    }

    fn title(&self, ui: &mut Ui, page: Rect, s: S) -> f32 {
        let s = ui.tr(s);
        ui.label(id("title"), Rect::new(page.x, page.y, page.w, 40.0), s.into());
        ui.d.text(s, TextStyle::new(28.0, Weight::Semibold), Rect::new(page.x, page.y, page.w, 40.0), Align::Left, ui.t.text);
        page.y + 56.0
    }

    /// A line in the middle of nothing.
    fn quiet(&self, ui: &mut Ui, page: Rect, y: f32, s: S) -> f32 {
        let s = ui.tr(s);
        ui.label(id("quiet"), Rect::new(page.x, y + 30.0, page.w, 24.0), s.into());
        ui.d.text(s, BODY, Rect::new(page.x, y + 30.0, page.w, 24.0), Align::Center, ui.t.text_dim);
        y + 80.0
    }

    fn search(&self, ui: &mut Ui, page: Rect) -> f32 {
        let Some((words, f)) = self.m.found.as_ref().filter(|_| !self.m.words.trim().is_empty()) else {
            return self.quiet(ui, page, page.y, S::MusicWhat);
        };
        let mut y = page.y;
        if f == &Found::default() {
            return self.quiet(ui, page, y, if words.is_empty() { S::MusicWhat } else { S::MusicNotFound });
        }
        if !f.songs.is_empty() {
            y = self.shelf(ui, page, y, S::MusicSongs, None);
            y = self.rows(ui, page, y, From::Found, &f.songs) + 18.0;
        }
        for (name, all) in [(S::MusicArtists, &f.artists), (S::MusicAlbums, &f.albums), (S::MusicPlaylists, &f.playlists)] {
            if !all.is_empty() {
                y = self.shelf(ui, page, y, name, None);
                y = self.cards(ui, page, y, all.iter(), true) + 10.0;
            }
        }
        y
    }

    fn queue(&self, ui: &mut Ui, page: Rect) -> f32 {
        let y = self.title(ui, page, S::MusicQueue);
        if self.m.now.next.is_empty() {
            return self.quiet(ui, page, y, S::MusicEmpty);
        }
        self.rows(ui, page, y, From::Next, &self.m.now.next)
    }

    fn listing(&self, ui: &mut Ui, page: Rect) -> f32 {
        let t = ui.t;
        let none = Listing::default();
        let l = self.m.lists.get(&self.m.place).unwrap_or(&none);
        let (mut key, mut name, mut by, mut kind) = (String::new(), String::new(), String::new(), S::MusicSongs);
        match (&self.m.place, &l.card) {
            (Place::Own(o), _) => name = ui.tr(own_name(*o)).into(),
            (_, Some(c)) => (key, name, by, kind) = (c.uri.clone(), c.name.clone(), c.by.clone(), kind_name(&c.uri)),
            (Place::Open(u), _) => kind = kind_name(u),
            _ => {}
        }
        let artist = kind == S::MusicKindArtist;
        let side = if page.w < 560.0 { 104.0 } else { 172.0 };
        let r = Rect::new(page.x, page.y + 4.0, side, side);
        match &l.card {
            Some(c) => self.cover(ui, &c.cover, r),
            None if matches!(self.m.place, Place::Own(_)) => {
                let g = [Glyph::Hearted, Glyph::History, Glyph::Starred][own_index(&self.m.place)];
                ui.d.gradient(r, CORNER, t.accent.mix(Color::WHITE, 0.18), t.accent.mix(Color::BLACK, 0.25));
                ui.d.glyph(g, r.inset(side * 0.3), t.on_accent);
            }
            None => ui.d.fill(r, CORNER, t.text.alpha(0.08)),
        }
        let (x, w) = (r.right() + 24.0, page.right() - r.right() - 24.0);
        let small = side < 150.0;
        let top = r.y + if small { 0.0 } else { 18.0 };
        ui.label(id("title"), Rect::new(x, top, w, 60.0), format!("{name}, {by}"));
        ui.d.text(ui.tr(kind), CAPTION_BOLD, Rect::new(x, top, w, 16.0), Align::Left, t.text_dim);
        ui.d.text(&name, if small { TITLE } else { DISPLAY }, Rect::new(x, top + 16.0, w, 44.0), Align::Left, t.text);
        let count = if l.total > 0 && !artist { ui.tr(S::MusicCount).replace("{}", &l.total.to_string()) } else { String::new() };
        let line = [by.as_str(), &count].into_iter().filter(|v| !v.is_empty()).collect::<Vec<_>>().join("  ·  ");
        ui.d.text(&line, BODY, Rect::new(x, top + 62.0, w, 20.0), Align::Left, t.text_dim);
        let y = r.bottom() - 40.0 + if small { 48.0 } else { 0.0 };
        let mut at = if small { page.x } else { x };
        if !l.songs.is_empty() {
            let mix = self.m.now.shuffle;
            self.loud(ui, Rect::new(at, y, 42.0, 42.0), Glyph::Play, S::MusicPlay, Tune::All(key.clone(), mix));
            self.round(ui, Rect::new(at + 54.0, y + 3.0, 36.0, 36.0), Glyph::Shuffle, 20.0, mix, S::MusicShuffle, Tune::Shuffle);
            at += 94.0;
        }
        if let Some(c) = &l.card {
            if !c.mine {
                let on = self.m.library.iter().any(|k| k.uri == c.uri);
                let g = if on { Glyph::Hearted } else { Glyph::Heart };
                self.round(ui, Rect::new(at, y + 3.0, 36.0, 36.0), g, 20.0, on, S::MusicKeep, Tune::Like(c.uri.clone()));
                at += 40.0;
            }
            self.round(ui, Rect::new(at, y + 3.0, 36.0, 36.0), Glyph::Out, 18.0, false, S::MusicOpenSpotify, Tune::Link(c.uri.clone()));
        }
        let mut y = y + 60.0;
        if l.songs.is_empty() {
            y = if !l.known {
                self.ghosts(ui, page, y, 7)
            } else if artist {
                y
            } else {
                self.quiet(ui, page, y, S::MusicEmpty)
            };
        } else {
            y = self.rows(ui, page, y, From::Page, &l.songs);
            if l.read < l.total {
                y = self.ghosts(ui, page, y, 3);
            }
        }
        if !l.albums.is_empty() {
            y = self.shelf(ui, page, y + 14.0, S::MusicAlbums, None);
            y = self.cards(ui, page, y, l.albums.iter(), false);
        }
        y
    }

    /// What plays, and nothing else.
    fn stage(&self, ui: &mut Ui, page: Rect, body: Rect) -> f32 {
        let t = ui.t;
        let Some(s) = &self.m.now.song else {
            return self.quiet(ui, page, page.y + body.h * 0.3, S::MusicNobody);
        };
        let beside = page.w > 700.0;
        let side = if beside { (body.h - 40.0).min(page.w * 0.5) } else { (body.h - 130.0).min(page.w) }.clamp(120.0, 640.0);
        let y = page.y + ((body.h - 12.0 - side - if beside { 0.0 } else { 90.0 }) * 0.5).max(4.0);
        let r = Rect::new(if beside { page.x } else { page.x + (page.w - side) * 0.5 }, y, side, side);
        ui.d.shadow(r, None, CORNER, 34.0, 14.0, 0.0, Color::BLACK.alpha(0.38));
        self.sleeve(ui, s, r);
        let to = |u: &str| (says::kind(u) == "album").then(|| Tune::Go(Place::Open(u.into())));
        if !beside {
            self.rising(ui, 14.0, |ui| {
                ui.d.text(&s.name, TITLE, Rect::new(page.x, r.bottom() + 16.0, page.w, 30.0), Align::Center, t.text);
                ui.d.text(&s.by(), BODY, Rect::new(page.x, r.bottom() + 46.0, page.w, 20.0), Align::Center, t.text_dim);
            });
            return r.bottom() + 80.0;
        }
        let (x, w) = (r.right() + 40.0, page.right() - r.right() - 40.0);
        // The name is as large as it can be.
        let big = [40.0, 32.0, 26.0].into_iter().map(|v| TextStyle::new(v, Weight::Semibold));
        let style = big.clone().find(|b| ui.d.measure(&s.name, *b, 4000.0) <= w).unwrap_or(TextStyle::new(26.0, Weight::Semibold));
        let rows = (((side - 190.0) / self.row_height()).floor().max(0.0) as usize).min(self.m.now.next.len()).min(5);
        let mut y = r.y + ((side - 130.0 - if rows > 0 { 44.0 + rows as f32 * self.row_height() } else { 0.0 }) * 0.5).max(0.0);
        ui.label(id("stage"), Rect::new(x, y, w, 80.0), format!("{}, {}", s.name, s.by()));
        self.rising(ui, 18.0, |ui| {
            y += ui.d.paragraph(&s.name, style, x, y, w, t.text) + 8.0;
            self.names(ui, id("stage-by"), &s.artists, HEAD, Rect::new(x, y, w, 24.0), t.text_dim.mix(t.text, 0.4));
            self.link(ui, id("stage-album"), &s.album.name, BODY, Rect::new(x, y + 28.0, w, 20.0), t.text_dim, to(&s.album.uri));
        });
        y += 62.0;
        if rows > 0 {
            y = self.shelf(ui, Rect::new(x, 0.0, w, 0.0), y + 8.0, S::MusicQueue, Some(Place::Queue));
            self.rows(ui, Rect::new(x, 0.0, w, 0.0), y, From::Next, &self.m.now.next[..rows]);
        }
        r.bottom()
    }

    // -- around the page

    fn head(&self, ui: &mut Ui, r: Rect, width: f32) {
        let t = ui.t;
        let ink = if self.front { t.text } else { t.text_dim };
        let right = frame::buttons(ui, width, self.zoomed, ink);
        if !self.m.open() {
            let name = ui.tr(S::OwnMusic);
            ui.d.glyph(Glyph::Music, Rect::new(20.0, 16.0, 16.0, 16.0), t.accent.mix(ink, 0.35));
            ui.d.text(name, BODY_MEDIUM, Rect::new(43.0, 7.0, 300.0, 34.0), Align::Left, ink);
            return;
        }
        let mut x = r.x + 12.0;
        if width >= TIGHT {
            let label = ui.tr(S::MusicFold);
            ui.icon_button(id("music-fold"), Rect::new(x, 9.0, 30.0, 30.0), Glyph::Sidebar, 17.0, label, act(Tune::Fold));
            x += 36.0;
        }
        for (g, s, by, some) in
            [(Glyph::Left, S::GoBack, -1, !self.m.back.is_empty()), (Glyph::Right, S::GoForward, 1, !self.m.forward.is_empty())]
        {
            let b = Rect::new(x, 9.0, 30.0, 30.0);
            x += 32.0;
            if some {
                let label = ui.tr(s);
                ui.icon_button(id(("travel", by)), b, g, 15.0, label, act(Tune::Travel(by)));
            } else {
                ui.d.glyph(g, b.inset(7.5), t.text.alpha(0.25));
            }
        }
        let look = Rect::new(right - 36.0, 9.0, 30.0, 30.0);
        self.round(ui, look, Glyph::Palette, 18.0, self.m.place == Place::Look, S::Appearance, Tune::Go(Place::Look));
        let field = Rect::new(x + 8.0, 7.0, (look.x - x - 60.0).clamp(60.0, 340.0), 34.0);
        self.field(ui, field, Writing::Search, &self.m.words, S::MusicWhat, Some(Glyph::Search));
    }

    /// Somewhere to write.
    fn field(&self, ui: &mut Ui, r: Rect, what: Writing, text: &str, hint: S, g: Option<Glyph>) {
        let t = ui.t;
        let (nid, label) = (id(("field", what as usize)), ui.tr(hint));
        let own = self.m.writing.as_ref().filter(|w| w.0 == what);
        let touch = ui.node(Node {
            id: nid,
            rect: r,
            role: Role::Field,
            label: label.into(),
            action: Some(act(Tune::Write(what))),
            alt: None,
            checked: None,
            range: None,
        });
        let radius = r.h * 0.5;
        ui.d.fill(r, radius, t.text.alpha(if own.is_some() { 0.13 } else { 0.08 }));
        ui.d.stroke(r, radius, 1.0, if own.is_some() { t.accent.alpha(0.7) } else { t.text.alpha(0.08) });
        ui.wash(r, radius, touch, t.text);
        let lead = if g.is_some() { 36.0 } else { 16.0 };
        if let Some(g) = g {
            ui.d.glyph(g, Rect::new(r.x + 12.0, r.y + (r.h - 16.0) * 0.5, 16.0, 16.0), t.text_dim);
        }
        let inside = Rect::new(r.x + lead, r.y, r.w - lead - 14.0, r.h);
        // A key is nobody's business, not even of who looks over a shoulder.
        let hide = |v: &str| if what == Writing::Key { "•".repeat(v.chars().count()) } else { v.to_owned() };
        match own {
            Some((_, f)) => {
                let shown =
                    Field { text: hide(&f.text), caret: hide(&f.text[..f.caret]).len(), mark: f.mark.map(|m| hide(&f.text[..m]).len()) };
                ui.writing(&shown, BODY, inside, t.text);
                if f.text.is_empty() {
                    ui.d.text(
                        label,
                        BODY,
                        Rect::new(inside.x + 4.0, inside.y, inside.w - 4.0, inside.h),
                        Align::Left,
                        t.text_dim.fade(0.7),
                    );
                }
            }
            None if text.is_empty() => drop(ui.d.text(label, BODY, inside, Align::Left, t.text_dim)),
            None => drop(ui.d.text(&hide(text), BODY, inside, Align::Left, t.text)),
        }
        ui.focus_ring(nid, r, radius);
    }

    /// The library. Returns how high its list is.
    fn side(&self, ui: &mut Ui, r: Rect, slim: bool) -> f32 {
        let t = ui.t;
        let inner = r.inset_xy(8.0, 0.0);
        let mut y = r.y + 10.0;
        let first = [
            (Glyph::House, S::MusicHome, Place::Home),
            (Glyph::Heart, S::MusicLiked, Place::Own(Own::Liked)),
            (Glyph::History, S::MusicRecent, Place::Own(Own::Recent)),
        ];
        for (g, s, p) in first {
            let (nid, name, b) = (id(("nav", s as usize)), ui.tr(s), Rect::new(inner.x, y, inner.w, 36.0));
            y += 38.0;
            let on = self.m.place == p;
            let touch = ui.node(Node {
                id: nid,
                rect: b,
                role: Role::Choice,
                label: name.into(),
                action: Some(act(Tune::Go(p))),
                alt: None,
                checked: Some(on),
                range: None,
            });
            if on {
                ui.d.fill(b, 11.0, t.accent.alpha(0.20));
            }
            ui.wash(b, 11.0, touch, t.text);
            let ink = if on { t.text } else { t.text_dim.mix(t.text, touch.hover) };
            let gx = if slim { b.x + (b.w - 18.0) * 0.5 } else { b.x + 11.0 };
            ui.d.glyph(g, Rect::new(gx, b.y + 9.0, 18.0, 18.0), if on { t.accent } else { ink });
            if !slim {
                ui.d.text(name, BODY_MEDIUM, Rect::new(b.x + 41.0, b.y, b.w - 48.0, b.h), Align::Left, ink);
            }
            ui.focus_ring(nid, b, 11.0);
        }
        y += 8.0;
        ui.d.hairline(Rect::new(inner.x + 6.0, y, inner.w - 12.0, 0.0), t.hairline);
        y += 9.0;
        if !slim {
            let options = Keep::ALL.map(|k| (ui.tr(k.name()), k == self.m.keep, act(Tune::Keep(k))));
            ui.segmented("music-keep", Rect::new(inner.x, y, inner.w, 28.0), &options, &mut self.m.thumbs.borrow_mut());
            y += 36.0;
        }
        let foot = if slim { 8.0 } else { 36.0 };
        let list = Rect::new(r.x, y, r.w, (r.bottom() - foot - y).max(0.0));
        ui.d.clip = Some(list);
        let h = if slim { 54.0 } else { 52.0 };
        let mut at = y - self.m.side_scroll.value.round();
        let start = at;
        if self.m.keep == Keep::Playlists {
            let (nid, name, b) = (id("new-list"), ui.tr(S::MusicNew), Rect::new(inner.x, at, inner.w, h - 8.0));
            let touch = ui.button(nid, b, name, act(Tune::NewList(None)));
            ui.wash(b, 11.0, touch, t.text);
            let box_ = Rect::new(if slim { b.x + (b.w - 36.0) * 0.5 } else { b.x + 6.0 }, b.y + 4.0, 36.0, 36.0);
            ui.d.fill(box_, SMALL_CORNER, t.text.alpha(0.08));
            ui.d.glyph(Glyph::Plus, box_.inset(10.0), t.text_dim);
            if !slim {
                ui.d.text(name, BODY, Rect::new(b.x + 52.0, b.y, b.w - 58.0, b.h), Align::Left, t.text_dim.mix(t.text, touch.hover));
            }
            ui.focus_ring(nid, b, 11.0);
            at += h - 4.0;
        }
        self.m.rows.set((at, h - 2.0));
        let carry = self.m.carry.as_ref().filter(|c| c.on);
        // What is in the hand lies above the others: it comes last.
        let mut held = None;
        let mut kept = self.m.library.iter().filter(|c| self.m.keep.holds(c));
        loop {
            let (c, b) = match kept.next() {
                Some(c) => {
                    let b = Rect::new(inner.x, at, inner.w, h - 4.0);
                    at += h - 2.0;
                    match carry.filter(|k| k.uri == c.uri) {
                        Some(k) => {
                            held = Some((c, Rect { y: k.y - k.grab, ..b }));
                            continue;
                        }
                        None => (c, b),
                    }
                }
                None => match held.take() {
                    Some((c, b)) => {
                        ui.d.fill(b, 11.0, t.accent.alpha(0.35));
                        (c, b)
                    }
                    None => break,
                },
            };
            if b.bottom() < list.y || b.y > list.bottom() {
                continue;
            }
            let on = self.m.place == Place::Open(c.uri.clone());
            let sounds = self.m.now.context.uri == c.uri;
            let nid = id(("kept", &c.uri));
            let touch = ui.node(Node {
                id: nid,
                rect: b,
                role: Role::Choice,
                label: c.name.clone(),
                action: Some(act(Tune::Go(Place::Open(c.uri.clone())))),
                alt: Some(act(Tune::CardMenu(c.uri.clone()))),
                checked: Some(on),
                range: None,
            });
            if on {
                ui.d.fill(b, 11.0, t.text.alpha(0.10));
            }
            ui.wash(b, 11.0, touch, t.text);
            let side = b.h - 12.0;
            self.cover(ui, &c.cover, Rect::new(if slim { b.x + (b.w - side) * 0.5 } else { b.x + 6.0 }, b.y + 6.0, side, side));
            if !slim {
                let room = b.w - side - 26.0 - if sounds { 20.0 } else { 0.0 };
                let ink = if sounds { t.accent.mix(t.text, 0.25) } else { t.text };
                let two = !c.by.is_empty();
                ui.d.text(
                    &c.name,
                    BODY_MEDIUM,
                    Rect::new(b.x + side + 16.0, b.y + if two { 6.0 } else { 0.0 }, room, if two { 18.0 } else { b.h }),
                    Align::Left,
                    ink,
                );
                ui.d.text(&c.by, CAPTION, Rect::new(b.x + side + 16.0, b.y + 24.0, room, 16.0), Align::Left, t.text_dim);
                if sounds {
                    ui.d.glyph(Glyph::Speaker3, Rect::new(b.right() - 24.0, b.y + 16.0, 15.0, 15.0), t.accent);
                }
            }
            ui.focus_ring(nid, b, 11.0);
        }
        ui.d.clip = None;
        if !slim {
            // Whoever shows what Spotify knows has to say so, and to lead there.
            let s = ui.tr(S::MusicFrom);
            let y = r.bottom() - 28.0;
            self.link(
                ui,
                id("from"),
                s,
                CAPTION,
                Rect::new(inner.x + 8.0, y, inner.w - 16.0, 18.0),
                t.text_dim,
                Some(Tune::Link(String::new())),
            );
        }
        at - start
    }

    /// Between the library and the page: it can be carried.
    fn edge(&self, ui: &mut Ui, r: Rect, width: f32) {
        let (nid, label) = (side_edge(), ui.tr(S::MusicEdge));
        let grip = Rect::new(r.right() - 1.0, r.y + 40.0, GAP + 2.0, r.h - 80.0);
        let touch = ui.node(Node {
            id: nid,
            rect: grip,
            role: Role::Slider,
            label: label.into(),
            action: None,
            alt: None,
            checked: None,
            range: Some((Range { value: r.right(), min: 0.0, max: width }, |v| act(Tune::Side(v)))),
        });
        let seen = touch.hover.max(if touch.press { 1.0 } else { 0.0 });
        if seen > 0.01 {
            let (x, y) = grip.center();
            let c = if touch.press { ui.t.accent } else { ui.t.text.alpha(0.45) };
            ui.d.fill(Rect::new(x - 1.5, y - 24.0, 3.0, 48.0), 1.5, c.fade(seen));
        }
        ui.focus_ring(nid, grip, 5.0);
    }

    fn deck(&self, ui: &mut Ui, r: Rect) {
        let t = ui.t;
        let n = &self.m.now;
        let small = r.h < DECK;
        let side = r.h - if small { 18.0 } else { 22.0 };
        let pad = (r.h - side) * 0.5;
        let cover = Rect::new(r.x + pad, r.y + pad, side, side);
        let left = if small { r.w - 190.0 } else { r.w * 0.31 };
        let x = cover.right() + 13.0;
        match &n.song {
            Some(s) => {
                self.sleeve(ui, s, cover);
                let (nid, name) = (id("to-stage"), ui.tr(S::MusicStage));
                ui.button(nid, cover, name, act(Tune::Go(Place::Stage)));
                ui.focus_ring(nid, cover, SMALL_CORNER);
                let room = (r.x + left - x - 34.0).max(20.0);
                let w = ui.d.measure(&s.name, STRONG, room).min(room);
                let to = (says::kind(&s.album.uri) == "album").then(|| Tune::Go(Place::Open(s.album.uri.clone())));
                let far = !n.here && !n.device.is_empty() && !small;
                let top = r.y + r.h * 0.5 - if far { 27.0 } else { 19.0 };
                let k = self.m.turn.value.clamp(0.0, 1.0);
                if let Some(last) = self.m.last.as_ref().filter(|_| k < 1.0) {
                    // The old name leaves upwards as the new one comes from below.
                    let (opacity, offset) = (ui.d.opacity, ui.d.offset);
                    (ui.d.opacity, ui.d.offset.1) = (opacity * (1.0 - smooth(k / 0.6)), offset.1 - 14.0 * k);
                    ui.d.text(&last.name, STRONG, Rect::new(x, top, room, 19.0), Align::Left, t.text);
                    ui.d.text(&last.by(), CAPTION_12, Rect::new(x, top + 19.0, room, 18.0), Align::Left, t.text_dim);
                    (ui.d.opacity, ui.d.offset) = (opacity, offset);
                }
                let end = self.rising(ui, 14.0, |ui| {
                    self.link(ui, id("deck-song"), &s.name, STRONG, Rect::new(x, top, room, 19.0), t.text, to);
                    self.names(ui, id("deck-by"), &s.artists, CAPTION_12, Rect::new(x, top + 19.0, room, 18.0), t.text_dim)
                });
                if far {
                    let on = ui.tr(S::MusicOn).replace("{}", &n.device);
                    ui.d.text(&on, CAPTION, Rect::new(x, top + 37.0, room, 17.0), Align::Left, t.accent);
                }
                if room > 60.0 {
                    // It glides from the end of one name to the end of the other.
                    let hx = match self.m.last.as_ref().filter(|_| k < 1.0) {
                        Some(l) => {
                            let was = ui.d.measure(&l.name, STRONG, room).max(ui.d.measure(&l.by(), CAPTION_12, room)).min(room);
                            let to = (x + w).max(end);
                            x + was + (to - x - was) * smooth(k)
                        }
                        None => (x + w).max(end),
                    } + 4.0;
                    self.heart(ui, Rect::new(hx.min(r.x + left - 32.0), r.y + r.h * 0.5 - 14.0, 28.0, 28.0), &s.uri, true);
                }
            }
            None => {
                ui.d.fill(cover, SMALL_CORNER, t.text.alpha(0.08));
                ui.d.glyph(Glyph::Music, cover.inset(side * 0.3), t.text_dim);
                let s = ui.tr(S::MusicNobody);
                ui.d.text(s, BODY, Rect::new(x, r.y, (r.x + left - x).max(0.0), r.h), Align::Left, t.text_dim);
            }
        }
        let (g, on) = (if n.status.on() { Glyph::Pause } else { Glyph::Play }, S::PlayPause);
        if small {
            let (cy, end) = (r.y + r.h * 0.5, r.right() - 14.0);
            self.round(ui, Rect::new(end - 156.0, cy - 17.0, 34.0, 34.0), Glyph::SkipBack, 18.0, false, S::Previous, Tune::Previous);
            self.loud(ui, Rect::new(end - 118.0, cy - 19.0, 38.0, 38.0), g, on, Tune::Toggle);
            self.round(ui, Rect::new(end - 76.0, cy - 17.0, 34.0, 34.0), Glyph::SkipNext, 18.0, false, S::Next, Tune::Next);
            self.round(ui, Rect::new(end - 38.0, cy - 17.0, 34.0, 34.0), Glyph::Dots, 18.0, false, S::MusicMore, Tune::More);
            self.progress(ui, Rect::new(r.x + 22.0, r.bottom() - 9.0, r.w - 44.0, 10.0), false);
            return;
        }
        let w = (r.w * 0.38).min(480.0);
        let mid = Rect::new(r.x + (r.w - w) * 0.5, r.y, w, r.h);
        let (cx, cy) = (mid.center().0, r.y + 31.0);
        let b = |i: f32, s: f32| Rect::new(cx + i * 44.0 - s * 0.5, cy - s * 0.5, s, s);
        self.round(ui, b(-2.0, 32.0), Glyph::Shuffle, 18.0, n.shuffle, S::MusicShuffle, Tune::Shuffle);
        self.round(ui, b(-1.0, 34.0), Glyph::SkipBack, 19.0, false, S::Previous, Tune::Previous);
        self.loud(ui, b(0.0, 40.0), g, on, Tune::Toggle);
        self.round(ui, b(1.0, 34.0), Glyph::SkipNext, 19.0, false, S::Next, Tune::Next);
        let again = if n.again == Again::One { Glyph::RepeatOne } else { Glyph::Repeat };
        self.round(ui, b(2.0, 32.0), again, 18.0, n.again != Again::Off, S::MusicRepeat, Tune::Again);
        self.progress(ui, Rect::new(mid.x, r.bottom() - 27.0, mid.w, 16.0), true);

        let mut end = r.right() - 14.0;
        let cy = r.y + r.h * 0.5;
        // Shorter where there is less room, and left to the speaker alone where there is none.
        let volume = if r.w > 820.0 {
            92.0
        } else if r.w > 690.0 {
            56.0
        } else {
            0.0
        };
        if volume > 0.0 {
            let v = Range { value: n.volume as f32, min: 0.0, max: 100.0 };
            let label = ui.tr(S::Volume);
            self.line(ui, id("volume"), Rect::new(end - volume, cy - 9.0, volume, 18.0), label, v, |v| act(Tune::Volume(v)));
            end -= volume + 8.0;
        }
        let speaker = if n.volume == 0 {
            Glyph::Muted
        } else if n.volume < 50 {
            Glyph::Speaker1
        } else {
            Glyph::Speaker3
        };
        for (g, on, s, d) in [
            (speaker, false, S::Mute, Tune::Mute),
            (Glyph::Dots, self.m.sleep.is_some(), S::MusicMore, Tune::More),
            (Glyph::Screens, !n.here && n.song.is_some(), S::MusicDevices, Tune::Devices),
            (Glyph::Queue, self.m.place == Place::Queue, S::MusicQueue, Tune::Go(Place::Queue)),
        ] {
            self.round(ui, Rect::new(end - 32.0, cy - 16.0, 32.0, 32.0), g, 18.0, on, s, d);
            end -= 34.0;
        }
        if n.quality == "lossless" && end - 62.0 > mid.right() + 8.0 {
            let q = Rect::new(end - 62.0, cy - 9.0, 56.0, 18.0);
            ui.d.stroke(q, 5.0, 1.0, t.text_dim.fade(0.6));
            ui.d.text("Lossless", CAPTION, q, Align::Center, t.text_dim);
        }
    }

    /// How far the song is. `times`: with both ends in numbers.
    fn progress(&self, ui: &mut Ui, r: Rect, times: bool) {
        let all = self.m.now.song.as_ref().map_or(0, |s| s.ms) as f64;
        let at = self.m.ms(self.now);
        let mut line = r;
        if times {
            let c = ui.t.text_dim;
            ui.d.text(&says::clock(at), CAPTION, Rect::new(r.x, r.y, 40.0, r.h), Align::Left, c);
            ui.d.text(&says::clock(all), CAPTION, Rect::new(r.right() - 40.0, r.y, 40.0, r.h), Align::Right, c);
            line = r.inset_xy(44.0, 0.0);
        }
        let v = Range { value: at as f32, min: 0.0, max: (all as f32).max(1.0) };
        let label = ui.tr(S::MusicPosition);
        self.line(ui, id("progress"), line, label, v, |v| act(Tune::Seek(v)));
    }

    /// A thin slider, whose knob comes with the hand.
    fn line(&self, ui: &mut Ui, nid: u64, r: Rect, label: &str, v: Range, on: fn(f32) -> Action) {
        let touch = ui.node(Node {
            id: nid,
            rect: r,
            role: Role::Slider,
            label: label.into(),
            action: None,
            alt: None,
            checked: None,
            range: Some((v, on)),
        });
        let k = ((v.value - v.min) / (v.max - v.min)).clamp(0.0, 1.0);
        let h = 4.0 + 1.5 * touch.hover;
        let y = r.y + (r.h - h) * 0.5;
        ui.d.fill(Rect::new(r.x, y, r.w, h), h * 0.5, ui.t.text.alpha(0.16));
        if k > 0.0 {
            ui.d.fill(Rect::new(r.x, y, (r.w * k).max(h), h), h * 0.5, ui.t.accent);
        }
        if touch.hover > 0.02 {
            let s = 12.0 * touch.hover;
            let knob = Rect::new(r.x + r.w * k - s * 0.5, r.y + (r.h - s) * 0.5, s, s);
            ui.d.shadow(knob, None, s * 0.5, 3.0, 1.0, 0.0, Color::BLACK.alpha(0.3));
            ui.d.fill(knob, s * 0.5, Color::WHITE);
        }
        ui.focus_ring(nid, r, 5.0);
    }
}

const CAPTION_12: TextStyle = TextStyle::new(12.0, Weight::Regular);

/// A piece of glass on the glass: the same picture, bent once more.
pub(super) fn pane(ui: &mut Ui, r: Rect, radius: f32) {
    let t = ui.t;
    ui.d.shadow(r, None, radius, 16.0, 5.0, 0.0, Color::BLACK.alpha(if t.dark { 0.22 } else { 0.10 }));
    ui.d.fill(r, radius, t.text.alpha(if t.dark { 0.055 } else { 0.0 }));
    if !t.dark {
        ui.d.fill(r, radius, Color::WHITE.alpha(0.34));
    }
    if ui.picture > 0.0 && t.window.tint.a < 1.0 {
        // Only its edge bends: what is in the middle is already behind one glass, and the light has to stay.
        ui.d.glass(GlassSpec {
            rect: r,
            second: None,
            radius,
            reach: 0.0,
            optics: oedess_core::style::Optics { tint: t.window.tint.alpha(t.window.tint.a.max(0.45)), ..t.panel },
            picture: ui.picture,
            calm: 1.0,
            shadow: 0.0,
            opacity: 0.38,
        });
    }
    let shine = t.window.rim.min(1.2);
    ui.d.stroke(r, radius, 1.0, t.text.alpha(if t.high_contrast { 1.0 } else { 0.10 + 0.06 * shine }));
}

/// The same colour, as bright as what is written on it allows.
fn calm(c: Color, dark: bool) -> Color {
    let (to, most) = if dark { (Color::BLACK, 0.16) } else { (Color::WHITE, 0.55) };
    let far = |c: Color| if dark { c.luminance() > most } else { c.luminance() < most };
    (0..20).map(|i| c.mix(to, i as f32 * 0.05)).find(|c| !far(*c)).unwrap_or(to)
}

/// A colour of a cover, for what one clicks: as vivid as a control should be, and never lost on the glass.
pub fn accent_of(c: Color, dark: bool) -> Color {
    let grey = (c.r + c.g + c.b) / 3.0;
    let out = |v: f32| (grey + (v - grey) * 1.6).clamp(0.0, 1.0);
    let c = Color::rgba(out(c.r), out(c.g), out(c.b), 1.0);
    let to = if dark { Color::WHITE } else { Color::BLACK };
    let seen = |c: &Color| if dark { c.luminance() >= 0.28 } else { c.luminance() <= 0.22 };
    (0..20).map(|i| c.mix(to, i as f32 * 0.05)).find(seen).unwrap_or(to)
}

fn kind_name(uri: &str) -> S {
    match says::kind(uri) {
        "album" => S::MusicKindAlbum,
        "artist" => S::MusicKindArtist,
        _ => S::MusicKindPlaylist,
    }
}

fn own_name(o: Own) -> S {
    [S::MusicLiked, S::MusicRecent, S::MusicTop][o as usize]
}

fn own_index(p: &Place) -> usize {
    if let Place::Own(o) = p { *o as usize } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_has_its_place_whatever_the_size() {
        for side in [Side::Wide, Side::Slim, Side::Off] {
            for player in [Deck::Bottom, Deck::Top] {
                for (side_width, size) in [200.0, 244.0, 420.0]
                    .iter()
                    .flat_map(|w| [(360.0, 320.0), (600.0, 480.0), (1000.0, 700.0), (1180.0, 760.0), (3440.0, 1400.0)].map(|s| (*w, s)))
                {
                    let c = Wishes { side, side_width, player, ..Wishes::default() };
                    let l = layout(size, &c, true);
                    let deck = l.deck.unwrap();
                    assert!(!l.body.intersects(&deck), "{size:?}");
                    assert!(l.side.is_none_or(|s| !s.intersects(&l.body) && !s.intersects(&deck)), "{size:?}");
                    assert!(l.body.right() <= size.0 && l.body.bottom() <= size.1 && deck.bottom() <= size.1 && l.body.h > 100.0);
                }
                assert_eq!(layout((800.0, 600.0), &Wishes { side, player, ..Wishes::default() }, false).side, None);
            }
        }
    }

    #[test]
    fn the_library_follows_its_edge() {
        assert_eq!(side_at(0.0), (Side::Off, None));
        assert_eq!(side_at(GAP + SLIM), (Side::Slim, None));
        assert_eq!(side_at(GAP + 244.0), (Side::Wide, Some(244.0)));
        assert_eq!(side_at(GAP + 160.0), (Side::Wide, Some(NAMES)));
        assert_eq!(side_at(2000.0), (Side::Wide, Some(420.0)));
    }

    #[test]
    fn the_light_never_hides_what_is_written_on_it() {
        for c in [0xffffff, 0xffe600, 0x00ff80, 0x000000, 0x1030ff].map(Color::hex) {
            assert!(accent_of(c, true).luminance() >= 0.28 && accent_of(c, false).luminance() <= 0.22, "{c:?}");
            assert!(calm(c, true).contrast(Color::WHITE) >= 4.0 && calm(c, false).contrast(Color::BLACK) >= 10.0, "{c:?}");
        }
    }
}
