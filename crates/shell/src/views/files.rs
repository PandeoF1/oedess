//! A folder: where one is, what is next to it, and what it holds.

use std::collections::BTreeSet;
use std::ops::Range;

use oedess_core::calendar::Date;
use oedess_core::color::Color;
use oedess_core::field::Field;
use oedess_core::geom::Rect;
use oedess_core::listing::{self, Item, Sort};
use oedess_core::motion::Spring;
use oedess_core::text::{S, bytes};

use super::frame::STRIP;
use crate::gfx::draw::{Align, IconDraw};
use crate::gfx::glyphs::Glyph;
use crate::gfx::icons::IconId;
use crate::model::{Action, Do};
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, CAPTION_BOLD, Node, Role, STRONG, TITLE, Ui, id};

const SIDE: f32 = 186.0;
const BAR: f32 = 42.0;
const HEAD: f32 = 28.0;
const FOOT: f32 = 26.0;
pub const ROW: f32 = 30.0;
const TILE: (f32, f32) = (116.0, 122.0);
/// Under this width the places on the left are not worth theirs.
const NARROW: f32 = 640.0;

#[derive(Clone, Debug)]
pub struct Place {
    pub label: String,
    pub path: String,
    pub glyph: Glyph,
    /// Used and whole size, for a disk.
    pub room: Option<(u64, u64)>,
}

/// What is being typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Writing {
    Path,
    Filter,
    /// The name of this file.
    Name(usize),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Loading,
    Ready,
    Failed(String),
}

/// One tab.
pub struct Folder {
    /// Empty: the computer itself.
    pub path: String,
    pub state: State,
    pub items: Vec<Item>,
    /// Those in sight, in order.
    pub shown: Vec<usize>,
    pub picked: BTreeSet<usize>,
    /// Where the keyboard is, and where a selection with Shift starts. Both count in `shown`.
    pub lead: usize,
    pub anchor: usize,
    pub scroll: Spring,
    pub sort: Sort,
    pub down: bool,
    pub pictures: bool,
    pub hidden: bool,
    pub filter: String,
    pub writing: Option<(Writing, Field)>,
    /// A rectangle being drawn around files, in the place of the content.
    pub band: Option<((f32, f32), (f32, f32))>,
    pub back: Vec<String>,
    pub forward: Vec<String>,
}

impl Folder {
    pub fn new(path: String) -> Self {
        Self {
            path,
            state: State::Loading,
            items: Vec::new(),
            shown: Vec::new(),
            picked: BTreeSet::new(),
            lead: 0,
            anchor: 0,
            scroll: Spring::new(0.0, 0.14, 1.0),
            sort: Sort::Name,
            down: false,
            pictures: false,
            hidden: false,
            filter: String::new(),
            writing: None,
            band: None,
            back: Vec::new(),
            forward: Vec::new(),
        }
    }

    pub fn title(&self, home: &str) -> String {
        listing::steps(&self.path).last().map_or_else(|| home.to_owned(), |s| s.0.clone())
    }

    /// Sorts and filters again, and forgets what is no longer there.
    pub fn arrange(&mut self) {
        let picked: BTreeSet<String> = self.picked.iter().filter_map(|i| self.items.get(*i)).map(|i| i.name.clone()).collect();
        listing::sort(&mut self.items, self.sort, self.down);
        let wanted = oedess_core::search::fold(self.filter.trim());
        let seen = |i: &Item| (self.hidden || !i.hidden) && (wanted.is_empty() || oedess_core::search::fold(&i.name).contains(&wanted));
        self.shown = (0..self.items.len()).filter(|i| seen(&self.items[*i])).collect();
        self.picked = self.shown.iter().copied().filter(|i| picked.contains(&self.items[*i].name)).collect();
        self.lead = self.lead.min(self.shown.len().saturating_sub(1));
        self.anchor = self.anchor.min(self.lead);
        if let Some((Writing::Name(_), _)) = self.writing {
            self.writing = None;
        }
    }

