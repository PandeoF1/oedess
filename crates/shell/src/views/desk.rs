//! The desktop, under every window: cards, and the files Windows would show there, wherever they were put.

use std::collections::HashMap;

use oedess_core::color::Color;
use oedess_core::config::{IconLook, Widget};
use oedess_core::geom::Rect;

use super::dock::draw_icon;
use super::widgets;
use crate::gfx::atlas::{TextStyle, Weight};
use crate::gfx::draw::IconDraw;
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, DeskFile, Model};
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

/// Something in the hand of the user.
pub struct Carry {
    pub key: String,
    /// From its corner to the pointer.
    grab: (f32, f32),
    at: (f32, f32),
}

#[derive(Default)]
pub struct DeskView {
    pub spots: Vec<Spot>,
    pub carry: Option<Carry>,
    area: Rect,
}

fn overlap(a: &Rect, b: &Rect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

impl DeskView {
    /// Gives everything its place: the one it was put in, or the first free one. Files fill columns from the left, cards from the
    /// right. `area` is what the bar and the dock leave.
    pub fn arrange(&mut self, items: &[Widget], files: &[DeskFile], places: &HashMap<String, (f32, f32)>, area: Rect) {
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
            match places.get(&key) {
                Some((x, y)) => self.spots.push(Spot { key, what, rect: keep(Rect::new(*x, *y, w, h)) }),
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

        let mut waiting = Vec::new();
        for (i, f) in files.iter().enumerate() {
            let spot = |rect| Spot { key: f.path.clone(), what: Thing::File(i), rect };
            match places.get(&f.path).map(|(x, y)| keep(self.cell(*x, *y))) {
                Some(r) if !self.spots.iter().any(|s| matches!(s.what, Thing::File(_)) && overlap(&s.rect, &r)) => self.spots.push(spot(r)),
                _ => waiting.push(i),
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

    pub fn hit(&self, at: (f32, f32)) -> Option<&Spot> {
        self.spots.iter().find(|s| s.rect.contains(at.0, at.1))
    }

    pub fn grab(&mut self, from: (f32, f32), at: (f32, f32)) {
        self.carry = self.hit(from).map(|s| Carry { key: s.key.clone(), grab: (from.0 - s.rect.x, from.1 - s.rect.y), at });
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
        let Some(i) = self.spots.iter().position(|s| s.key == c.key) else { return Vec::new() };
        let (x, y) = (c.at.0 - c.grab.0, c.at.1 - c.grab.1);
        let old = self.spots[i].rect;
        if let Thing::File(_) = self.spots[i].what {
            let to = self.cell(x, y);
            // Whoever was there takes the place that has just been left.
            if let Some(o) = self.spots.iter_mut().find(|s| matches!(s.what, Thing::File(_)) && s.key != c.key && overlap(&s.rect, &to)) {
                (o.rect.x, o.rect.y) = (old.x, old.y);
            }
            self.spots[i].rect = to;
        } else {
            // In steps counted from where the first card goes, for the others to line up with it.
            let near = |v: f32, from: f32| from + ((v - from) / 10.0).round() * 10.0;
            let x = near(x + old.w, self.area.right() - EDGE) - old.w;
            self.spots[i].rect = Rect { x, y: near(y, self.area.y + EDGE), ..old };
        }
        let moved = c.key;
        let all = self.spots.iter().filter(|s| matches!(s.what, Thing::File(_)) || s.key == moved);
        all.map(|s| (s.key.clone(), (s.rect.x, s.rect.y))).collect()
    }

    /// What the mouse can touch. Everywhere else is still the desktop of Windows, with its own menu.
    pub fn region(&self) -> Vec<Rect> {
        self.spots.iter().map(|s| if let Thing::Widget(_) = s.what { s.rect.inset(-20.0) } else { s.rect }).collect()
    }

    pub fn draw(&self, ui: &mut Ui, m: &Model) {
        let held = |s: &&Spot| self.carry.as_ref().is_some_and(|c| c.key == s.key);
        for s in self.spots.iter().filter(|s| !held(s)).chain(self.spots.iter().filter(held)) {
            let mut r = s.rect;
            if let Some(c) = self.carry.as_ref().filter(|c| c.key == s.key) {
                (r.x, r.y) = (c.at.0 - c.grab.0, c.at.1 - c.grab.1);
                if let Thing::File(_) = s.what {
                    // Where it would land.
                    ui.d.fill(self.cell(r.x, r.y).inset(4.0), 14.0, Color::WHITE.alpha(0.14));
                }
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
    }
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
    if m.picked.as_ref() == Some(&f.path) {
        ui.d.fill(cell, 13.0, ui.t.accent.alpha(0.34));
    }
    ui.wash(cell, 13.0, touch, Color::WHITE);
    let glyph = if f.name.contains('.') { Glyph::Note } else { Glyph::Folder };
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
    use super::*;

    fn files(n: usize) -> Vec<DeskFile> {
        (0..n).map(|i| DeskFile { path: format!("f{i}"), name: format!("f{i}") }).collect()
    }

    const AREA: Rect = Rect { x: 80.0, y: 30.0, w: 1840.0, h: 1000.0 };

    fn apart(v: &DeskView) -> bool {
        v.spots.iter().enumerate().all(|(i, a)| v.spots[i + 1..].iter().all(|b| !overlap(&a.rect, &b.rect)))
    }

    #[test]
    fn everything_finds_a_place_of_its_own() {
        let mut v = DeskView::default();
        v.arrange(Widget::ALL, &files(40), &HashMap::new(), AREA);
        assert_eq!(v.spots.len(), Widget::ALL.len() + 40);
        assert!(apart(&v));
        assert!(v.spots.iter().all(|s| s.rect.x >= AREA.x && s.rect.right() <= AREA.right() + 0.1 && s.rect.y >= AREA.y));
    }

    #[test]
    fn a_dropped_icon_trades_places_and_the_others_stay() {
        let (mut v, f) = (DeskView::default(), files(5));
        v.arrange(&[], &f, &HashMap::new(), AREA);
        let at = |v: &DeskView, i: usize| v.spots.iter().find(|s| s.key == format!("f{i}")).map(|s| (s.rect.x, s.rect.y)).unwrap();
        let (a, b, c) = (at(&v, 0), at(&v, 2), at(&v, 4));
        v.grab((a.0 + 10.0, a.1 + 10.0), (a.0 + 10.0, a.1 + 10.0));
        v.carry_to((b.0 + 22.0, b.1 + 3.0));
        let places: HashMap<_, _> = v.drop().into_iter().collect();
        v.arrange(&[], &f, &places, AREA);
        assert_eq!((at(&v, 0), at(&v, 2), at(&v, 4)), (b, a, c));
    }

    #[test]
    fn a_smaller_screen_brings_everything_back_in_sight() {
        let (mut v, f) = (DeskView::default(), files(2));
        let places = [("f0".to_owned(), (3000.0, 1300.0)), ("clock".to_owned(), (2900.0, 900.0))].into();
        v.arrange(&[Widget::Dial, Widget::Clock], &f, &places, AREA);
        assert!(v.spots.iter().all(|s| s.rect.right() <= AREA.right() && s.rect.bottom() <= AREA.bottom()));
    }
}
