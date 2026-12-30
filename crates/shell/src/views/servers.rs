//! The servers of a Pterodactyl panel: which there are, the console of one of them and what it uses, its files, and one of these
//! being written.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::ops::Range;

use oedess_core::calendar::Date;
use oedess_core::color::Color;
use oedess_core::editor::{Editor, advance};
use oedess_core::field::Field;
use oedess_core::geom::Rect;
use oedess_core::listing::{self, Sort};
use oedess_core::motion::Spring;
use oedess_core::pterodactyl::{Closed, Entry, Kind, Rights, Server, State, Trouble, Usage, steps};
use oedess_core::racks::{Racks, Spot};
use oedess_core::text::{Lang, S, bytes, decimal, duration, rate};
use oedess_core::vt::{Term, width};

use super::frame::{self, STRIP};
use super::music::pane;
use super::terminal::{Place, TerminalView, cell_px, fits, inside};
use super::widgets::curve;
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Do};
use crate::sys::pterodactyl::Power;
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, CAPTION_BOLD, Node, Role, STRONG, TITLE, Ui, id};

pub const ROW: f32 = 34.0;
/// How many of the last measures are shown.
pub const PAST: usize = 90;
const GREEN: u32 = 0x3ecf8e;
const AMBER: u32 = 0xf5b94a;
const RED: u32 = 0xe5484d;

/// A line of text one can write in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Writing {
    Address,
    Key,
    Command,
    /// A new name for the file that is picked.
    Name,
    /// The name of a folder that does not exist yet.
    Folder,
    /// Something in the file that is open.
    Find,
    /// The name of a group of servers.
    Group(usize),
}

/// Something of the list of servers.
#[derive(Clone, Debug, PartialEq)]
pub enum Held {
    Server(String),
    Group(usize),
}

/// What the hand carries through the list.
pub struct Carry {
    pub what: Held,
    pub from: (f32, f32),
    pub at: (f32, f32),
    /// It has moved: no click any more.
    pub on: bool,
}

/// A row of the list of servers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Line {
    /// Which one of `all`, and where it stands.
    Server(usize, Spot),
    Group(usize),
    /// A group nobody is in.
    Empty(usize),
}

/// Where what is carried would go, as a line between two rows or as the row that takes it in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    Between(f32),
    Into(f32, f32),
}

/// What can be asked of this window.
#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    Write(Writing),
    /// The page of the panel where keys are made.
    Keys,
    Enter,
    Leave,
    Choose(usize),
    /// Shows or hides the servers of a group.
    Fold(usize),
    /// With this server in it, if any.
    NewGroup(Option<String>),
    NameGroup(usize),
    Ungroup(usize),
    Put(String, Spot),
    /// Before the group that is there now.
    Shift(usize, usize),
    Files(bool),
    Power(Power),
    Copy(String),
    Retry,
    Latest,

    Go(String),
    Pick(usize),
    Open,
    Rename,
    Duplicate,
    Fetch,
    Send,
    NewFolder,
    Pack,
    Unpack,
    Delete,
    Sort(Sort),
    /// The file on its way with this number is not wanted any more.
    Stop(u32),
    /// Everything that can be done with these files.
    More,

    Save,
    Shut,
    Find(bool),
}

pub fn act(w: Wish) -> Action {
    Action::Suite(Do::Servers(w))
}

/// Why nothing can be shown, or that something soon will.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Door {
    /// Nobody has said yet which panel.
    #[default]
    Shut,
    /// The panel has been asked, and has not answered.
    Asking,
    Open,
}

#[derive(Default)]
pub struct Past {
    pub cpu: VecDeque<f32>,
    pub memory: VecDeque<f32>,
    /// Both ways, in bytes per second.
    pub net: VecDeque<f32>,
    pub down: f32,
    pub up: f32,
}

impl Past {
    pub fn add(&mut self, u: &Usage, down: f32, up: f32) {
        (self.down, self.up) = (down, up);
        for (q, v) in [(&mut self.cpu, u.cpu), (&mut self.memory, u.memory as f32), (&mut self.net, down + up)] {
            if q.len() == PAST {
                q.pop_front();
            }
            q.push_back(v);
        }
    }
}

pub struct Folder {
    pub path: String,
    /// None while it is on its way.
    pub state: Option<Result<(), Trouble>>,
    pub all: Vec<Entry>,
    pub picked: BTreeSet<usize>,
    pub lead: usize,
    pub anchor: usize,
    pub scroll: Spring,
    pub sort: Sort,
    pub down: bool,
}

impl Folder {
    pub fn new(path: &str) -> Self {
        Self {
            path: path.into(),
            state: None,
            all: vec![],
            picked: BTreeSet::new(),
            lead: 0,
            anchor: 0,
            scroll: Spring::new(0.0, 0.14, 1.0),
            sort: Sort::Name,
            down: false,
        }
    }

    pub fn arrange(&mut self) {
        let picked: Vec<String> = self.chosen();
        let (by, down) = (self.sort, self.down);
        self.all.sort_by(|a, b| listing::order(&a.item, &b.item, by, down));
        self.picked = (0..self.all.len()).filter(|i| picked.contains(&self.all[*i].item.name)).collect();
        self.lead = self.lead.min(self.all.len().saturating_sub(1));
        self.anchor = self.anchor.min(self.lead);
    }

    pub fn chosen(&self) -> Vec<String> {
        self.picked.iter().filter_map(|i| self.all.get(*i)).map(|e| e.item.name.clone()).collect()
    }

    /// The only one that is picked.
    pub fn one(&self) -> Option<&Entry> {
        self.picked.first().filter(|_| self.picked.len() == 1).and_then(|i| self.all.get(*i))
    }

    pub fn depth(&self, r: Rect) -> f32 {
        (self.all.len() as f32 * ROW - r.h + 6.0).max(0.0)
    }

    fn sight(&self, r: Rect) -> Range<usize> {
        let row = |v: f32| (v / ROW).max(0.0) as usize;
        row(self.scroll.value).min(self.all.len())..(row(self.scroll.value + r.h) + 1).min(self.all.len())
    }

    /// Brings the one the keyboard is on into sight.
    pub fn follow(&mut self, r: Rect) {
        let y = self.lead as f32 * ROW;
        self.scroll.target = self.scroll.target.clamp((y + ROW - r.h).min(y).max(0.0), y).min(self.depth(r));
    }
}

/// A file being written.
pub struct Paper {
    pub path: String,
    pub name: String,
    /// None while it is on its way.
    pub text: Option<Editor>,
    pub saving: bool,
    /// In lines, and in columns.
    pub top: f32,
    pub left: usize,
    /// Nothing was found.
    pub lost: bool,
}

/// A file on its way.
pub struct Haul {
    pub number: u32,
    pub name: String,
    pub up: bool,
    pub so_far: u64,
    pub whole: u64,
}

pub struct Servers {
    pub door: Door,
    pub address: String,
    pub key: String,
    pub trouble: Option<Trouble>,
    /// What was typed cannot be right, and why.
    pub wrong: Option<S>,
    pub all: Vec<Server>,
    pub racks: Racks,
    pub carry: Option<Carry>,
    pub usage: HashMap<String, Usage>,
    pub at: Option<usize>,
    pub rights: Rights,
    pub files: bool,
    /// The line to the console is open.
    pub on: bool,
    /// And why it is not.
    pub cut: Option<Trouble>,
    pub past: Past,
    pub term: Term,
    pub first: Option<usize>,
    pub picked: Option<(Place, Place)>,
    pub words: String,
    pub writing: Option<(Writing, Field)>,
    pub folder: Folder,
    pub paper: Option<Paper>,
    pub hauls: Vec<Haul>,
    pub toast: Option<String>,
    /// Of the list of servers.
    pub scroll: Spring,
}

impl Default for Servers {
    fn default() -> Self {
        Self {
            door: Door::Shut,
            address: String::new(),
            key: String::new(),
            trouble: None,
            wrong: None,
            all: vec![],
            racks: Racks::default(),
            carry: None,
            usage: HashMap::new(),
            at: None,
            rights: Rights::default(),
            files: false,
            on: false,
            cut: None,
            past: Past::default(),
            term: Term::new(80, 24, 5000),
            first: None,
            picked: None,
            words: String::new(),
            writing: None,
            folder: Folder::new("/"),
            paper: None,
            hauls: vec![],
            toast: None,
            scroll: Spring::new(0.0, 0.14, 1.0),
        }
    }
}