    pub fn full(&self, i: usize) -> Option<String> {
        let name = &self.items.get(i)?.name;
        Some(if self.path.ends_with('\\') { format!("{}{name}", self.path) } else { format!("{}\\{name}", self.path) })
    }

    pub fn chosen(&self) -> Vec<String> {
        self.shown.iter().filter(|i| self.picked.contains(i)).filter_map(|i| self.full(*i)).collect()
    }

    /// Where the files are in a window of this size.
    pub fn content(&self, size: (f32, f32)) -> Rect {
        let left = if size.0 < NARROW { 12.0 } else { SIDE };
        let top = STRIP + BAR + if self.pictures || self.path.is_empty() { 4.0 } else { HEAD };
        Rect::new(left, top, size.0 - left - 10.0, (size.1 - top - FOOT).max(0.0))
    }

    fn columns(&self, r: Rect) -> usize {
        if self.pictures { (r.w / TILE.0).floor().max(1.0) as usize } else { 1 }
    }

    /// How many places the arrows skip up and down.
    pub fn stride(&self, size: (f32, f32)) -> usize {
        self.columns(self.content(size))
    }

    fn step(&self) -> f32 {
        if self.pictures { TILE.1 } else { ROW }
    }

    /// The place of one of `shown`, scrolled.
    pub fn slot(&self, n: usize, r: Rect) -> Rect {
        let cols = self.columns(r);
        let y = r.y + (n / cols) as f32 * self.step() - self.scroll.value;
        if self.pictures {
            let w = r.w / cols as f32;
            Rect::new(r.x + (n % cols) as f32 * w, y, w, TILE.1).inset(3.0)
        } else {
            Rect::new(r.x, y, r.w, ROW)
        }
    }

    /// Those that show at the moment. Only they cost anything.
    pub fn sight(&self, r: Rect) -> Range<usize> {
        let cols = self.columns(r);
        let row = |v: f32| (v / self.step()).max(0.0) as usize;
        let from = row(self.scroll.value) * cols;
        from.min(self.shown.len())..((row(self.scroll.value + r.h) + 1) * cols).min(self.shown.len())
    }

    /// How far down one can go.
    pub fn depth(&self, r: Rect) -> f32 {
        let rows = self.shown.len().div_ceil(self.columns(r)) as f32;
        (rows * self.step() - r.h + 6.0).max(0.0)
    }

    pub fn scroll_by(&mut self, d: f32, r: Rect) {
        self.scroll.target = (self.scroll.target + d).clamp(0.0, self.depth(r));
    }

    /// Brings the one the keyboard is on into sight.
    pub fn follow(&mut self, r: Rect) {
        let y = (self.lead / self.columns(r)) as f32 * self.step();
        let low = y + self.step() - r.h;
        self.scroll.target = self.scroll.target.clamp(low.min(y).max(0.0), y).min(self.depth(r));
    }
}

pub struct FilesView<'a> {
    pub folder: &'a Folder,
    pub places: &'a [Place],
    pub icon: &'a dyn Fn(&Folder, &Item) -> Option<IconId>,
    pub today: Date,
    /// From the time of nowhere to that of here.
    pub local: fn(i64) -> i64,
    /// These have been cut, and wait to be pasted.
    pub cut: &'a [String],
}

fn act(d: Do) -> Action {
    Action::Suite(d)
}

fn hue(p: &Place, ui: &Ui) -> Color {
    if p.room.is_some() { ui.t.text } else { ui.t.accent.mix(ui.t.text.alpha(1.0), 0.25) }
}

