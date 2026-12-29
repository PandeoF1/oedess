//! The desktop, under every window: cards, and the files Windows would show there, wherever they were put.

use oedess_core::color::Color;
use oedess_core::config::{IconLook, Widget};
use oedess_core::geom::Rect;
use oedess_core::motion::Spring;
use oedess_core::style::Optics;

use super::dock::draw_icon;
use super::widgets;
use crate::gfx::atlas::{TextStyle, Weight};
use crate::gfx::draw::{GlassSpec, IconDraw};
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, DeskFile, FileOp, Model};
use crate::ui::{Node, Role, Ui, id};

const CELL: (f32, f32) = (96.0, 104.0);
const ICON: f32 = 50.0;
/// Between the cards and the edges.
const EDGE: f32 = 18.0;
const NAME: TextStyle = TextStyle::new(12.0, Weight::Medium);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Thing {
    Widget(Widget),
    /// Index into the files of the model.
    File(usize),
}

pub struct Spot {
    pub key: String,
    pub what: Thing,
    pub rect: Rect,
}

/// What the user holds: one card, or some files.
pub struct Carry {
    pub keys: Vec<String>,
    /// The pointer, when it took them and now.
    from: (f32, f32),
    at: (f32, f32),
    /// It comes from another monitor, and has left no place on this one.
    guest: bool,
}

/// What the desktop of a monitor knows of a file or a card. `None`: it belongs on another one. Then its place, if it has one.
pub type Here<'a> = &'a dyn Fn(&str) -> Option<Option<(f32, f32)>>;

/// The rectangle that selects: a sheet of glass pulled out by a corner, that runs back into a drop when it is let go.
pub struct Band {
    from: (f32, f32),
    /// The pointer. The corner of the glass is on a spring behind it.
    to: (f32, f32),
    corner: (Spring, Spring),
    /// 1 while it is held, then down to 0.
    life: Spring,
}

impl Band {
    /// Across, once it is no more than a drop.
    const DROP: f32 = 30.0;

    pub fn new(from: (f32, f32), to: (f32, f32)) -> Self {
        let mut me = Self {
            from,
            to,
            corner: (Spring::new(from.0, 0.24, 0.62), Spring::new(from.1, 0.24, 0.62)),
            life: Spring::new(1.0, 0.34, 1.0),
        };
        me.pull(to);
        me
    }

    pub fn pull(&mut self, to: (f32, f32)) {
        self.to = to;
        (self.corner.0.target, self.corner.1.target) = to;
    }

    /// What is drawn, and the radius of its corners.
    fn shape(&self) -> (Rect, f32) {
        let k = self.life.value.clamp(0.0, 1.0);
        let r = between(self.from, (self.corner.0.value, self.corner.1.value));
        let half = Self::DROP * 0.5;
        let mix = |drop: f32, whole: f32| drop + (whole - drop) * k;
        let r = Rect::new(mix(self.to.0 - half, r.x), mix(self.to.1 - half, r.y), mix(Self::DROP, r.w), mix(Self::DROP, r.h));
        (r, mix(half, 16.0).min(r.w.min(r.h) * 0.5))
    }
}

/// The card in the hand of the user is made of glass too, and so is what selects: it is drawn last, over a picture of all the rest.
#[derive(Clone, Copy, PartialEq)]
pub enum Layer {
    Lying,
    Held,
}

#[derive(Default)]
pub struct DeskView {
    pub spots: Vec<Spot>,
    pub carry: Option<Carry>,
    pub band: Option<Band>,
    area: Rect,
}

fn between(a: (f32, f32), b: (f32, f32)) -> Rect {
    Rect::new(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs())
}