impl Servers {
    pub fn server(&self) -> Option<&Server> {
        self.all.get(self.at?)
    }

    pub fn use_of(&self, s: &Server) -> Usage {
        self.usage.get(&s.id).copied().unwrap_or_default()
    }

    /// The first row of the console in sight.
    pub fn row(&self) -> usize {
        self.first.map_or(self.term.top(), |f| f.clamp(self.term.span().0, self.term.top()))
    }

    /// Whether this may be done now.
    pub fn may(&self, p: Power) -> bool {
        let Some(s) = self.server() else { return false };
        let state = self.use_of(s).state;
        let fits = match p {
            Power::Start => state == Some(State::Offline),
            Power::Restart | Power::Stop => matches!(state, Some(State::Running | State::Starting)),
            // The last resort is there as long as something runs.
            Power::Kill => matches!(state, Some(State::Running | State::Starting | State::Stopping)),
        };
        fits && s.closed.is_none() && self.rights.can(p.right())
    }

    pub fn may_speak(&self) -> bool {
        self.rights.can("control.console") && self.server().is_some_and(|s| s.closed.is_none())
    }

    pub fn list_depth(&self, r: Rect) -> f32 {
        (self.lines().last().map_or(0.0, |(_, y, h)| y + h) - r.h + 4.0).max(0.0)
    }

    /// The rows of the list, each with where it begins and how high it is.
    pub fn lines(&self) -> Vec<(Line, f32, f32)> {
        let (mut out, mut y) = (vec![], 0.0);
        let mut add = |l: Line, h: f32| {
            out.push((l, y, h));
            y += h;
        };
        let known = |g: Option<usize>| {
            let one = move |(k, id): (usize, &String)| Some(Line::Server(self.all.iter().position(|s| s.id == *id)?, (g, k)));
            self.racks.section(g).iter().enumerate().filter_map(one)
        };
        known(None).for_each(|l| add(l, CARD));
        for (g, group) in self.racks.groups.iter().enumerate() {
            add(Line::Group(g), HEADER);
            if !group.folded {
                let mut any = false;
                known(Some(g)).for_each(|l| {
                    any = true;
                    add(l, CARD);
                });
                if !any {
                    add(Line::Empty(g), HEADER);
                }
            }
        }
        out
    }

    /// Where a server let go at this height of the list goes.
    pub fn spot_at(&self, y: f32) -> (Spot, Mark) {
        let folded = |g: usize| self.racks.groups[g].folded;
        let lines = self.lines();
        for &(l, top, h) in &lines {
            if y >= top + h {
                continue;
            }
            return match l {
                Line::Server(_, (g, k)) if y < top + h * 0.5 => ((g, k), Mark::Between(top)),
                Line::Server(_, (g, k)) => ((g, k + 1), Mark::Between(top + h)),
                // Its upper edge still belongs to what is above.
                Line::Group(g) if y < top + h * 0.3 && (g == 0 || !folded(g - 1)) => {
                    let above = g.checked_sub(1);
                    ((above, self.racks.section(above).len()), Mark::Between(top))
                }
                Line::Group(g) => ((Some(g), if folded(g) { self.racks.section(Some(g)).len() } else { 0 }), Mark::Into(top, h)),
                Line::Empty(g) => ((Some(g), 0), Mark::Into(top, h)),
            };
        }
        // Below everything is outside of every group.
        let end = lines.iter().filter(|(l, ..)| matches!(l, Line::Server(_, (None, _)))).map(|(_, y, h)| y + h).next_back();
        ((None, self.racks.loose.len()), Mark::Between(end.unwrap_or(0.0)))
    }

    /// Before which group one let go at this height goes.
    pub fn group_at(&self, y: f32) -> (usize, Mark) {
        let lines = self.lines();
        let end = lines.last().map_or(0.0, |(_, y, h)| y + h);
        let tops: Vec<f32> = lines.iter().filter(|(l, ..)| matches!(l, Line::Group(_))).map(|l| l.1).collect();
        for (g, top) in tops.iter().enumerate() {
            if y < (top + tops.get(g + 1).unwrap_or(&end)) * 0.5 {
                return (g, Mark::Between(*top));
            }
        }
        (tops.len(), Mark::Between(end))
    }
}

/// Height of a server in the list.
const CARD: f32 = 58.0;
/// And of the name of a group.
const HEADER: f32 = 32.0;

/// Where everything is in a window of this size.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub side: Rect,
    /// The servers in it.
    pub list: Rect,
    pub slim: bool,
    pub head: Rect,
    /// What it uses. Without height when there is no room.
    pub tiles: Rect,
    /// The console, the files, or a file.
    pub body: Rect,
    /// Where commands are written.
    pub line: Rect,
}

pub fn layout((w, h): (f32, f32), files: bool) -> Layout {
    let slim = w < 860.0;
    let side = Rect::new(10.0, 10.0, if slim { 62.0 } else { 236.0 }, h - 20.0);
    let top = if slim { 12.0 } else { 46.0 };
    let list = Rect::new(side.x + 6.0, side.y + top, side.w - 12.0, (side.h - top - 44.0).max(0.0));
    let x = side.right() + 10.0;
    let head = Rect::new(x, 10.0, w - x - 10.0, 86.0);
    let y = head.bottom() + 8.0;
    let high = if files || h < 460.0 { 0.0 } else { 92.0 };
    let tiles = Rect::new(x, y, head.w, high);
    let y = if high > 0.0 { tiles.bottom() + 10.0 } else { y };
    let line = Rect::new(x, h - 48.0, head.w, if files { 0.0 } else { 38.0 });
    let end = if files { h - 10.0 } else { line.y - 10.0 };
    Layout { side, list, slim, head, tiles, body: Rect::new(x, y, head.w, (end - y).max(0.0)), line }
}

/// What the characters of the console are laid out in.
pub fn screen(l: &Layout) -> Rect {
    Rect::new(l.body.x + 2.0, l.body.y + 8.0, l.body.w - 8.0, l.body.h - 8.0)
}

/// Columns and rows of the console.
pub fn grid(l: &Layout, cell: (f32, f32), scale: f32) -> (usize, usize) {
    fits(inside(screen(l)), cell, scale)
}

/// The rows of files, below their path and the names of the columns.
pub fn rows(l: &Layout) -> Rect {
    Rect::new(l.body.x + 6.0, l.body.y + 74.0, l.body.w - 16.0, (l.body.h - 74.0 - 32.0).max(0.0))
}

/// Where the text of a file is, beside the numbers of its lines.
pub fn sheet(l: &Layout, lines: usize, cell: (f32, f32), scale: f32) -> Rect {
    let digits = lines.max(1).ilog10() as f32 + 1.0;
    let gutter = (digits.max(3.0) * cell_px(cell, scale).0 / scale + 26.0).round();
    let b = l.body;
    Rect::new(b.x + gutter, b.y + 50.0, (b.w - gutter - 14.0).max(1.0), (b.h - 58.0).max(1.0))
}

/// Why, in words.
pub fn reason(t: &Trouble, l: Lang) -> String {
    match t {
        Trouble::Silent => S::PteroSilent.get(l).into(),
        Trouble::Key => S::PteroKeyRefused.get(l).into(),
        Trouble::Slow => S::PteroSlow.get(l).into(),
        Trouble::Strange(200) => S::PteroStrange.get(l).into(),
        Trouble::Strange(n) => format!("{} ({n})", S::PteroStrange.get(l)),
        // Its own words, on one line.
        Trouble::Said(s) => s.lines().next().unwrap_or_default().chars().take(200).collect(),
    }
}