impl FilesView<'_> {
    pub fn draw(&self, ui: &mut Ui, size: (f32, f32)) {
        let r = self.folder.content(size);
        // The files first: what scrolls out goes under the rest, which is drawn with the glass around it.
        if self.folder.path.is_empty() {
            self.home(ui, r);
        } else {
            self.files(ui, r);
        }
        self.bar(ui, size);
        if r.x == SIDE {
            self.side(ui, size);
        }
        if !self.folder.path.is_empty() {
            self.foot(ui, r, size);
        }
    }

    /// Back, forward, up; the path; what to look for.
    fn bar(&self, ui: &mut Ui, size: (f32, f32)) {
        let (t, f) = (ui.t, self.folder);
        let y = STRIP + 2.0;
        let up = listing::above(&f.path);
        let buttons = [
            (Glyph::Left, S::GoBack, Do::Travel(-1), !f.back.is_empty()),
            (Glyph::Right, S::GoForward, Do::Travel(1), !f.forward.is_empty()),
            (Glyph::Up, S::GoUp, Do::Up, up.is_some() || !f.path.is_empty()),
        ];
        let mut x = 12.0;
        for (g, s, d, on) in buttons {
            let r = Rect::new(x, y + 2.0, 30.0, 30.0);
            x += 32.0;
            if on {
                let label = ui.tr(s);
                ui.icon_button(id(("go", x as i32)), r, g, 15.0, label, act(d));
            } else {
                ui.d.glyph(g, r.inset(7.5), t.text.alpha(0.25));
            }
        }
        let find = (size.0 * 0.22).clamp(110.0, 220.0);
        let toggle = Rect::new(size.0 - 44.0, y + 2.0, 30.0, 30.0);
        let wide = if f.path.is_empty() { size.0 - x - 18.0 } else { toggle.x - find - 16.0 - x - 6.0 };
        self.path(ui, Rect::new(x + 6.0, y + 1.0, wide, 32.0));
        if f.path.is_empty() {
            return;
        }
        let r = Rect::new(toggle.x - find - 8.0, y + 1.0, find, 32.0);
        let label = ui.tr(S::Search);
        let touch = ui.node(field(id("filter"), r, label, act(Do::Filter)));
        ui.d.fill(r, 16.0, t.card);
        ui.wash(r, 16.0, touch, t.text);
        ui.d.glyph(Glyph::Search, Rect::new(r.x + 11.0, r.y + 9.0, 14.0, 14.0), t.text_dim);
        let line = Rect::new(r.x + 32.0, r.y, r.w - 44.0, r.h);
        match &f.writing {
            Some((Writing::Filter, w)) => {
                ui.d.stroke(r, 16.0, 1.5, t.accent);
                ui.writing(w, BODY, line, t.text);
            }
            _ if f.filter.is_empty() => drop(ui.d.text(label, BODY, line, Align::Left, t.text_dim)),
            _ => drop(ui.d.text(&f.filter, BODY, line, Align::Left, t.text)),
        }
        ui.focus_ring(id("filter"), r, 16.0);
        let (g, s) = if f.pictures { (Glyph::Rows, S::AsRows) } else { (Glyph::Grid, S::AsPictures) };
        let label = ui.tr(s);
        ui.icon_button(id("pictures"), toggle, g, 15.0, label, act(Do::Pictures(!f.pictures)));
    }

    fn path(&self, ui: &mut Ui, r: Rect) {
        let (t, f) = (ui.t, self.folder);
        let label = ui.tr(S::PathOf);
        ui.node(field(id("path"), r, label, act(Do::EditPath)));
        ui.d.fill(r, 16.0, t.card);
        let line = r.inset_xy(14.0, 0.0);
        if let Some((Writing::Path, w)) = &f.writing {
            ui.d.stroke(r, 16.0, 1.5, t.accent);
            return ui.writing(w, BODY, line, t.text);
        }
        let mut steps = listing::steps(&f.path);
        steps.insert(0, (ui.tr(S::Computer).to_owned(), String::new()));
        // The end of the path matters most: what does not fit goes from the start.
        let widths: Vec<f32> = steps.iter().map(|s| ui.d.measure(&s.0, BODY_MEDIUM, 220.0) + 14.0).collect();
        let mut first = 0;
        while first + 1 < steps.len() && widths[first..].iter().map(|w| w + 14.0).sum::<f32>() > line.w {
            first += 1;
        }
        let mut x = line.x - 6.0;
        for (i, (name, to)) in steps.iter().enumerate().skip(first) {
            let last = i + 1 == steps.len();
            let c = Rect::new(x, r.y + 3.0, widths[i].min(line.right() + 6.0 - x), r.h - 6.0);
            let nid = id(("step", i));
            let touch = ui.button(nid, c, name, act(Do::Go(to.clone())));
            ui.wash(c, 13.0, touch, t.text);
            let ink = if last { t.text } else { t.text_dim };
            ui.d.text(name, if last { BODY_MEDIUM } else { BODY }, c.inset_xy(6.0, 0.0), Align::Left, ink);
            ui.focus_ring(nid, c, 13.0);
            x = c.right();
            if !last {
                ui.d.glyph(Glyph::Right, Rect::new(x + 2.0, r.y + 11.0, 10.0, 10.0), t.text.alpha(0.35));
                x += 14.0;
            }
        }
    }

    fn side(&self, ui: &mut Ui, size: (f32, f32)) {
        let t = ui.t;
        let mut y = STRIP + BAR + 6.0;
        let computer = ui.tr(S::Computer).to_owned();
        let home = Place { label: computer, path: String::new(), glyph: Glyph::Screen, room: None };
        for (i, p) in std::iter::once(&home).chain(self.places).enumerate() {
            if i > 0 && p.room.is_some() && self.places[..i - 1].iter().all(|p| p.room.is_none()) {
                y += 10.0;
                ui.d.hairline(Rect::new(24.0, y - 5.0, SIDE - 48.0, 0.0), t.hairline);
            }
            let r = Rect::new(10.0, y, SIDE - 22.0, 30.0);
            y += 32.0;
            if r.bottom() > size.1 - 6.0 {
                break;
            }
            let on = p.path.eq_ignore_ascii_case(&self.folder.path);
            let nid = id(("place", i));
            let touch = ui.button(nid, r, &p.label, act(Do::Go(p.path.clone())));
            if on {
                ui.d.fill(r, 9.0, t.text.alpha(if t.dark { 0.13 } else { 0.10 }));
            } else {
                ui.wash(r, 9.0, touch, t.text);
            }
            let c = hue(p, ui);
            ui.d.glyph(p.glyph, Rect::new(r.x + 9.0, r.y + 7.0, 16.0, 16.0), c);
            ui.d.text(&p.label, if on { BODY_MEDIUM } else { BODY }, Rect::new(r.x + 34.0, r.y, r.w - 42.0, r.h), Align::Left, t.text);
            ui.focus_ring(nid, r, 9.0);
        }
    }

    /// The computer: its folders and its disks.
    fn home(&self, ui: &mut Ui, r: Rect) {
        let t = ui.t;
        let mut y = r.y + 8.0;
        for disks in [false, true] {
            let all: Vec<&Place> = self.places.iter().filter(|p| p.room.is_some() == disks).collect();
            if all.is_empty() {
                continue;
            }
            let head = ui.tr(if disks { S::Disks } else { S::Folders });
            ui.d.text(head, STRONG, Rect::new(r.x + 8.0, y, r.w, 22.0), Align::Left, t.text_dim);
            y += 30.0;
            let cols = (r.w / 220.0).floor().max(1.0);
            let (w, h) = (r.w / cols, if disks { 82.0 } else { 62.0 });
            for (i, p) in all.iter().enumerate() {
                let c = Rect::new(r.x + (i as f32 % cols) * w, y + (i as f32 / cols).floor() * h, w, h).inset(4.0);
                let nid = id(("card", &p.path));
                let touch = ui.button(nid, c, &p.label, act(Do::Go(p.path.clone())));
                ui.d.fill(c, 14.0, t.card);
                ui.wash(c, 14.0, touch, t.text);
                let ink = hue(p, ui);
                ui.d.glyph(p.glyph, Rect::new(c.x + 14.0, c.y + 14.0, 24.0, 24.0), ink);
                let line = Rect::new(c.x + 52.0, c.y + if disks { 8.0 } else { 0.0 }, c.w - 62.0, if disks { 20.0 } else { c.h });
                ui.d.text(&p.label, BODY_MEDIUM, line, Align::Left, t.text);
                if let Some((used, whole)) = p.room {
                    let k = used as f32 / whole.max(1) as f32;
                    let free = ui.tr(S::FreeOf).replace("{}", &bytes(whole - used, ui.lang)).replace("{all}", &bytes(whole, ui.lang));
                    ui.d.text(&free, CAPTION, Rect { y: line.y + 19.0, h: 16.0, ..line }, Align::Left, t.text_dim);
                    let track = Rect::new(c.x + 14.0, c.bottom() - 16.0, c.w - 28.0, 5.0);
                    ui.d.fill(track, 2.5, t.track);
                    let full = if k > 0.9 { Color::hex(0xe5484d) } else { t.accent };
                    ui.d.fill(Rect { w: (track.w * k).max(5.0), ..track }, 2.5, full);
                }
                ui.focus_ring(nid, c, 14.0);
            }
            y += (all.len() as f32 / cols).ceil() * h + 14.0;
        }
    }

    /// Left edge and width of the columns after the name.
    fn columns(r: Rect) -> [(f32, f32); 2] {
        let size = 84.0;
        let date = if r.w > 460.0 { 170.0 } else { 0.0 };
        [(r.right() - size - 14.0 - date, date), (r.right() - size - 8.0, size)]
    }

    fn files(&self, ui: &mut Ui, r: Rect) {
        let (t, f) = (ui.t, self.folder);
        let message = match &f.state {
            State::Failed(why) => Some((ui.tr(S::CannotOpen), why.as_str())),
            State::Loading if f.items.is_empty() => Some(("", "")),
            _ if f.shown.is_empty() => Some((ui.tr(if f.filter.is_empty() { S::EmptyFolder } else { S::NothingFound }), "")),
            _ => None,
        };
        if let Some((title, why)) = message {
            let at = Rect::new(r.x, r.y + r.h * 0.36, r.w, 28.0);
            ui.d.text(title, TITLE, at, Align::Center, t.text_dim);
            ui.d.text(why, BODY, at.translate(0.0, 30.0), Align::Center, t.text_dim);
            if !title.is_empty() {
                ui.label(id("message"), at, format!("{title} {why}"));
            }
            return;
        }
        for n in f.sight(r) {
            self.file(ui, n, r);
        }
        if let Some((a, b)) = f.band {
            let b = Rect::new(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs());
            ui.d.fill(b, 3.0, t.accent.alpha(0.18));
            ui.d.stroke(b, 3.0, 1.0, t.accent.alpha(0.8));
        }
        let depth = f.depth(r);
        if depth > 0.0 {
            let h = (r.h * r.h / (r.h + depth)).max(28.0);
            let y = r.y + (r.h - h) * (f.scroll.value / depth).clamp(0.0, 1.0);
            ui.d.fill(Rect::new(r.right() + 2.0, y, 4.0, h), 2.0, t.text.alpha(0.28));
        }
    }

    fn file(&self, ui: &mut Ui, n: usize, r: Rect) {
        let (t, f) = (ui.t, self.folder);
        let i = f.shown[n];
        let item = &f.items[i];
        let slot = f.slot(n, r);
        // Half a row at either end: it fades instead of running over what is there.
        let over = (r.y - slot.y).max(slot.bottom() - r.bottom()).max(0.0) / slot.h;
        if over > 0.75 {
            return;
        }
        let nid = id(("file", &item.name));
        // Only the part that shows can be clicked.
        let top = slot.y.max(r.y);
        let reach = Rect { y: top, h: slot.bottom().min(r.bottom()) - top, ..slot };
        let on = f.picked.contains(&i);
        let touch = ui.node(Node {
            id: nid,
            rect: reach,
            role: Role::Choice,
            label: item.name.clone(),
            action: Some(act(Do::Pick(n))),
            alt: None,
            checked: Some(on),
            range: None,
        });
        let was = ui.d.opacity;
        let gone = f.full(i).is_some_and(|p| self.cut.contains(&p));
        ui.d.opacity *= (1.0 - over * 1.34).max(0.0) * if gone || item.hidden { 0.5 } else { 1.0 };
        let body = if f.pictures { slot } else { slot.inset_xy(2.0, 1.0) };
        if on {
            ui.d.fill(body, 8.0, t.accent.alpha(0.38));
        } else {
            ui.wash(body, 8.0, touch, t.text);
        }
        let side = if f.pictures { 72.0 } else { 20.0 };
        let at = if f.pictures {
            Rect::new(slot.x + (slot.w - side) * 0.5, slot.y + 8.0, side, side)
        } else {
            Rect::new(slot.x + 10.0, slot.y + (ROW - side) * 0.5, side, side)
        };
        self.face(ui, item, at);
        let (style, name) = (BODY, item.name.as_str());
        let columns = Self::columns(r);
        let line = if f.pictures {
            Rect::new(slot.x + 4.0, slot.y + 84.0, slot.w - 8.0, 26.0)
        } else {
            Rect::new(slot.x + 40.0, slot.y, columns[0].0 - slot.x - 52.0, slot.h)
        };
        match &f.writing {
            Some((Writing::Name(at), w)) if *at == i => {
                let b = line.inset_xy(-5.0, 3.0);
                ui.d.fill(b, 6.0, t.panel.tint.alpha(0.95));
                ui.d.stroke(b, 6.0, 1.5, t.accent);
                ui.writing(w, style, line, t.text);
            }
            _ => drop(ui.d.text(name, style, line, if f.pictures { Align::Center } else { Align::Left }, t.text)),
        }
        if !f.pictures {
            let [(dx, dw), (sx, sw)] = columns;
            if dw > 0.0 {
                let when = listing::when((self.local)(item.modified), self.today, ui.lang);
                ui.d.text(&when, CAPTION, Rect::new(dx, slot.y, dw, slot.h), Align::Left, t.text_dim);
            }
            if !item.folder {
                ui.d.text(&bytes(item.size, ui.lang), CAPTION, Rect::new(sx, slot.y, sw, slot.h), Align::Right, t.text_dim);
            }
        }
        if ui.input.keyboard && n == f.lead {
            ui.d.stroke(body, 8.0, 1.5, t.accent);
        }
        ui.d.opacity = was;
    }

    fn face(&self, ui: &mut Ui, item: &Item, r: Rect) {
        let t = ui.t;
        if item.folder {
            let c = t.accent.mix(Color::WHITE, 0.18);
            return ui.d.glyph(Glyph::Folder, r.inset(-r.w * 0.06), c);
        }
        match (self.icon)(self.folder, item) {
            Some(icon) => {
                let rect = ui.d.snap(r);
                ui.d.icon(IconDraw { id: icon, rect, radius: 0.0, glyph: 0.0, ink: Color::WHITE, opacity: 1.0 });
            }
            None => ui.d.glyph(Glyph::Note, r.inset(r.w * 0.06), t.text.alpha(0.35)),
        }
    }

    /// The names of the columns, and how much there is.
    fn foot(&self, ui: &mut Ui, r: Rect, size: (f32, f32)) {
        let (t, f) = (ui.t, self.folder);
        if !f.pictures {
            let [(dx, dw), (sx, sw)] = Self::columns(r);
            let y = r.y - HEAD + 2.0;
            let heads = [
                (S::Name, Sort::Name, Rect::new(r.x + 6.0, y, dx - r.x - 20.0, 22.0), Align::Left),
                (S::Modified, Sort::Modified, Rect::new(dx - 6.0, y, dw, 22.0), Align::Left),
                (S::SizeOf, Sort::Size, Rect::new(sx, y, sw + 6.0, 22.0), Align::Right),
            ];
            for (s, sort, h, align) in heads.into_iter().filter(|h| h.2.w > 20.0) {
                let label = ui.tr(s);
                let nid = id(("sort", sort));
                let touch = ui.button(nid, h, label, act(Do::Sort(sort)));
                ui.wash(h, 7.0, touch, t.text);
                let on = f.sort == sort;
                let ink = if on { t.text } else { t.text_dim };
                let w = ui.d.text(label, if on { CAPTION_BOLD } else { CAPTION }, h.inset_xy(6.0, 0.0), align, ink);
                if on {
                    let x = if align == Align::Left { h.x + 10.0 + w } else { h.right() - w - 20.0 };
                    ui.d.glyph(if f.down { Glyph::Down } else { Glyph::Up }, Rect::new(x, h.y + 6.0, 10.0, 10.0), ink);
                }
                ui.focus_ring(nid, h, 7.0);
            }
            ui.d.hairline(Rect::new(r.x + 6.0, r.y - 2.0, r.w - 12.0, 0.0), t.hairline);
        }
        let weight = f.picked.iter().filter_map(|i| f.items.get(*i)).map(|i| i.size).sum();
        let text = listing::summary(f.shown.len(), f.picked.len(), weight, ui.lang);
        let line = Rect::new(r.x + 12.0, size.1 - FOOT, r.w - 24.0, FOOT - 2.0);
        ui.d.text(&text, CAPTION, line, Align::Left, t.text_dim);
        ui.label(id("summary"), line, text);
    }
}