fn overlap(a: &Rect, b: &Rect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

impl DeskView {
    /// Gives everything its place: the one it was put in, or the first free one. Files fill columns from the left, cards from the
    /// right. `area` is what the bar and the dock leave.
    pub fn arrange(&mut self, items: &[Widget], files: &[DeskFile], here: Here, area: Rect) {
        self.area = area;
        self.spots.clear();
        let keep = |r: Rect| {
            let x = r.x.clamp(area.x, (area.right() - r.w).max(area.x));
            let y = r.y.clamp(area.y, (area.bottom() - r.h).max(area.y));
            Rect { x, y, ..r }
        };
        let mut waiting = Vec::new();
        let cards = items.iter().map(|w| (w.key().to_owned(), Thing::Widget(*w), widgets::size(*w)));
        for (key, what, (w, h)) in cards {
            match here(&key).flatten() {
                Some((x, y)) => self.spots.push(Spot { key, what, rect: keep(Rect::new(x, y, w, h)) }),
                None => waiting.push((key, what, w, h)),
            }
        }
        // Rows from the top right corner, that leave the files their side of the screen.
        let step = widgets::UNIT + widgets::GAP;
        let (right, top) = (area.right() - EDGE, area.y + EDGE);
        let columns = ((area.w * 0.62 / step) as usize).clamp(2, 6);
        for (key, what, w, h) in waiting {
            let wide = if w > widgets::UNIT { 2 } else { 1 };
            let at = |i: usize| {
                let (row, column) = (i / columns, i % columns);
                (column + wide <= columns).then(|| Rect::new(right - column as f32 * step - w, top + row as f32 * step, w, h))
            };
            let free = |r: &Rect| r.bottom() <= area.bottom() && !self.spots.iter().any(|s| overlap(&s.rect, r));
            let rect = (0..columns * 20).filter_map(at).find(free).unwrap_or(keep(Rect::new(right - w, top, w, h)));
            self.spots.push(Spot { key, what, rect });
        }

        let (mut crowded, mut waiting) = (Vec::new(), Vec::new());
        for (i, f) in files.iter().enumerate() {
            let Some(place) = here(&f.path) else { continue };
            let spot = |rect| Spot { key: f.path.clone(), what: Thing::File(i), rect };
            match place.map(|(x, y)| keep(self.cell(x, y))) {
                Some(r) if !self.spots.iter().any(|s| matches!(s.what, Thing::File(_)) && overlap(&s.rect, &r)) => self.spots.push(spot(r)),
                Some(r) => crowded.push((i, r)),
                None => waiting.push(i),
            }
        }
        // Two in one place: the second stays as near as it can.
        for (i, r) in crowded {
            match self.free_cell(r.x, r.y, &[]) {
                Some(rect) => self.spots.push(Spot { key: files[i].path.clone(), what: Thing::File(i), rect }),
                None => waiting.push(i),
            }
        }
        let rows = ((area.h - 12.0) / CELL.1).floor().max(1.0) as usize;
        let columns = ((area.w - 12.0) / CELL.0).floor().max(1.0) as usize;
        let mut free = (0..rows * columns)
            .map(|i| Rect::new(area.x + 6.0 + (i / rows) as f32 * CELL.0, area.y + 6.0 + (i % rows) as f32 * CELL.1, CELL.0, CELL.1));
        for i in waiting {
            // More than the screen can hold: the folder still has them all.
            let Some(rect) = free.find(|r| !self.spots.iter().any(|s| overlap(&s.rect, r))) else { break };
            self.spots.push(Spot { key: files[i].path.clone(), what: Thing::File(i), rect });
        }
    }

    /// The place of the grid nearest to a corner.
    fn cell(&self, x: f32, y: f32) -> Rect {
        let near = |v: f32, from: f32, step: f32| from + 6.0 + ((v - from - 6.0) / step).round().max(0.0) * step;
        Rect::new(near(x, self.area.x, CELL.0), near(y, self.area.y, CELL.1), CELL.0, CELL.1)
    }

    pub fn empty(&self) -> bool {
        self.spots.is_empty()
    }

    pub fn holds(&self, key: &str) -> bool {
        self.spots.iter().any(|s| s.key == key)
    }

    /// Where the files are, those that are held aside.
    pub fn lying(&self) -> Vec<(String, (f32, f32))> {
        let held = |k: &String| self.carry.as_ref().is_some_and(|c| c.keys.contains(k));
        let files = self.spots.iter().filter(|s| matches!(s.what, Thing::File(_)) && !held(&s.key));
        files.map(|s| (s.key.clone(), (s.rect.x, s.rect.y))).collect()
    }

    /// Hands over what is held, for the desktop of another monitor. Each with its distance from the pointer.
    pub fn give(&mut self) -> Vec<(String, (f32, f32))> {
        let Some(c) = self.carry.take() else { return Vec::new() };
        let held = self.spots.iter().filter(|s| c.keys.contains(&s.key));
        let all = held.map(|s| (s.key.clone(), (s.rect.x - c.from.0, s.rect.y - c.from.1))).collect();
        self.spots.retain(|s| !c.keys.contains(&s.key));
        all
    }

    /// The other side of that: they are in the hand of the user, which is `at`.
    pub fn take(&mut self, held: Vec<(String, (f32, f32))>, files: &[DeskFile], at: (f32, f32)) {
        for (key, (dx, dy)) in &held {
            if let Some(i) = files.iter().position(|f| f.path == *key) {
                let rect = Rect::new(at.0 + dx, at.1 + dy, CELL.0, CELL.1);
                self.spots.push(Spot { key: key.clone(), what: Thing::File(i), rect });
            }
        }
        self.carry = Some(Carry { keys: held.into_iter().map(|h| h.0).collect(), from: at, at, guest: true });
    }

    pub fn hit(&self, at: (f32, f32)) -> Option<&Spot> {
        self.spots.iter().find(|s| s.rect.contains(at.0, at.1))
    }

    /// Takes what is there. A file that is `picked` brings the others along.
    pub fn grab(&mut self, from: (f32, f32), at: (f32, f32), picked: &[String]) {
        self.carry = self.hit(from).map(|s| {
            let along = matches!(s.what, Thing::File(_)) && picked.contains(&s.key);
            Carry { keys: if along { picked.to_vec() } else { vec![s.key.clone()] }, from, at, guest: false }
        });
    }

    /// The paths of the files that are held.
    pub fn carried_files(&self) -> Vec<String> {
        let keys = self.carry.iter().flat_map(|c| &c.keys);
        keys.filter(|k| self.spots.iter().any(|s| s.key == **k && matches!(s.what, Thing::File(_)))).cloned().collect()
    }

    /// Where the card in the hand of the user is, if it is one.
    pub fn held_card(&self) -> Option<Rect> {
        let c = self.carry.as_ref()?;
        let s = self.spots.iter().find(|s| s.key == c.keys[0] && matches!(s.what, Thing::Widget(_)))?;
        Some(s.rect.translate(c.at.0 - c.from.0, c.at.1 - c.from.1))
    }

    /// What floats over all the rest, if something does.
    pub fn floating(&self) -> Option<Rect> {
        self.held_card().or_else(|| self.band.as_ref().map(|b| b.shape().0))
    }

    /// Moves the rectangle that selects by `dt` seconds. `held`: the button is still down. Returns whether it goes on by itself.
    pub fn advance(&mut self, dt: f32, still: bool, held: bool) -> bool {
        let Some(b) = &mut self.band else { return false };
        b.life.target = held as u8 as f32;
        if still {
            for s in [&mut b.corner.0, &mut b.corner.1, &mut b.life] {
                s.jump(s.target);
            }
        }
        let moving = b.corner.0.step(dt) | b.corner.1.step(dt) | b.life.step(dt);
        // The end of the spring is long, and there is nothing left to see.
        if !held && b.life.value < 0.02 {
            self.band = None;
            return false;
        }
        moving
    }

    /// Shows it as it is on its way out, for a picture of it.
    pub fn let_go(&mut self, life: f32) {
        self.band.iter_mut().for_each(|b| b.life.jump(life));
    }

    /// The folder what is held would fall into.
    pub fn under<'a>(&self, files: &'a [DeskFile]) -> Option<&'a DeskFile> {
        let c = self.carry.as_ref().filter(|_| self.held_card().is_none())?;
        self.spots.iter().filter(|s| !c.keys.contains(&s.key)).find_map(|s| match s.what {
            // Its middle: around it, the two trade places.
            Thing::File(i) if s.rect.inset_xy(20.0, 18.0).contains(c.at.0, c.at.1) => files.get(i).filter(|f| f.folder),
            _ => None,
        })
    }

    /// The files under the rectangle that selects.
    pub fn banded(&self) -> Vec<String> {
        let Some(b) = &self.band else { return Vec::new() };
        let r = between(b.from, b.to);
        let touched = |s: &&Spot| matches!(s.what, Thing::File(_)) && overlap(&s.rect.inset_xy(16.0, 8.0), &r);
        self.spots.iter().filter(touched).map(|s| s.key.clone()).collect()
    }

    /// The file one gets to from `key` with an arrow of the keyboard.
    pub fn next(&self, key: Option<&String>, (dx, dy): (f32, f32)) -> Option<&str> {
        let files = || self.spots.iter().filter(|s| matches!(s.what, Thing::File(_)));
        let Some(from) = files().find(|s| Some(&s.key) == key) else {
            return files().min_by(|a, b| (a.rect.x + a.rect.y).total_cmp(&(b.rect.x + b.rect.y))).map(|s| s.key.as_str());
        };
        let far = |s: &&Spot| {
            let (x, y) = (s.rect.x - from.rect.x, s.rect.y - from.rect.y);
            let ahead = x * dx + y * dy;
            // Straight ahead first, then whatever is least aside.
            (ahead > 1.0).then_some(ahead + 3.0 * (x * dy + y * dx).abs())
        };
        files().filter_map(|s| Some((far(&s)?, s))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|s| s.1.key.as_str())
    }

    pub fn carry_to(&mut self, to: (f32, f32)) {
        if let Some(c) = &mut self.carry {
            c.at = to;
        }
    }

    /// Lets go of what is carried, and returns where everything is from now on. All of it: what has never been moved must not
    /// close ranks when its neighbour leaves.
    pub fn drop(&mut self) -> Vec<(String, (f32, f32))> {
        let Some(c) = self.carry.take() else { return Vec::new() };
        let held: Vec<usize> = (0..self.spots.len()).filter(|i| c.keys.contains(&self.spots[*i].key)).collect();
        let Some(&i) = held.first() else { return Vec::new() };
        let old = self.spots[i].rect;
        let (dx, dy) = (c.at.0 - c.from.0, c.at.1 - c.from.1);
        let (x, y) = (old.x + dx, old.y + dy);
        if held.len() > 1 || c.guest {
            // Together, each in the nearest place that is free.
            for (n, &i) in held.iter().enumerate() {
                let r = self.spots[i].rect;
                let to = self.free_cell(r.x + dx, r.y + dy, &held[n..]);
                self.spots[i].rect = to.unwrap_or(r);
            }
        } else if let Thing::File(_) = self.spots[i].what {
            let to = self.cell(x, y);
            // Whoever was there takes the place that has just been left.
            if let Some(o) = self.spots.iter_mut().find(|s| matches!(s.what, Thing::File(_)) && s.key != c.keys[0] && overlap(&s.rect, &to))
            {
                (o.rect.x, o.rect.y) = (old.x, old.y);
            }
            self.spots[i].rect = to;
        } else {
            // In steps counted from where the first card goes, for the others to line up with it.
            let near = |v: f32, from: f32| from + ((v - from) / 10.0).round() * 10.0;
            let x = near(x + old.w, self.area.right() - EDGE) - old.w;
            self.spots[i].rect = self.beside(i, Rect { x, y: near(y, self.area.y + EDGE), ..old }).unwrap_or(old);
        }
        let moved = c.keys[0].clone();
        let all = self.spots.iter().filter(|s| matches!(s.what, Thing::File(_)) || s.key == moved);
        all.map(|s| (s.key.clone(), (s.rect.x, s.rect.y))).collect()
    }

    /// The place of the grid nearest to a corner that no file has, those in `but` aside.
    fn free_cell(&self, x: f32, y: f32, but: &[usize]) -> Option<Rect> {
        let a = self.area;
        let (rows, columns) = (((a.h - 12.0) / CELL.1).floor().max(1.0) as usize, ((a.w - 12.0) / CELL.0).floor().max(1.0) as usize);
        let free = |r: &Rect| {
            let taken = |(i, s): (usize, &Spot)| !but.contains(&i) && matches!(s.what, Thing::File(_)) && overlap(&s.rect, r);
            !self.spots.iter().enumerate().any(taken)
        };
        (0..rows * columns)
            .map(|i| Rect::new(a.x + 6.0 + (i / rows) as f32 * CELL.0, a.y + 6.0 + (i % rows) as f32 * CELL.1, CELL.0, CELL.1))
            .filter(free)
            .min_by(|a, b| (a.x - x).hypot(a.y - y).total_cmp(&(b.x - x).hypot(b.y - y)))
    }

    /// Where card `i` can stay when it is let go at `r`: there, or else as near as its neighbours allow, against one of them.
    fn beside(&self, i: usize, r: Rect) -> Option<Rect> {
        let a = self.area;
        let others: Vec<Rect> = (0..self.spots.len())
            .filter(|n| *n != i && matches!(self.spots[*n].what, Thing::Widget(_)))
            .map(|n| self.spots[n].rect)
            .collect();
        let within = |r: &Rect| r.x >= a.x && r.y >= a.y && r.right() <= a.right() && r.bottom() <= a.bottom();
        let free = |r: &Rect| !others.iter().any(|o| overlap(o, r));
        let inside = Rect { x: r.x.clamp(a.x, (a.right() - r.w).max(a.x)), y: r.y.clamp(a.y, (a.bottom() - r.h).max(a.y)), ..r };
        if free(&inside) {
            return Some(inside);
        }
        let gap = widgets::GAP;
        let (mut xs, mut ys) = (vec![inside.x], vec![inside.y]);
        for o in &others {
            xs.extend([o.x - gap - r.w, o.right() + gap, o.x, o.right() - r.w]);
            ys.extend([o.y - gap - r.h, o.bottom() + gap, o.y, o.bottom() - r.h]);
        }
        let all = xs.iter().flat_map(|x| ys.iter().map(move |y| Rect { x: *x, y: *y, ..r }));
        all.filter(|r| within(r) && free(r)).min_by(|a, b| (a.x - r.x).hypot(a.y - r.y).total_cmp(&(b.x - r.x).hypot(b.y - r.y)))
    }

    /// What the mouse can touch while everywhere else is still the desktop of Windows, with its own menu.
    pub fn region(&self) -> Vec<Rect> {
        self.spots.iter().map(|s| if let Thing::Widget(_) = s.what { s.rect.inset(-20.0) } else { s.rect }).collect()
    }

    pub fn draw(&self, ui: &mut Ui, m: &Model, layer: Layer) {
        let held = |s: &&Spot| self.carry.as_ref().is_some_and(|c| c.keys.contains(&s.key));
        let into = self.under(&m.files);
        for s in self.spots.iter().filter(|s| held(s) == (layer == Layer::Held)) {
            let mut r = s.rect;
            if let Some(c) = self.carry.as_ref().filter(|_| layer == Layer::Held) {
                r = r.translate(c.at.0 - c.from.0, c.at.1 - c.from.1);
                if let (Thing::File(_), None, 1) = (s.what, into, c.keys.len()) {
                    // Where it would land.
                    ui.d.fill(self.cell(r.x, r.y).inset(4.0), 14.0, Color::WHITE.alpha(0.14));
                }
            } else if into.is_some_and(|f| f.path == s.key) {
                ui.d.fill(r.inset(3.0), 13.0, ui.t.accent.alpha(0.5));
            }
            match s.what {
                Thing::Widget(w) => widgets::draw(ui, r, w, m),
                Thing::File(i) => {
                    if let Some(f) = m.files.get(i) {
                        file(ui, r, f, m);
                    }
                }
            }
        }
        if let (Some(b), Layer::Held) = (&self.band, layer) {
            sheet(ui, b);
        }
    }
}