fn state_of(s: &Server, u: &Usage) -> (S, Color) {
    let (amber, dim) = (Color::hex(AMBER), Color::hex(0x8b93a3));
    match (s.closed, u.state) {
        (Some(Closed::Suspended), _) => (S::PteroSuspended, Color::hex(RED)),
        (Some(Closed::Installing), _) => (S::PteroInstalling, amber),
        (Some(Closed::Moving), _) => (S::PteroMoving, amber),
        (Some(Closed::Restoring), _) => (S::PteroRestoring, amber),
        (Some(Closed::Maintenance), _) => (S::PteroMaintenance, amber),
        (_, Some(State::Running)) => (S::PteroRunning, Color::hex(GREEN)),
        (_, Some(State::Starting)) => (S::PteroStarting, amber),
        (_, Some(State::Stopping)) => (S::PteroStopping, amber),
        (_, Some(State::Offline)) => (S::PteroOffline, dim),
        (_, None) => (S::PteroUnknown, dim),
    }
}

/// `of` a limit, when there is one.
fn share(used: u64, most: u64, l: Lang) -> String {
    if most == 0 { bytes(used, l) } else { format!("{} / {}", bytes(used, l), bytes(most, l)) }
}

pub struct ServersView<'a> {
    pub m: &'a Servers,
    pub cell: (f32, f32),
    pub zoomed: bool,
    pub front: bool,
    pub today: Date,
    /// From the time of nowhere to that of here.
    pub local: fn(i64) -> i64,
}