fn field(id: u64, rect: Rect, label: &str, action: Action) -> Node {
    Node { id, rect, role: Role::Field, label: label.into(), action: Some(action), alt: None, checked: None, range: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(n: usize) -> Folder {
        let mut f = Folder::new("C:\\x".into());
        f.items = (0..n).map(|i| Item { name: format!("{i}.txt"), ..Default::default() }).collect();
        f.arrange();
        f
    }

    #[test]
    fn only_what_shows_is_drawn() {
        let mut f = folder(100_000);
        let r = f.content((1000.0, 700.0));
        assert!(f.sight(r).len() < 30);
        f.scroll_by(1e9, r);
        f.scroll.jump(f.scroll.target);
        assert_eq!(f.sight(r).end, 100_000);
        assert!(f.slot(99_999, r).bottom() <= r.bottom());
    }

    #[test]
    fn the_keyboard_stays_in_sight() {
        let mut f = folder(500);
        let r = f.content((1000.0, 700.0));
        for pictures in [false, true] {
            f.pictures = pictures;
            for lead in [499, 250, 251, 0] {
                f.lead = lead;
                f.follow(r);
                f.scroll.jump(f.scroll.target);
                let s = f.slot(lead, r);
                assert!(s.y >= r.y - 1.0 && s.bottom() <= r.bottom() + 1.0, "{lead} {s:?} {r:?}");
            }
        }
    }

    #[test]
    fn a_selection_survives_a_new_reading() {
        let mut f = folder(20);
        f.picked = [3, 4].into();
        let names = |f: &Folder| f.chosen();
        let before = names(&f);
        f.items.remove(0);
        f.items.push(Item { name: "0a".into(), ..Default::default() });
        // The numbers mean other files now: they are matched by name before the list is replaced.
        f.picked = f.picked.iter().map(|i| i - 1).collect();
        f.sort = Sort::Size;
        f.down = true;
        f.arrange();
        assert_eq!(names(&f).len(), before.len());
        assert!(names(&f).iter().all(|n| before.contains(n)));
    }
}