fn sheet(ui: &mut Ui, b: &Band) {
    let (r, radius) = b.shape();
    if r.w < 1.0 || r.h < 1.0 {
        return;
    }
    let (t, seen) = (ui.t, (b.life.value * 2.5).clamp(0.0, 1.0));
    if t.high_contrast || t.desktop.tint.a >= 1.0 {
        ui.d.fill(r, radius, t.accent.alpha(0.20 * seen));
        return ui.d.stroke(r, radius, if t.high_contrast { 2.0 } else { 1.0 }, t.accent.alpha(0.85 * seen));
    }
    // Clearer than any card: there is nothing to read on it, only to look through.
    let optics = Optics {
        bezel: 15.0,
        refraction: t.desktop.refraction.max(1.15),
        dispersion: t.desktop.dispersion.max(0.40),
        frost: 0.02,
        tint: t.accent.alpha(0.10),
        rim: t.desktop.rim.max(0.9),
        ..t.desktop
    };
    ui.d.glass(GlassSpec {
        rect: r,
        second: None,
        radius,
        reach: 0.0,
        optics,
        picture: 1.0,
        calm: 0.0,
        shadow: t.shadow * 0.6,
        opacity: seen,
    });
}

fn file(ui: &mut Ui, r: Rect, f: &DeskFile, m: &Model) {
    let nid = id(("desk", &f.path));
    let touch = ui.node(Node {
        id: nid,
        rect: r,
        role: Role::Button,
        label: f.name.clone(),
        action: Some(Action::DeskPick(f.path.clone())),
        alt: Some(Action::DeskMenu(f.path.clone())),
        checked: None,
        range: None,
    });
    let cell = r.inset(3.0);
    if m.picked.contains(&f.path) {
        ui.d.fill(cell, 13.0, ui.t.accent.alpha(0.34));
    }
    ui.wash(cell, 13.0, touch, Color::WHITE);
    let glyph = if f.folder { Glyph::Folder } else { Glyph::Note };
    let face = Rect::new(r.x + (r.w - ICON) * 0.5, r.y + 9.0, ICON, ICON);
    match m.desk_icons.get(&f.path) {
        // As they are: a tile behind each would make a wall of tiles.
        Some(icon) if matches!(ui.t.icon_look, IconLook::Tile | IconLook::Natural) => {
            let full = ui.t.icon_look == IconLook::Tile && ui.d.icons.info(*icon).is_some_and(|i| i.full_bleed);
            let radius = if full { ICON * ui.t.icon_radius } else { 0.0 };
            ui.d.icon(IconDraw { id: *icon, rect: face, radius, glyph: 0.0, ink: Color::WHITE, opacity: 1.0 })
        }
        icon => draw_icon(ui, icon.copied(), glyph, face),
    }
    if let Some((_, name)) = m.naming.as_ref().filter(|n| n.0 == f.path) {
        let at = Rect::new(r.x - 10.0, r.y + 11.0 + ICON, r.w + 20.0, 23.0);
        let nid = id("naming");
        ui.node(Node {
            id: nid,
            rect: at,
            role: Role::Field,
            label: name.text.clone(),
            action: Some(Action::Files(FileOp::Rename)),
            alt: None,
            checked: None,
            range: None,
        });
        let (paper, ink) = if ui.t.dark { (Color::hex(0x1b1e24), Color::WHITE) } else { (Color::WHITE, Color::hex(0x101216)) };
        ui.d.shadow(at, None, 7.0, 6.0, 2.0, 0.0, Color::BLACK.alpha(0.35));
        ui.d.fill(at, 7.0, paper);
        ui.d.stroke(at, 7.0, 1.5, ui.t.accent);
        return ui.writing(name, NAME, at.inset_xy(8.0, 0.0), ink);
    }
    for (i, line) in wrap(ui, &f.name, r.w - 10.0).into_iter().enumerate() {
        let at = Rect::new(r.x + 5.0, r.y + 13.0 + ICON + i as f32 * 15.0, r.w - 10.0, 16.0);
        widgets::on_wallpaper(ui, &line, NAME, at, Color::WHITE);
    }
    ui.focus_ring(nid, cell, 13.0);
}