impl ServersView<'_> {
    pub fn draw(&self, ui: &mut Ui, size: (f32, f32)) {
        let ink = if self.front { ui.t.text } else { ui.t.text_dim };
        if self.m.door != Door::Open {
            self.door(ui, size);
        } else {
            let l = layout(size, self.m.files);
            self.side(ui, &l);
            match self.m.server() {
                Some(s) => {
                    self.head(ui, &l, s);
                    match (self.m.files, &self.m.paper) {
                        (true, Some(p)) => self.paper(ui, &l, p),
                        (true, None) => self.folder(ui, &l),
                        _ => self.console(ui, &l, s),
                    }
                }
                None => {
                    let r = Rect::new(l.head.x, size.1 * 0.42, l.head.w, 28.0);
                    let label = ui.tr(S::PteroNone);
                    ui.d.text(label, TITLE, r, Align::Center, ui.t.text_dim);
                    ui.label(id("none"), r, label.into());
                }
            }
        }
        frame::buttons(ui, size.0, self.zoomed, ink);
        self.toast(ui, size);
    }

    // -- pieces

    fn field(&self, ui: &mut Ui, r: Rect, what: Writing, text: &str, hint: S) {
        let t = ui.t;
        let (nid, label) = (id(("field", what)), ui.tr(hint));
        let own = self.m.writing.as_ref().filter(|w| w.0 == what);
        let node = Node {
            id: nid,
            rect: r,
            role: Role::Field,
            label: label.into(),
            action: Some(act(Wish::Write(what))),
            alt: None,
            checked: None,
            range: None,
        };
        let touch = ui.node(node);
        let radius = (r.h * 0.5).min(19.0);
        ui.d.fill(r, radius, t.text.alpha(if own.is_some() { 0.11 } else { 0.07 }));
        ui.d.stroke(r, radius, 1.0, if own.is_some() { t.accent.alpha(0.7) } else { t.text.alpha(0.08) });
        ui.wash(r, radius, touch, t.text);
        let line = r.inset_xy(16.0, 0.0);
        // A key is nobody's business, not even of who looks over a shoulder.
        let hide = |v: &str| if what == Writing::Key { "•".repeat(v.chars().count()) } else { v.to_owned() };
        match own {
            Some((_, f)) => {
                let shown =
                    Field { text: hide(&f.text), caret: hide(&f.text[..f.caret]).len(), mark: f.mark.map(|m| hide(&f.text[..m]).len()) };
                ui.writing(&shown, BODY, line, t.text);
                if f.text.is_empty() {
                    ui.d.text(label, BODY, Rect { x: line.x + 5.0, w: line.w - 5.0, ..line }, Align::Left, t.text_dim.fade(0.7));
                }
            }
            None if text.is_empty() => drop(ui.d.text(label, BODY, line, Align::Left, t.text_dim)),
            None => drop(ui.d.text(&hide(text), BODY, line, Align::Left, t.text)),
        }
        ui.focus_ring(nid, r, radius);
    }

    /// A button with words, that ends at `right`. Without a wish it is there, and does nothing. Returns where it begins.
    fn pill(&self, ui: &mut Ui, (right, y): (f32, f32), g: Option<Glyph>, label: S, ink: Option<Color>, w: Option<Wish>) -> f32 {
        let t = ui.t;
        let (nid, label) = (id(("pill", label as usize)), ui.tr(label));
        let lead = if g.is_some() { 21.0 } else { 0.0 };
        let wide = ui.d.measure(label, BODY_MEDIUM, 300.0).ceil() + 26.0 + lead;
        let r = Rect::new(right - wide, y, wide, 32.0);
        let on = w.is_some();
        ui.d.fill(r, 16.0, t.text.alpha(if on { 0.10 } else { 0.05 }));
        if let Some(w) = w {
            let touch = ui.button(nid, r, label, act(w));
            ui.wash(r, 16.0, touch, ink.unwrap_or(t.text));
        }
        let fade = if on { 1.0 } else { 0.32 };
        if let Some(g) = g {
            ui.d.glyph(g, Rect::new(r.x + 12.0, r.y + 9.0, 14.0, 14.0), ink.unwrap_or(t.text).fade(fade));
        }
        ui.d.text(label, BODY_MEDIUM, Rect::new(r.x + 13.0 + lead, r.y, r.w - 18.0 - lead, r.h), Align::Left, t.text.fade(fade));
        ui.focus_ring(nid, r, 16.0);
        r.x
    }

    fn toast(&self, ui: &mut Ui, size: (f32, f32)) {
        let Some(text) = &self.m.toast else { return };
        let t = ui.t;
        let w = (ui.d.measure(text, BODY_MEDIUM, 640.0).ceil() + 36.0).min(size.0 - 40.0);
        // Where it hides nothing: the latest lines of the console are at the bottom.
        let (x, y) = match self.m.door == Door::Open {
            true => {
                let b = layout(size, self.m.files).body;
                (b.center().0, if self.m.files { b.bottom() - 84.0 } else { b.y + 12.0 })
            }
            false => (size.0 * 0.5, size.1 - 104.0),
        };
        let r = Rect::new((x - w * 0.5).min(size.0 - w - 12.0), y, w, 36.0);
        frame::sheet(ui, r, 18.0);
        ui.d.text(text, BODY_MEDIUM, r.inset_xy(18.0, 0.0), Align::Center, t.text);
        ui.label(id("toast"), r, text.clone());
    }

    // -- which panel

    fn door(&self, ui: &mut Ui, size: (f32, f32)) {
        let (t, m) = (ui.t, self.m);
        let w = 440.0f32.min(size.0 - 40.0);
        let r = Rect::new((size.0 - w) * 0.5, ((size.1 - 372.0) * 0.45).max(STRIP), w, 372.0);
        pane(ui, r, 22.0);
        let (x, inner) = (r.x + 28.0, w - 56.0);
        ui.d.glyph(Glyph::Pterodactyl, Rect::new(x - 3.0, r.y + 22.0, 36.0, 36.0), t.accent);
        let name = ui.tr(S::Pterodactyl);
        ui.d.text(name, TITLE, Rect::new(x + 46.0, r.y + 26.0, inner - 46.0, 28.0), Align::Left, t.text);
        ui.label(id("title"), Rect::new(x, r.y + 26.0, inner, 28.0), name.into());
        let hint = ui.tr(S::PteroDoor);
        let high = ui.d.paragraph(hint, BODY, x, r.y + 72.0, inner, t.text_dim);
        ui.label(id("hint"), Rect::new(x, r.y + 72.0, inner, high), hint.into());
        self.field(ui, Rect::new(x, r.y + 130.0, inner, 38.0), Writing::Address, &m.address, S::PteroAddress);
        self.field(ui, Rect::new(x, r.y + 178.0, inner, 38.0), Writing::Key, &m.key, S::PteroKey);
        let said = match (&m.wrong, &m.trouble) {
            (Some(s), _) => ui.tr(*s).to_owned(),
            (_, Some(t)) => reason(t, ui.lang),
            _ if m.door == Door::Asking => ui.tr(S::PteroAsking).to_owned(),
            _ => ui.tr(S::PteroSealed).to_owned(),
        };
        let bad = m.wrong.is_some() || m.trouble.is_some();
        let ink = if bad { Color::hex(RED).mix(t.text.alpha(1.0), 0.25) } else { t.text_dim };
        let high = ui.d.paragraph(&said, BODY, x, r.y + 230.0, inner, ink);
        ui.label(id("said"), Rect::new(x, r.y + 230.0, inner, high), said);

        let b = Rect::new(x, r.bottom() - 58.0, inner * 0.5 - 5.0, 36.0);
        let label = ui.tr(S::PteroGetKey);
        let touch = ui.button(id("keys"), b, label, act(Wish::Keys));
        ui.d.fill(b, 18.0, t.text.alpha(0.10));
        ui.wash(b, 18.0, touch, t.text);
        ui.d.text(label, BODY_MEDIUM, b.inset_xy(10.0, 0.0), Align::Center, t.text);
        ui.focus_ring(id("keys"), b, 18.0);
        let b = b.translate(b.w + 10.0, 0.0);
        let label = ui.tr(S::PteroEnter);
        ui.d.fill(b, 18.0, t.accent.fade(if m.door == Door::Asking { 0.5 } else { 1.0 }));
        if m.door != Door::Asking {
            let touch = ui.button(id("enter"), b, label, act(Wish::Enter));
            ui.wash(b, 18.0, touch, t.on_accent);
        }
        ui.d.text(label, BODY_MEDIUM, b.inset_xy(10.0, 0.0), Align::Center, t.on_accent);
        ui.focus_ring(id("enter"), b, 18.0);
    }

    // -- the list

    fn side(&self, ui: &mut Ui, l: &Layout) {
        let (t, m) = (ui.t, self.m);
        pane(ui, l.side, 16.0);
        if !l.slim {
            let at = Rect::new(l.side.x + 14.0, l.side.y + 12.0, 22.0, 22.0);
            ui.d.glyph(Glyph::Pterodactyl, at, t.accent);
            let label = ui.tr(S::Pterodactyl);
            ui.d.text(label, STRONG, Rect::new(at.right() + 9.0, at.y, l.side.w - 90.0, 22.0), Align::Left, t.text);
            let r = Rect::new(l.side.right() - 38.0, l.side.y + 9.0, 28.0, 28.0);
            let label = ui.tr(S::PteroNewGroup);
            ui.icon_button(id("new-group"), r, Glyph::Plus, 14.0, label, act(Wish::NewGroup(None)));
        }
        let carry = m.carry.as_ref().filter(|c| c.on);
        let was = ui.d.clip.replace(l.list);
        let top = l.list.y - m.scroll.value;
        for (line, y, h) in m.lines() {
            let r = Rect::new(l.list.x, top + y, l.list.w, h - 4.0);
            if r.bottom() < l.list.y || r.y > l.list.bottom() {
                continue;
            }
            let i = match line {
                Line::Server(i, _) => i,
                Line::Group(g) => {
                    self.group(ui, l, r, g);
                    continue;
                }
                Line::Empty(_) => {
                    if !l.slim {
                        let hint = ui.tr(S::PteroDropHere);
                        ui.d.text(hint, CAPTION, Rect::new(r.x + 30.0, r.y, r.w - 36.0, r.h), Align::Left, t.text_dim.fade(0.8));
                    }
                    continue;
                }
            };
            let s = &m.all[i];
            let (u, on) = (m.use_of(s), m.at == Some(i));
            let (state, c) = state_of(s, &u);
            let nid = id(("server", &s.id));
            let touch = ui.node(Node {
                id: nid,
                rect: r,
                role: Role::Choice,
                label: format!("{}, {}", s.name, ui.tr(state)),
                action: Some(act(Wish::Choose(i))),
                alt: None,
                checked: Some(on),
                range: None,
            });
            if on {
                ui.d.fill(r, 11.0, t.text.alpha(if t.dark { 0.13 } else { 0.10 }));
            } else {
                ui.wash(r, 11.0, touch, t.text);
            }
            if carry.is_some_and(|c| matches!(&c.what, Held::Server(id) if *id == s.id)) {
                // It is in the hand.
                ui.d.fill(r, 11.0, t.accent.alpha(0.18));
            }
            if l.slim {
                // Its first letter, and how it is.
                let first: String = s.name.chars().take(1).flat_map(char::to_uppercase).collect();
                ui.d.text(&first, TITLE, r, Align::Center, if on { t.text } else { t.text_dim });
                self.dot(ui, (r.right() - 11.0, r.y + 11.0), c);
                ui.focus_ring(nid, r, 11.0);
                continue;
            }
            self.dot(ui, (r.x + 16.0, r.y + 17.0), c);
            ui.d.text(&s.name, BODY_MEDIUM, Rect::new(r.x + 30.0, r.y + 6.0, r.w - 40.0, 22.0), Align::Left, t.text);
            let running = matches!(u.state, Some(State::Running | State::Starting)) && s.closed.is_none();
            let under = match running {
                true => format!("{} · {}", percent(u.cpu, ui.lang), bytes(u.memory, ui.lang)),
                false => ui.tr(state).to_owned(),
            };
            ui.d.text(&under, CAPTION, Rect::new(r.x + 30.0, r.y + 27.0, r.w - 40.0, 18.0), Align::Left, t.text_dim);
            ui.focus_ring(nid, r, 11.0);
        }
        if let Some(c) = carry {
            let y = c.at.1 - top;
            let mark = match c.what {
                Held::Server(_) => m.spot_at(y).1,
                Held::Group(_) => m.group_at(y).1,
            };
            match mark {
                Mark::Between(y) => {
                    let y = (top + y - 3.0).clamp(l.list.y, l.list.bottom() - 2.0);
                    ui.d.fill(Rect::new(l.list.x + 4.0, y, l.list.w - 8.0, 2.0), 1.0, t.accent);
                }
                Mark::Into(y, h) => ui.d.stroke(Rect::new(l.list.x + 1.0, top + y, l.list.w - 2.0, h - 4.0), 10.0, 1.5, t.accent),
            }
        }
        ui.d.clip = was;
        if let Some(c) = carry {
            let name = match &c.what {
                Held::Server(id) => m.all.iter().find(|s| s.id == *id).map(|s| s.name.as_str()),
                Held::Group(g) => m.racks.groups.get(*g).map(|g| g.name.as_str()),
            };
            // Below the hand: where it goes stays in sight.
            let name = name.unwrap_or_default();
            let w = ui.d.measure(name, BODY_MEDIUM, 220.0).ceil() + 26.0;
            let r = Rect::new(c.at.0 + 12.0, c.at.1 + 14.0, w, 30.0);
            frame::sheet(ui, r, 10.0);
            ui.d.text(name, BODY_MEDIUM, r.inset_xy(12.0, 0.0), Align::Left, t.text);
        }
        let foot = Rect::new(l.side.x + 6.0, l.side.bottom() - 38.0, l.side.w - 12.0, 32.0);
        let label = ui.tr(S::PteroLeave);
        if l.slim {
            let r = Rect::new(foot.center().0 - 15.0, foot.y, 30.0, 30.0);
            return ui.icon_button(id("leave"), r, Glyph::SignOut, 15.0, label, act(Wish::Leave));
        }
        let touch = ui.button(id("leave"), foot, label, act(Wish::Leave));
        ui.wash(foot, 10.0, touch, t.text);
        ui.d.glyph(Glyph::SignOut, Rect::new(foot.x + 9.0, foot.y + 9.0, 14.0, 14.0), t.text_dim);
        ui.d.text(label, BODY, Rect::new(foot.x + 30.0, foot.y, foot.w - 36.0, foot.h), Align::Left, t.text_dim);
        ui.focus_ring(id("leave"), foot, 10.0);
    }

    /// The name of a group, that shows and hides its servers.
    fn group(&self, ui: &mut Ui, l: &Layout, r: Rect, g: usize) {
        let (t, m) = (ui.t, self.m);
        let group = &m.racks.groups[g];
        let here = || group.all.iter().filter_map(|id| m.all.iter().find(|s| s.id == *id));
        let runs = here().filter(|s| s.closed.is_none() && m.use_of(s).state == Some(State::Running)).count();
        if let Some((_, w)) = m.writing.as_ref().filter(|w| w.0 == Writing::Group(g)) {
            ui.d.fill(r, 10.0, t.text.alpha(0.11));
            ui.d.stroke(r, 10.0, 1.5, t.accent);
            ui.writing(w, BODY, r.inset_xy(if l.slim { 6.0 } else { 12.0 }, 0.0), t.text);
            return ui.label(id("group-name"), r, ui.tr(S::PteroNewGroup).into());
        }
        let nid = id(("group", g));
        let touch = ui.node(Node {
            id: nid,
            rect: r,
            role: Role::Toggle,
            label: format!("{}, {runs}/{}", group.name, here().count()),
            action: Some(act(Wish::Fold(g))),
            alt: None,
            checked: Some(!group.folded),
            range: None,
        });
        ui.wash(r, 10.0, touch, t.text);
        if m.carry.as_ref().is_some_and(|c| c.on && c.what == Held::Group(g)) {
            ui.d.fill(r, 10.0, t.accent.alpha(0.18));
        }
        ui.focus_ring(nid, r, 10.0);
        if l.slim {
            let short: String = group.name.chars().take(4).collect();
            ui.d.text(&short, CAPTION_BOLD, r, Align::Center, t.text_dim);
            return;
        }
        let g = if group.folded { Glyph::Right } else { Glyph::Below };
        ui.d.glyph(g, Rect::new(r.x + 9.0, r.y + (r.h - 12.0) * 0.5, 12.0, 12.0), t.text_dim);
        let count = format!("{runs}/{}", here().count());
        let w = ui.d.measure(&count, CAPTION, 60.0).ceil();
        ui.d.text(&count, CAPTION, Rect::new(r.right() - w - 10.0, r.y, w + 2.0, r.h), Align::Left, t.text_dim);
        if runs > 0 {
            self.dot(ui, (r.right() - w - 21.0, r.y + r.h * 0.5), Color::hex(GREEN));
        }
        ui.d.text(&group.name, CAPTION_BOLD, Rect::new(r.x + 30.0, r.y, r.w - w - 66.0, r.h), Align::Left, t.text_dim);
    }

    fn dot(&self, ui: &mut Ui, (x, y): (f32, f32), c: Color) {
        ui.d.fill(Rect::new(x - 7.0, y - 7.0, 14.0, 14.0), 7.0, c.alpha(0.20));
        ui.d.fill(Rect::new(x - 4.0, y - 4.0, 8.0, 8.0), 4.0, c);
    }

    fn head(&self, ui: &mut Ui, l: &Layout, s: &Server) {
        let (t, m, r) = (ui.t, self.m, l.head);
        let u = m.use_of(s);
        let (state, c) = state_of(s, &u);
        // The buttons of the window are on the same line.
        let room = r.w - 124.0;
        let w = ui.d.text(&s.name, TITLE, Rect::new(r.x + 4.0, r.y, room * 0.6, 30.0), Align::Left, t.text).ceil();
        ui.label(id("name"), Rect::new(r.x + 4.0, r.y, w, 30.0), s.name.clone());
        let x = r.x + w + 26.0;
        self.dot(ui, (x, r.y + 16.0), c);
        let mut said = ui.tr(state).to_owned();
        if u.state == Some(State::Running) && u.uptime >= 60 {
            said = format!("{said} · {}", duration(u.uptime / 60, ui.lang));
        }
        let at = Rect::new(x + 12.0, r.y + 5.0, r.x + 4.0 + room - x - 12.0, 22.0);
        let wide = ui.d.text(&said, BODY, at, Align::Left, t.text_dim).ceil();
        ui.label(id("state"), at, said);
        if !s.address.is_empty() && at.w - wide > 150.0 {
            // A click takes it along.
            let w = ui.d.measure(&s.address, BODY, 240.0).ceil();
            let b = Rect::new(at.x + wide + 10.0, r.y + 3.0, w + 36.0, 26.0);
            if b.right() < r.x + room {
                let touch = ui.button(id("address"), b, &s.address, act(Wish::Copy(s.address.clone())));
                ui.wash(b, 13.0, touch, t.text);
                ui.d.glyph(Glyph::Globe, Rect::new(b.x + 8.0, b.y + 6.5, 13.0, 13.0), t.text_dim);
                ui.d.text(&s.address, BODY, Rect::new(b.x + 26.0, b.y, w + 4.0, b.h), Align::Left, t.text_dim);
                ui.focus_ring(id("address"), b, 13.0);
            }
        }

        let y = r.y + 48.0;
        let mut x = r.x;
        for (i, (label, g, on)) in
            [(S::PteroConsole, Glyph::Terminal, !m.files), (S::OwnFiles, Glyph::Folder, m.files)].into_iter().enumerate()
        {
            if i == 1 && !m.rights.can("file.read") {
                break;
            }
            let label = ui.tr(label);
            // In the narrowest window, their pictures are enough.
            let words = if r.w < 540.0 { 0.0 } else { ui.d.measure(label, BODY_MEDIUM, 200.0).ceil() + 11.0 };
            let b = Rect::new(x, y, words + 39.0, 34.0);
            x = b.right() + 4.0;
            let nid = id(("part", i));
            let touch = ui.node(Node {
                id: nid,
                rect: b,
                role: Role::Choice,
                label: label.into(),
                action: Some(act(Wish::Files(i == 1))),
                alt: None,
                checked: Some(on),
                range: None,
            });
            if on {
                ui.d.fill(b, 12.0, t.text.alpha(if t.dark { 0.13 } else { 0.10 }));
            } else {
                ui.wash(b, 12.0, touch, t.text);
            }
            let ink = if on { t.text } else { t.text_dim };
            ui.d.glyph(g, Rect::new(b.x + 12.0, b.y + 9.5, 15.0, 15.0), if on { t.accent } else { ink });
            if words > 0.0 {
                let style = if on { BODY_MEDIUM } else { BODY };
                ui.d.text(label, style, Rect::new(b.x + 34.0, b.y, b.w - 38.0, b.h), Align::Left, ink);
            }
            ui.focus_ring(nid, b, 12.0);
        }
        let all = [
            (Power::Kill, S::PteroKill, Glyph::Bolt, Some(RED)),
            (Power::Stop, S::PteroStop, Glyph::Power, None),
            (Power::Restart, S::PteroRestart, Glyph::Restart, None),
            (Power::Start, S::PteroStart, Glyph::Play, Some(GREEN)),
        ];
        let mut right = r.right();
        for (p, label, g, ink) in all {
            // In a small window, only what can be pressed.
            if !m.rights.can(p.right()) || l.slim && !m.may(p) {
                continue;
            }
            right = self.pill(ui, (right, y + 1.0), Some(g), label, ink.map(Color::hex), m.may(p).then_some(Wish::Power(p))) - 7.0;
        }
    }

    // -- the console

    fn console(&self, ui: &mut Ui, l: &Layout, s: &Server) {
        let (t, m) = (ui.t, self.m);
        if l.tiles.h > 0.0 {
            self.tiles(ui, l.tiles, s);
        }
        pane(ui, l.body, 16.0);
        // Text needs more calm behind it than the rest.
        ui.d.fill(l.body.inset(1.0), 15.0, t.window.tint.alpha(if t.dark { 0.30 } else { 0.38 }));
        TerminalView { term: &m.term, first: m.row(), picked: m.picked, cell: self.cell, front: false }.draw(ui, screen(l));
        let why = match (&m.cut, m.on) {
            _ if s.closed.is_some() => Some(ui.tr(state_of(s, &m.use_of(s)).0).to_owned()),
            (Some(Trouble::Strange(403)), _) => Some(ui.tr(S::PteroStranger).to_owned()),
            (Some(t), false) => Some(reason(t, ui.lang)),
            (None, false) => Some(ui.tr(S::PteroJoining).to_owned()),
            _ => None,
        };
        if let Some(why) = why {
            let w = (ui.d.measure(&why, BODY, l.body.w - 80.0).ceil() + 32.0).min(l.body.w - 24.0);
            let r = Rect::new(l.body.center().0 - w * 0.5, l.body.y + 12.0, w, 30.0);
            frame::sheet(ui, r, 15.0);
            ui.d.text(&why, BODY, r.inset_xy(16.0, 0.0), Align::Center, t.text);
            ui.label(id("why"), r, why);
        }
        if m.first.is_some() {
            let r = Rect::new(l.body.right() - 48.0, l.body.bottom() - 44.0, 32.0, 32.0);
            frame::sheet(ui, r, 16.0);
            let label = ui.tr(S::PteroLatest);
            ui.icon_button(id("latest"), r, Glyph::Down, 15.0, label, act(Wish::Latest));
        }
        if m.may_speak() {
            self.field(ui, l.line, Writing::Command, &m.words, S::PteroCommand);
        } else {
            ui.d.fill(l.line, 19.0, t.text.alpha(0.05));
            ui.d.text(ui.tr(S::PteroMute), BODY, l.line.inset_xy(16.0, 0.0), Align::Left, t.text_dim);
        }
    }

    fn tiles(&self, ui: &mut Ui, r: Rect, s: &Server) {
        let (lang, m) = (ui.lang, self.m);
        let u = m.use_of(s);
        let most = if s.memory > 0 { s.memory } else { u.most };
        // One core is the whole of it, unless it may have more, or takes more.
        let peak = |q: &VecDeque<f32>, least: f32| q.iter().copied().fold(least, f32::max);
        let cpu = if s.cpu > 0.0 { s.cpu } else { peak(&m.past.cpu, 100.0) };
        let memory = if most > 0 { most as f32 } else { peak(&m.past.memory, 256e6) };
        let net = peak(&m.past.net, 100e3);
        let of = if s.cpu > 0.0 { format!("/ {}", percent(s.cpu, lang)) } else { String::new() };
        let flow = format!("↓ {}  ↑ {}", rate(m.past.down as f64, lang), rate(m.past.up as f64, lang));
        let gap = 10.0;
        let w = (r.w - 3.0 * gap) / 4.0;
        let at = |i: usize| Rect::new(r.x + (w + gap) * i as f32, r.y, w, r.h);
        self.tile(ui, at(0), Glyph::Processor, S::Processor, (&percent(u.cpu, lang), &of), Some((&m.past.cpu, cpu)));
        let of = if most > 0 { format!("/ {}", bytes(most, lang)) } else { String::new() };
        self.tile(ui, at(1), Glyph::Memory, S::Memory, (&bytes(u.memory, lang), &of), Some((&m.past.memory, memory)));
        self.tile(ui, at(2), Glyph::Globe, S::Network, (&flow, ""), Some((&m.past.net, net)));
        self.tile(ui, at(3), Glyph::Disk, S::Disk, (&share(u.disk, s.disk, lang), ""), None);
        if s.disk > 0 {
            let r = at(3);
            let k = u.disk as f32 / s.disk as f32;
            let track = Rect::new(r.x + 14.0, r.bottom() - 20.0, r.w - 28.0, 6.0);
            ui.d.fill(track, 3.0, ui.t.track);
            let c = if k > 0.9 { Color::hex(RED) } else { ui.t.accent };
            ui.d.fill(Rect { w: (track.w * k.min(1.0)).max(6.0), ..track }, 3.0, c);
        }
    }

    fn tile(&self, ui: &mut Ui, r: Rect, g: Glyph, name: S, (figure, of): (&str, &str), past: Option<(&VecDeque<f32>, f32)>) {
        let t = ui.t;
        pane(ui, r, 14.0);
        if let Some((q, most)) = past.filter(|p| p.0.len() > 1) {
            // Newest at the right edge, however few there are.
            let step = (r.w - 2.0) / (PAST - 1) as f32;
            let wide = step * (q.len() - 1) as f32;
            let heights: Vec<f32> = q.iter().map(|v| (v / most.max(1.0)).clamp(0.0, 1.0)).collect();
            let g = Rect::new(r.right() - 1.0 - wide, r.bottom() - 37.0, wide, 30.0);
            curve(ui, g, &heights, t.accent);
        }
        ui.d.glyph(g, Rect::new(r.x + 13.0, r.y + 11.0, 14.0, 14.0), t.text_dim);
        let name = ui.tr(name);
        ui.d.text(name, CAPTION, Rect::new(r.x + 33.0, r.y + 9.0, r.w - 40.0, 18.0), Align::Left, t.text_dim);
        let line = Rect::new(r.x + 14.0, r.y + 29.0, r.w - 22.0, 22.0);
        let w = ui.d.text(figure, STRONG, line, Align::Left, t.text).ceil();
        ui.d.text(of, CAPTION, Rect { x: line.x + w + 5.0, w: (line.w - w - 5.0).max(0.0), ..line }, Align::Left, t.text_dim);
        ui.label(id(("tile", name)), r, format!("{name} {figure} {of}"));
    }

    // -- the files

    fn folder(&self, ui: &mut Ui, l: &Layout) {
        let (t, m, f, b) = (ui.t, self.m, &self.m.folder, l.body);
        pane(ui, b, 16.0);
        let r = rows(l);
        // First of all what scrolls: the rest is drawn over it.
        let was = ui.d.clip.replace(r);
        for n in f.sight(r) {
            self.file(ui, n, r);
        }
        ui.d.clip = was;
        let said = match &f.state {
            None if f.all.is_empty() => Some(String::new()),
            Some(Err(t)) => Some(reason(t, ui.lang)),
            Some(Ok(())) if f.all.is_empty() => Some(ui.tr(S::EmptyFolder).to_owned()),
            _ => None,
        };
        if let Some(said) = said.filter(|s| !s.is_empty()) {
            let at = Rect::new(r.x + 10.0, r.y + r.h * 0.36, r.w - 20.0, 26.0);
            ui.d.text(&said, STRONG, at, Align::Center, t.text_dim);
            ui.label(id("said"), at, said);
        }
        let depth = f.depth(r);
        if depth > 0.0 {
            let h = (r.h * r.h / (r.h + depth)).max(28.0).min(r.h);
            let y = r.y + (r.h - h) * (f.scroll.value / depth).clamp(0.0, 1.0);
            ui.d.fill(Rect::new(r.right() + 3.0, y, 4.0, h), 2.0, t.text.alpha(0.28));
        }

        // The way there, and what can be done here.
        let (y, mut right) = (b.y + 8.0, b.right() - 10.0);
        let label = ui.tr(S::Refresh);
        ui.icon_button(id("again"), Rect::new(right - 32.0, y, 32.0, 32.0), Glyph::Restart, 14.0, label, act(Wish::Retry));
        right -= 38.0;
        if m.rights.can("file.create") {
            right = self.pill(ui, (right, y), Some(Glyph::Up), S::PteroSend, None, Some(Wish::Send)) - 6.0;
            right = self.pill(ui, (right, y), Some(Glyph::Plus), S::NewFolder, None, Some(Wish::NewFolder)) - 6.0;
        }
        let path = Rect::new(b.x + 10.0, y, (right - b.x - 16.0).max(0.0), 32.0);
        if let Some((Writing::Folder, w)) = &m.writing {
            let r = Rect { w: path.w.min(320.0), ..path };
            ui.d.fill(r, 16.0, t.text.alpha(0.11));
            ui.d.stroke(r, 16.0, 1.5, t.accent);
            ui.writing(w, BODY, r.inset_xy(14.0, 0.0), t.text);
            let label = ui.tr(S::FolderName);
            if w.text.is_empty() {
                ui.d.text(label, BODY, r.inset_xy(20.0, 0.0), Align::Left, t.text_dim.fade(0.7));
            }
            ui.label(id("new-folder"), r, label.into());
        } else {
            self.path(ui, path);
        }

        let [(dx, dw), (sx, sw)] = columns(r);
        let y = b.y + 47.0;
        for (s, sort, h, align) in [
            (S::Name, Sort::Name, Rect::new(r.x + 4.0, y, dx - r.x - 20.0, 22.0), Align::Left),
            (S::Modified, Sort::Modified, Rect::new(dx - 6.0, y, dw, 22.0), Align::Left),
            (S::SizeOf, Sort::Size, Rect::new(sx, y, sw + 6.0, 22.0), Align::Right),
        ] {
            if h.w < 20.0 {
                continue;
            }
            let (label, nid, on) = (ui.tr(s), id(("sort", sort)), f.sort == sort);
            let touch = ui.button(nid, h, label, act(Wish::Sort(sort)));
            ui.wash(h, 7.0, touch, t.text);
            let ink = if on { t.text } else { t.text_dim };
            let w = ui.d.text(label, if on { CAPTION_BOLD } else { CAPTION }, h.inset_xy(6.0, 0.0), align, ink);
            if on {
                let x = if align == Align::Left { h.x + 10.0 + w } else { h.right() - w - 20.0 };
                ui.d.glyph(if f.down { Glyph::Down } else { Glyph::Up }, Rect::new(x, h.y + 6.0, 10.0, 10.0), ink);
            }
            ui.focus_ring(nid, h, 7.0);
        }
        ui.d.hairline(Rect::new(r.x + 4.0, r.y - 2.0, r.w - 8.0, 0.0), t.hairline);

        let foot = Rect::new(b.x + 16.0, b.bottom() - 29.0, b.w - 32.0, 26.0);
        if let Some(h) = m.hauls.first() {
            return self.haul(ui, foot, h, m.hauls.len() - 1);
        }
        let weight = f.picked.iter().filter_map(|i| f.all.get(*i)).map(|e| e.item.size).sum();
        let text = listing::summary(f.all.len(), f.picked.len(), weight, ui.lang);
        ui.d.text(&text, CAPTION, foot, Align::Left, t.text_dim);
        ui.label(id("summary"), foot, text);
    }

    /// A file on its way, and how many wait behind it.
    fn haul(&self, ui: &mut Ui, r: Rect, h: &Haul, more: usize) {
        let t = ui.t;
        let label = ui.tr(S::Cancel);
        let c = Rect::new(r.right() - 24.0, r.y + 1.0, 24.0, 24.0);
        ui.icon_button(id("stop"), c, Glyph::Close, 11.0, label, act(Wish::Stop(h.number)));
        ui.d.glyph(if h.up { Glyph::Up } else { Glyph::Down }, Rect::new(r.x, r.y + 7.0, 12.0, 12.0), t.accent);
        let more = if more > 0 { format!("  +{more}") } else { String::new() };
        let text = format!("{}  {}{more}", h.name, share(h.so_far, h.whole, ui.lang));
        let track = Rect::new(c.x - 190.0, r.y + 10.5, 180.0, 5.0);
        let line = Rect::new(r.x + 20.0, r.y, (track.x - r.x - 34.0).max(0.0), r.h);
        ui.d.text(&text, CAPTION, line, Align::Left, t.text);
        ui.label(id("haul"), line, text);
        ui.d.fill(track, 2.5, t.track);
        let k = if h.whole > 0 { h.so_far as f32 / h.whole as f32 } else { 0.0 };
        ui.d.fill(Rect { w: (track.w * k.min(1.0)).max(5.0), ..track }, 2.5, t.accent);
    }

    fn path(&self, ui: &mut Ui, r: Rect) {
        let t = ui.t;
        let mut all = steps(&self.m.folder.path);
        // The place every path begins at has a name there.
        all[0].0 = "/home/container".into();
        let widths: Vec<f32> = all.iter().map(|s| ui.d.measure(&s.0, BODY_MEDIUM, 220.0).ceil() + 16.0).collect();
        let mut first = 0;
        while first + 1 < all.len() && widths[first..].iter().map(|w| w + 14.0).sum::<f32>() > r.w {
            first += 1;
        }
        let mut x = r.x;
        for (i, (name, to)) in all.iter().enumerate().skip(first) {
            let last = i + 1 == all.len();
            let c = Rect::new(x, r.y + 2.0, widths[i].min(r.right() - x), r.h - 4.0);
            let nid = id(("step", i));
            let touch = ui.button(nid, c, name, act(Wish::Go(to.clone())));
            ui.wash(c, 13.0, touch, t.text);
            let (style, ink) = if last { (BODY_MEDIUM, t.text) } else { (BODY, t.text_dim) };
            ui.d.text(name, style, c.inset_xy(7.0, 0.0), Align::Left, ink);
            ui.focus_ring(nid, c, 13.0);
            x = c.right();
            if !last {
                ui.d.glyph(Glyph::Right, Rect::new(x + 1.0, r.y + 11.0, 10.0, 10.0), t.text.alpha(0.35));
                x += 13.0;
            }
        }
    }

    fn file(&self, ui: &mut Ui, n: usize, r: Rect) {
        let (t, f) = (ui.t, &self.m.folder);
        let e = &f.all[n];
        let slot = Rect::new(r.x, r.y + n as f32 * ROW - f.scroll.value, r.w, ROW);
        let (nid, on) = (id(("file", &e.item.name)), f.picked.contains(&n));
        let touch = ui.node(Node {
            id: nid,
            rect: slot,
            role: Role::Choice,
            label: e.item.name.clone(),
            action: Some(act(Wish::Pick(n))),
            alt: Some(act(Wish::More)),
            checked: Some(on),
            range: None,
        });
        let body = slot.inset_xy(2.0, 1.0);
        if on {
            ui.d.fill(body, 8.0, t.accent.alpha(0.34));
        } else {
            ui.wash(body, 8.0, touch, t.text);
        }
        let (g, ink) = match e.kind {
            Kind::Folder => (Glyph::Folder, t.accent.mix(Color::WHITE, 0.18)),
            Kind::Archive => (Glyph::Package, t.text.alpha(0.75)),
            Kind::Text => (Glyph::Note, t.text.alpha(0.75)),
            Kind::Other => (Glyph::App, t.text.alpha(0.45)),
        };
        ui.d.glyph(g, Rect::new(slot.x + 12.0, slot.y + 9.0, 16.0, 16.0), ink);
        let [(dx, dw), (sx, sw)] = columns(r);
        let line = Rect::new(slot.x + 38.0, slot.y, dx - slot.x - 50.0, slot.h);
        match &self.m.writing {
            Some((Writing::Name, w)) if on => {
                let b = line.inset_xy(-6.0, 4.0);
                ui.d.fill(b, 6.0, t.panel.tint.alpha(0.95));
                ui.d.stroke(b, 6.0, 1.5, t.accent);
                ui.writing(w, BODY, line, t.text);
            }
            _ => drop(ui.d.text(&e.item.name, BODY, line, Align::Left, t.text)),
        }
        if dw > 0.0 {
            let when = listing::when((self.local)(e.item.modified), self.today, ui.lang);
            ui.d.text(&when, CAPTION, Rect::new(dx, slot.y, dw, slot.h), Align::Left, t.text_dim);
        }
        if !e.item.folder {
            ui.d.text(&bytes(e.item.size, ui.lang), CAPTION, Rect::new(sx, slot.y, sw, slot.h), Align::Right, t.text_dim);
        }
        if ui.input.keyboard && n == f.lead {
            ui.d.stroke(body, 8.0, 1.5, t.accent);
        }
    }

    // -- one of them, open

    fn paper(&self, ui: &mut Ui, l: &Layout, p: &Paper) {
        let (t, m, b) = (ui.t, self.m, l.body);
        pane(ui, b, 16.0);
        ui.d.fill(b.inset(1.0), 15.0, t.window.tint.alpha(if t.dark { 0.30 } else { 0.38 }));
        if let Some(e) = &p.text {
            self.text(ui, sheet(l, e.lines().len(), self.cell, ui.d.scale), p, e);
        }
        let y = b.y + 8.0;
        let label = ui.tr(S::GoBack);
        ui.icon_button(id("shut"), Rect::new(b.x + 8.0, y, 32.0, 32.0), Glyph::Left, 14.0, label, act(Wish::Shut));
        let mut right = b.right() - 10.0;
        let changed = p.text.as_ref().is_some_and(Editor::changed);
        if m.rights.can("file.update") {
            let can = (changed && !p.saving).then_some(Wish::Save);
            right = self.pill(ui, (right, y), Some(Glyph::Check), S::PteroSave, Some(t.accent), can) - 8.0;
        }
        let find = Rect::new(right - 200.0, y, 200.0, 32.0);
        if find.x > b.x + 260.0 && p.text.is_some() {
            let what = m.writing.as_ref().filter(|w| w.0 == Writing::Find);
            self.field(ui, find, Writing::Find, "", S::Search);
            if what.is_some() && p.lost {
                ui.d.stroke(find, 16.0, 1.5, Color::hex(RED));
            }
            right = find.x - 8.0;
        }
        let line = Rect::new(b.x + 48.0, y, (right - b.x - 60.0).max(0.0), 32.0);
        let w = ui.d.text(&p.name, BODY_MEDIUM, line, Align::Left, t.text).ceil();
        let state = match (&p.text, p.saving) {
            (None, _) => S::PteroReading,
            (_, true) => S::PteroSaving,
            _ if changed => S::PteroChanged,
            _ => S::PteroSaved,
        };
        let state = ui.tr(state);
        ui.d.text(state, CAPTION, Rect { x: line.x + w + 12.0, w: (line.w - w - 12.0).max(0.0), ..line }, Align::Left, t.text_dim);
        ui.label(id("paper"), line, format!("{} {state}", p.name));
        ui.d.hairline(Rect::new(b.x + 10.0, b.y + 46.0, b.w - 20.0, 0.0), t.hairline);
    }

    fn text(&self, ui: &mut Ui, r: Rect, p: &Paper, e: &Editor) {
        let (t, scale) = (ui.t, ui.d.scale);
        let (w, h) = cell_px(self.cell, scale);
        let (left, top) = ((r.x * scale).round(), (r.y * scale).round());
        let (cols, rows) = ((r.w * scale / w).floor() as usize, (r.h * scale / h).floor() as usize);
        let first = p.top.round() as usize;
        let sel = e.selection();
        let caret = e.column_of(e.caret);
        for (n, line) in e.lines().iter().enumerate().skip(first).take(rows) {
            let y = top + (n - first) as f32 * h;
            if n == e.caret.0 {
                let (x, wide) = (((r.x - 12.0) * scale).round(), ((r.w + 16.0) * scale).round());
                ui.d.block([x, y, wide, h], t.text.alpha(0.05));
            }
            let number = (n + 1).to_string();
            let from = left - (number.len() as f32 + 1.6) * w;
            let dim = t.text.alpha(if n == e.caret.0 { 0.75 } else { 0.32 });
            number.chars().enumerate().for_each(|(i, c)| ui.d.cell(c, 0, ((from + i as f32 * w).round(), y), dim));
            let mut col = 0;
            for (x, c) in line.char_indices() {
                let wide = advance(c, col);
                let picked = sel.is_some_and(|(a, b)| a <= (n, x) && (n, x) < b);
                if col >= p.left && col + wide <= p.left + cols {
                    let at = left + (col - p.left) as f32 * w;
                    if picked {
                        ui.d.block([at, y, wide as f32 * w, h], t.accent.alpha(0.42));
                    }
                    if !c.is_whitespace() && !c.is_control() && width(c) > 0 {
                        ui.d.cell(c, 0, (at, y), if line.trim_start().starts_with(['#', ';']) { t.text_dim } else { t.text });
                    }
                }
                col += wide;
                if col > p.left + cols {
                    break;
                }
            }
            // The end of the line is selected too.
            if sel.is_some_and(|(a, b)| a <= (n, line.len()) && n < b.0) && (p.left..p.left + cols).contains(&col) {
                ui.d.block([left + (col - p.left) as f32 * w, y, (w * 0.5).round(), h], t.accent.alpha(0.42));
            }
            if n == e.caret.0 && self.m.writing.is_none() && (p.left..=p.left + cols).contains(&caret) {
                let x = left + (caret - p.left) as f32 * w;
                let c = if self.front { t.accent } else { t.accent.alpha(0.4) };
                ui.d.block([x, y, (1.6 * scale).round().max(1.0), h], c);
            }
        }
        let all = e.lines().len();
        if all > rows {
            let high = (rows as f32 / all as f32 * r.h).max(28.0);
            let y = r.y + (r.h - high) * (p.top / (all - rows) as f32).clamp(0.0, 1.0);
            ui.d.fill(Rect::new(r.right() + 5.0, y, 4.0, high), 2.0, t.text.alpha(0.28));
        }
    }
}

/// Of one core. Whole: tenths that jump about say nothing.
fn percent(v: f32, l: Lang) -> String {
    let n = if v < 10.0 { decimal(v as f64, l) } else { format!("{v:.0}") };
    if l == Lang::Fr { format!("{n} %") } else { format!("{n}%") }
}

/// Left edge and width of the columns after the name.
fn columns(r: Rect) -> [(f32, f32); 2] {
    let size = 84.0;
    let date = if r.w > 460.0 { 170.0 } else { 0.0 };
    [(r.right() - size - 14.0 - date, date), (r.right() - size - 12.0, size)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_has_its_place_whatever_the_size() {
        for (w, h) in [(1180.0, 760.0), (859.0, 400.0), (420.0, 300.0), (2560.0, 1400.0)] {
            for files in [false, true] {
                let l = layout((w, h), files);
                for r in [l.side, l.list, l.head, l.tiles, l.body, l.line, rows(&l), sheet(&l, 12_000, (8.0, 16.0), 1.5)] {
                    assert!(r.x >= 0.0 && r.y >= 0.0 && r.w >= 0.0 && r.h >= 0.0, "{w}x{h} {l:?}");
                    assert!(r.right() <= w && r.bottom() <= h + 0.5 || r.h <= 1.0, "{w}x{h} {l:?}");
                }
                assert!(l.tiles.bottom() <= l.body.y || l.tiles.h == 0.0);
            }
        }
    }

    #[test]
    fn what_is_carried_goes_where_the_line_shows() {
        let server = |id: &str| Server { id: id.into(), ..Default::default() };
        let racks = Racks::read("server\ta\nserver\tgone\nserver\tb\nopen\tOne\nserver\tc\nfolded\tTwo\nserver\td\nopen\tThree\n");
        let m = Servers { all: ["a", "b", "c", "d"].map(server).into(), racks, ..Default::default() };
        let all: Vec<Line> = m.lines().iter().map(|l| l.0).collect();
        let wanted = [
            Line::Server(0, (None, 0)),
            Line::Server(1, (None, 2)),
            Line::Group(0),
            Line::Server(2, (Some(0), 0)),
            Line::Group(1),
            Line::Group(2),
            Line::Empty(2),
        ];
        assert_eq!(all, wanted);
        let tops: Vec<f32> = m.lines().iter().map(|l| l.1).collect();
        for (y, spot) in [
            (-20.0, (None, 0)),
            (tops[1] - 1.0, (None, 1)),
            (tops[1] + 1.0, (None, 2)),
            // The edge of a group is still outside, its name is not.
            (tops[2] + 2.0, (None, 3)),
            (tops[2] + 20.0, (Some(0), 0)),
            (tops[4] - 3.0, (Some(0), 1)),
            // A folded one takes it in, whatever is above.
            (tops[4] + 20.0, (Some(1), 1)),
            (tops[5] + 2.0, (Some(2), 0)),
            (tops[6] + 9.0, (Some(2), 0)),
            (tops[6] + 500.0, (None, 3)),
        ] {
            assert_eq!(m.spot_at(y).0, spot, "{y}");
        }
        assert_eq!([0.0, tops[2] + 60.0, tops[4] + 20.0, 900.0].map(|y| m.group_at(y).0), [0, 1, 2, 3]);
        assert_eq!(m.spot_at(tops[4] + 20.0).1, Mark::Into(tops[4], HEADER));
    }

    #[test]
    fn only_what_makes_sense_can_be_pressed() {
        let mut m = Servers {
            all: vec![Server { id: "a".into(), ..Default::default() }],
            at: Some(0),
            rights: Rights::all(),
            ..Default::default()
        };
        let on = |m: &Servers| [Power::Start, Power::Restart, Power::Stop, Power::Kill].map(|p| m.may(p));
        assert_eq!(on(&m), [false; 4]);
        for (state, wanted) in [
            (State::Offline, [true, false, false, false]),
            (State::Starting, [false, true, true, true]),
            (State::Running, [false, true, true, true]),
            (State::Stopping, [false, false, false, true]),
        ] {
            m.usage.insert("a".into(), Usage { state: Some(state), ..Default::default() });
            assert_eq!(on(&m), wanted, "{state:?}");
        }
        m.all[0].closed = Some(Closed::Suspended);
        assert_eq!(on(&m), [false; 4]);
        m.all[0].closed = None;
        m.rights = Rights::default();
        assert_eq!(on(&m), [false; 4]);
    }
}