/// Two lines at most. The second one is cut where it is drawn.
fn wrap(ui: &mut Ui, name: &str, w: f32) -> Vec<String> {
    const WIDE: f32 = 2000.0;
    if ui.d.measure(name, NAME, WIDE) <= w {
        return vec![name.to_owned()];
    }
    let mut cut = 0;
    for (i, _) in name.match_indices([' ', '-', '_', '.']).filter(|(i, _)| *i > 0) {
        if ui.d.measure(&name[..i], NAME, WIDE) > w {
            break;
        }
        cut = i;
    }
    if cut == 0 {
        // One long word.
        let fits = name.char_indices().map(|(i, _)| i).take_while(|i| *i as f32 * 3.0 < w * 2.0).collect::<Vec<_>>();
        cut = fits.into_iter().rev().find(|i| ui.d.measure(&name[..*i], NAME, WIDE) <= w).unwrap_or(0).max(1);
        while !name.is_char_boundary(cut) {
            cut += 1;
        }
    }
    vec![name[..cut].to_owned(), name[cut..].trim_start().to_owned()]
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn files(n: usize) -> Vec<DeskFile> {
        (0..n).map(|i| DeskFile { path: format!("f{i}"), name: format!("f{i}"), folder: i == 1 }).collect()
    }

    const AREA: Rect = Rect { x: 80.0, y: 30.0, w: 1840.0, h: 1000.0 };

    fn apart(v: &DeskView) -> bool {
        v.spots.iter().enumerate().all(|(i, a)| v.spots[i + 1..].iter().all(|b| !overlap(&a.rect, &b.rect)))
    }

    #[test]
    fn what_selects_follows_the_pointer_and_runs_out() {
        let mut v = DeskView::default();
        v.arrange(&[], &files(3), &|_| Some(None), AREA);
        let all = (AREA.x, AREA.y);
        v.band = Some(Band::new(all, (all.0 + 60.0, all.1 + 60.0)));
        // What is chosen does not wait for the glass.
        assert_eq!(v.banded(), ["f0"]);
        assert!(v.advance(0.016, false, true));
        if let Some(b) = &mut v.band {
            b.pull((all.0 + 90.0, all.1 + 320.0));
        }
        assert_eq!(v.banded().len(), 3);
        assert!((0..300).any(|_| !v.advance(0.016, false, true)), "it never rests while the pointer does");
        let r = v.floating().unwrap();
        assert!((r.w - 90.0).abs() < 0.5 && (r.h - 320.0).abs() < 0.5);
        assert!((0..120).any(|_| !v.advance(0.016, false, false)), "it never goes");
        assert!(v.band.is_none() && v.floating().is_none());
        // Without animations, at once.
        v.band = Some(Band::new((0.0, 0.0), (50.0, 50.0)));
        assert!(!v.advance(0.016, true, true) && v.floating().unwrap().w == 50.0);
        assert!(!v.advance(0.016, true, false) && v.band.is_none());
    }

    #[test]
    fn everything_finds_a_place_of_its_own() {
        let mut v = DeskView::default();
        v.arrange(Widget::ALL, &files(40), &|_| Some(None), AREA);
        assert_eq!(v.spots.len(), Widget::ALL.len() + 40);
        assert!(apart(&v));
        assert!(v.spots.iter().all(|s| s.rect.x >= AREA.x && s.rect.right() <= AREA.right() + 0.1 && s.rect.y >= AREA.y));
    }

    #[test]
    fn a_dropped_icon_trades_places_and_the_others_stay() {
        let (mut v, f) = (DeskView::default(), files(5));
        v.arrange(&[], &f, &|_| Some(None), AREA);
        let at = |v: &DeskView, i: usize| v.spots.iter().find(|s| s.key == format!("f{i}")).map(|s| (s.rect.x, s.rect.y)).unwrap();
        let (a, b, c) = (at(&v, 0), at(&v, 2), at(&v, 4));
        v.grab((a.0 + 10.0, a.1 + 10.0), (a.0 + 10.0, a.1 + 10.0), &[]);
        v.carry_to((b.0 + 22.0, b.1 + 3.0));
        let places: HashMap<_, _> = v.drop().into_iter().collect();
        v.arrange(&[], &f, &|k| Some(places.get(k).copied()), AREA);
        assert_eq!((at(&v, 0), at(&v, 2), at(&v, 4)), (b, a, c));
    }

    #[test]
    fn several_icons_travel_together() {
        let (mut v, f) = (DeskView::default(), files(6));
        v.arrange(&[], &f, &|_| Some(None), AREA);
        v.band = Some(Band::new((AREA.x, AREA.y), (AREA.x + 60.0, AREA.y + 3.0 * CELL.1)));
        let picked = v.banded();
        assert_eq!(picked, ["f0", "f1", "f2"]);
        // One cell down: they push nobody away, and nobody is lost.
        let from = (AREA.x + 40.0, AREA.y + 40.0);
        v.grab(from, (from.0, from.1 + CELL.1), &picked);
        assert_eq!(v.carried_files(), picked);
        v.drop();
        assert!(apart(&v));
        v.band = None;
        assert_eq!(v.next(None, (0.0, 1.0)).map(str::len), Some(2));
    }

    #[test]
    fn files_fall_into_folders() {
        let (mut v, f) = (DeskView::default(), files(3));
        v.arrange(&[], &f, &|_| Some(None), AREA);
        let (from, to) = (v.spots[0].rect.center(), v.spots[1].rect.center());
        v.grab(from, to, &[]);
        assert_eq!(v.under(&f).map(|f| f.path.as_str()), Some("f1"));
        v.carry_to(v.spots[2].rect.center());
        assert_eq!(v.under(&f), None);
    }

    #[test]
    fn files_go_from_one_monitor_to_another() {
        let (mut a, mut b, f) = (DeskView::default(), DeskView::default(), files(6));
        let there = |k: &str| matches!(k, "f4" | "f5");
        a.arrange(&[], &f, &|k| (!there(k)).then_some(None), AREA);
        b.arrange(&[], &f, &|k| there(k).then_some(None), AREA);
        assert_eq!((a.lying().len(), b.lying().len()), (4, 2));
        // By the corner of the first, down where the first of the other monitor is.
        let from = (a.spots[0].rect.x + 20.0, a.spots[0].rect.y + 10.0);
        a.grab(from, from, &["f0".into(), "f1".into()]);
        assert_eq!(a.lying().len(), 2);
        let held = a.give();
        assert!(a.carry.is_none() && !a.holds("f0") && a.holds("f2"));
        b.take(held, &f, (AREA.x + 26.0, AREA.y + 16.0));
        assert_eq!(b.carried_files(), ["f0", "f1"]);
        let places: HashMap<_, _> = b.drop().into_iter().collect();
        assert_eq!(places.len(), 4);
        assert!(apart(&b));
        // Nobody had to leave.
        b.arrange(&[], &f, &|k| places.get(k).map(|p| Some(*p)), AREA);
        assert!(b.lying().iter().all(|(k, at)| places[k] == *at) && b.lying().len() == 4);
    }

    #[test]
    fn cards_never_stay_on_top_of_each_other() {
        let mut v = DeskView::default();
        v.arrange(&[Widget::Clock, Widget::Dial, Widget::Weather], &[], &|_| Some(None), AREA);
        let (from, to) = (v.spots[0].rect.center(), v.spots[2].rect.center());
        v.grab(from, (to.0 + 12.0, to.1 + 7.0), &[]);
        assert!(v.held_card().is_some_and(|r| overlap(&r, &v.spots[2].rect)));
        v.drop();
        assert!(apart(&v));
    }

    #[test]
    fn a_smaller_screen_brings_everything_back_in_sight() {
        let (mut v, f) = (DeskView::default(), files(2));
        let places: HashMap<String, (f32, f32)> = [("f0".to_owned(), (3000.0, 1300.0)), ("clock".to_owned(), (2900.0, 900.0))].into();
        v.arrange(&[Widget::Dial, Widget::Clock], &f, &|k| Some(places.get(k).copied()), AREA);
        assert!(v.spots.iter().all(|s| s.rect.right() <= AREA.right() && s.rect.bottom() <= AREA.bottom()));
    }
}
