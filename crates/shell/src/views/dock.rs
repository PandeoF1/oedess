use std::collections::HashMap;

use oedess_core::color::Color;
use oedess_core::config::IconLook;
use oedess_core::dock::{self, Layout, Wave};
use oedess_core::geom::Rect;
use oedess_core::motion::{Spring, launch_bounce};
use oedess_core::style::Theme;
use oedess_core::text::S;

use crate::gfx::GlassSpec;
use crate::gfx::draw::{Align, IconDraw};
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, DockItem, ItemKind};
use crate::ui::{BODY_MEDIUM, Node, Role, Ui, id};

const LABEL_H: f32 = 28.0;
const LABEL_GAP: f32 = 12.0;
/// Space between the dock and the drop that holds the trash.
const SPLIT: f32 = 9.0;
const SEPARATOR: f32 = 1.0;

struct Slot {
    item: DockItem,
    /// 0 = gone, 1 = fully there. Width and opacity follow it.
    presence: Spring,
    /// Distance still to travel after a reorder.
    shift: Spring,
    active: Spring,
    launched: Option<f32>,
    rest_x: f32,
}

pub struct DockView {
    slots: Vec<Slot>,
    hover: Spring,
    label: Spring,
    /// 1 = on screen, 0 = slid out (auto-hide).
    pub shown: Spring,
    cursor: f32,
    labelled: Option<String>,
    layout: Layout,
    widths: Vec<f32>,
    pub glass: Rect,
    pub drop: Option<Rect>,
    pub drag: Option<Drag>,
}

pub struct Drag {
    pub key: String,
    pub x: f32,
    pub grab: f32,
}

impl Default for DockView {
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            hover: Spring::new(0.0, 0.30, 1.0),
            label: Spring::new(0.0, 0.16, 1.0),
            shown: Spring::smooth(1.0),
            cursor: 0.0,
            labelled: None,
            layout: Layout::default(),
            widths: Vec::new(),
            glass: Rect::default(),
            drop: None,
            drag: None,
        }
    }
}

impl DockView {
    /// Reconciles the animated slots with the current list of items.
    pub fn sync(&mut self, items: &[DockItem], instant: bool) {
        let first = self.slots.is_empty() || instant;
        let old: HashMap<String, f32> = self.slots.iter().map(|s| (s.item.key.clone(), s.rest_x)).collect();
        let mut prev: Vec<Slot> = std::mem::take(&mut self.slots);
        for item in items {
            match prev.iter().position(|s| s.item.key == item.key) {
                Some(i) => {
                    let mut s = prev.remove(i);
                    if item.running && !s.item.running {
                        s.launched = None;
                    }
                    s.presence.target = 1.0;
                    s.active.target = item.running as u8 as f32;
                    s.item = item.clone();
                    self.slots.push(s);
                }
                None => {
                    let mut presence = Spring::new(if first { 1.0 } else { 0.0 }, 0.40, 0.82);
                    presence.target = 1.0;
                    let mut active = Spring::smooth(if first && item.running { 1.0 } else { 0.0 });
                    active.target = item.running as u8 as f32;
                    self.slots.push(Slot {
                        item: item.clone(),
                        presence,
                        shift: Spring::new(0.0, 0.32, 0.86),
                        active,
                        launched: None,
                        rest_x: f32::NAN,
                    });
                }
            }
        }
        if !instant {
            // What is left is leaving: let it shrink in place.
            for mut s in prev {
                s.presence.target = 0.0;
                let at = self.slots.iter().position(|o| o.rest_x > s.rest_x).unwrap_or(self.slots.len());
                self.slots.insert(at, s);
            }
        }
        for s in &mut self.slots {
            if s.rest_x.is_nan() {
                s.rest_x = old.get(&s.item.key).copied().unwrap_or(f32::NAN);
            }
        }
    }

    pub fn launched(&mut self, key: &str) {
        if let Some(s) = self.slots.iter_mut().find(|s| s.item.key == key) {
            s.launched = Some(0.0);
        }
    }

    /// Order of the application keys once the icon being dragged is dropped where it is.
    pub fn order_after_drop(&self) -> Option<Vec<String>> {
        let drag = self.drag.as_ref()?;
        let mut keys: Vec<(f32, &str)> = self
            .slots
            .iter()
            .zip(&self.layout.slots)
            .filter(|(s, _)| s.item.kind == ItemKind::App)
            .map(|(s, l)| (if s.item.key == drag.key { drag.x } else { l.center() }, s.item.key.as_str()))
            .collect();
        keys.sort_by(|a, b| a.0.total_cmp(&b.0));
        Some(keys.into_iter().map(|k| k.1.to_owned()).collect())
    }

    /// Icon size once a crowded dock has been squeezed into the screen.
    fn icon(&self, t: &Theme, count: usize, screen_w: f32) -> f32 {
        dock::fit_icon(t.icon_size, t.icon_gap, count, 4.0 * t.dock_pad + SPLIT + 40.0, screen_w)
    }

    /// Size of the surface needed for `count` items, with room for the wave, the label and the shadow.
    pub fn size(&self, t: &Theme, count: usize, screen_w: f32) -> (f32, f32) {
        let icon = self.icon(t, count, screen_w);
        let gain = t.magnification - 1.0;
        let w = count as f32 * (icon + t.icon_gap) + 4.0 * t.dock_pad + SPLIT + 24.0 + gain * reach(icon) + 2.0 * super::MARGIN;
        let h = t.dock_margin + 2.0 * t.dock_pad + icon * t.magnification.max(1.35) + LABEL_GAP + LABEL_H + 24.0;
        // Rounded up so that one more icon does not always mean a new swap chain.
        (((w / 96.0).ceil() * 96.0).min(screen_w), h.ceil())
    }

    /// Area that must react to the mouse, in surface coordinates.
    pub fn hot_area(&self, surface: (f32, f32), hovering: bool) -> Rect {
        let mut r = self.drop.map_or(self.glass, |d| self.glass.union(&d));
        if hovering {
            // While the wave is up, magnified icons stick out of the glass.
            let top = r.y - (surface.1 * 0.25).min(r.h * 0.6);
            r = Rect::new(r.x - 8.0, top, r.w + 16.0, r.bottom() - top);
        }
        // Down to the last pixel of the screen: throwing the pointer at the edge must work.
        Rect::new(r.x, r.y, r.w, surface.1 - r.y)
    }

    pub fn hovering(&self) -> bool {
        self.hover.target > 0.0
    }

    pub fn draw(&mut self, ui: &mut Ui, surface: (f32, f32), screen_w: f32, labels: bool) {
        let t = ui.t;
        let dt = ui.dt;
        let (w, h) = surface;
        let icon = self.icon(t, self.slots.len(), screen_w);
        let bar_h = icon + 2.0 * t.dock_pad;

        // Motion ---------------------------------------------------------------------------------------------------------
        if ui.still {
            self.shown.jump(self.shown.target);
        }
        ui.moving |= self.shown.step(dt);
        let slide = (1.0 - self.shown.value) * (bar_h + t.dock_margin + 12.0);
        let base = h - t.dock_margin + slide;

        let probe = self.hot_area(surface, self.hover.value > 0.1);
        let over = self.shown.target > 0.0 && ui.input.pointer.is_some_and(|(x, y)| probe.contains(x, y));
        self.hover.target = (over || self.drag.is_some()) as u8 as f32;
        if let (true, Some((x, _))) = (over, ui.input.pointer) {
            self.cursor = x;
        }
        if ui.still {
            // Reduced motion: no wave at all, icons keep their size.
            self.hover.value = self.hover.target;
        }
        ui.moving |= self.hover.step(dt);

        self.slots.retain(|s| s.presence.target > 0.0 || s.presence.value > 0.01);
        for s in &mut self.slots {
            for spring in [&mut s.presence, &mut s.shift, &mut s.active] {
                if ui.still {
                    spring.jump(spring.target);
                }
                ui.moving |= spring.step(dt);
            }
            if let Some(age) = &mut s.launched {
                *age += dt;
                if ui.still || launch_bounce(*age, 5).is_none() {
                    s.launched = None;
                } else {
                    ui.moving = true;
                }
            }
        }

        // Layout ---------------------------------------------------------------------------------------------------------
        // Separators and the split are slots too, so that the wave stretches them like everything else.
        #[derive(Clone, Copy, PartialEq)]
        enum Cell {
            Item(usize),
            Rule,
            Split,
        }
        let mut cells = Vec::with_capacity(self.slots.len() + 2);
        self.widths.clear();
        let apps = self.slots.iter().filter(|s| s.item.kind == ItemKind::App).count();
        for (i, s) in self.slots.iter().enumerate() {
            let prev_pinned = i > 0 && self.slots[i - 1].item.pinned;
            if s.item.kind == ItemKind::Trash && apps > 0 {
                let split = t.split_dock;
                cells.push(if split { Cell::Split } else { Cell::Rule });
                self.widths.push(if split { 2.0 * t.dock_pad + SPLIT - 2.0 * t.icon_gap } else { SEPARATOR });
            } else if prev_pinned && !s.item.pinned {
                cells.push(Cell::Rule);
                self.widths.push(SEPARATOR);
            }
            cells.push(Cell::Item(i));
            self.widths.push((icon + t.icon_gap) * s.presence.value - t.icon_gap);
        }
        let gain = if ui.still { 0.0 } else { (t.magnification - 1.0) * self.hover.value };
        let wave = Wave { gain, reach: reach(icon), cursor: self.cursor };
        let center = w * 0.5;
        dock::layout(&self.widths, t.icon_gap, center, wave, &mut self.layout);

        // Remember resting places; a slot that moved starts from where it was.
        let mut x = center - dock::rest_width(&self.widths, t.icon_gap) * 0.5;
        for (c, cw) in cells.iter().zip(&self.widths) {
            if let Cell::Item(i) = *c {
                let s = &mut self.slots[i];
                s.rest_x = x;
            }
            x += cw + t.icon_gap;
        }

        // Glass ----------------------------------------------------------------------------------------------------------
        let top = base - bar_h;
        let pane = |l: f32, r: f32| Rect::new(l - t.dock_pad, top, r - l + 2.0 * t.dock_pad, bar_h);
        let split = cells.iter().position(|c| *c == Cell::Split);
        match split {
            Some(i) => {
                self.glass = pane(self.layout.left, self.layout.slots[i - 1].x + self.layout.slots[i - 1].w);
                self.drop = Some(pane(self.layout.slots[i + 1].x, self.layout.right));
            }
            None => {
                self.glass = pane(self.layout.left, self.layout.right);
                self.drop = None;
            }
        }
        if self.slots.is_empty() || self.shown.value < 0.005 {
            return;
        }
        let radius = if icon < t.icon_size { icon * t.icon_radius + t.dock_pad + 2.0 } else { t.dock_radius };
        ui.d.glass(GlassSpec {
            rect: self.glass,
            second: self.drop,
            radius,
            reach: 22.0,
            optics: t.dock,
            picture: ui.picture,
            calm: 0.0,
            shadow: t.shadow * 0.8,
            opacity: 1.0,
        });
        if t.high_contrast {
            for r in [Some(self.glass), self.drop].into_iter().flatten() {
                ui.d.stroke(r, radius, 2.0, t.text);
            }
        }

        // Icons ----------------------------------------------------------------------------------------------------------
        let hit = if over && self.drag.is_none() { dock::hit(&self.layout, self.cursor) } else { None };
        let mut hovered = None;
        for (ci, c) in cells.iter().enumerate() {
            let l = self.layout.slots[ci];
            let i = match *c {
                Cell::Item(i) => i,
                Cell::Rule => {
                    let line = Rect::new(l.center() - 0.5, top + bar_h * 0.22, 1.0, bar_h * 0.56);
                    ui.d.hairline(line, t.text.alpha(if t.high_contrast { 1.0 } else { 0.26 }));
                    continue;
                }
                Cell::Split => continue,
            };
            let s = &self.slots[i];
            let nid = id(("dock", &s.item.key));
            let mut size = l.w.max(0.0);
            let mut cx = l.center();
            let mut lift = s.launched.and_then(|a| launch_bounce(a, 5)).unwrap_or(0.0) * icon * 0.38;
            let dragged = self.drag.as_ref().filter(|d| d.key == s.item.key);
            if let Some(d) = dragged {
                (cx, size, lift) = (d.x + d.grab, size * 1.06, lift + 8.0);
            }
            if size < 2.0 {
                continue;
            }
            let rect = Rect::new(cx - size * 0.5, base - t.dock_pad - size - lift, size, size);
            let cell = Rect::new(l.x - t.icon_gap * 0.5, rect.y.min(top), l.w + t.icon_gap, h - rect.y.min(top));
            let (action, alt) = match s.item.kind {
                ItemKind::App => (Action::Activate(s.item.key.clone()), Action::DockMenu(s.item.key.clone())),
                ItemKind::Trash => (Action::OpenTrash, Action::DockMenu(s.item.key.clone())),
            };
            let app = s.item.kind == ItemKind::App;
            let label = if app && s.item.running { format!("{}, {}", s.item.name, ui.tr(S::Running)) } else { s.item.name.clone() };
            let touch = ui.node(Node {
                id: nid,
                rect: cell,
                role: Role::Button,
                label,
                action: Some(action),
                alt: Some(alt),
                checked: None,
                range: None,
            });
            if hit == Some(ci) && dragged.is_none() {
                hovered = Some((s.item.key.clone(), s.item.name.clone(), cx, rect.y));
            }

            ui.d.opacity = s.presence.value.clamp(0.0, 1.0);
            let r = if touch.press && dragged.is_none() { rect.inset(size * 0.025) } else { rect };
            draw_icon(ui, &s.item, r);
            if app && s.active.value > 0.01 {
                let iw = t.indicator * if s.item.active { 1.0 } else { 4.0 / t.indicator.max(4.0) };
                let k = s.active.value;
                let y = base - t.dock_pad * 0.5 - 1.5;
                let c = if s.item.active && t.indicator > 4.0 { t.accent.mix(t.text, 0.25) } else { t.text.alpha(0.85) };
                ui.d.fill(Rect::new(l.center() - iw * k * 0.5, y, iw * k, 3.0), 1.5, c.fade(k));
            }
            ui.d.opacity = 1.0;
            ui.focus_ring(nid, r, size * t.icon_radius);
        }

        // Label ----------------------------------------------------------------------------------------------------------
        let focused = ui.input.focus.filter(|_| ui.input.keyboard);
        let named = hovered.or_else(|| {
            let (ci, s) = cells.iter().enumerate().find_map(|(ci, c)| match *c {
                Cell::Item(i) if focused == Some(id(("dock", &self.slots[i].item.key))) => Some((ci, &self.slots[i])),
                _ => None,
            })?;
            Some((s.item.key.clone(), s.item.name.clone(), self.layout.slots[ci].center(), base - t.dock_pad - self.layout.slots[ci].w))
        });
        self.label.target = (labels && named.is_some()) as u8 as f32;
        if self.labelled.is_none() && named.is_some() {
            self.label.jump(0.0);
            self.label.target = labels as u8 as f32;
        }
        self.labelled = named.as_ref().map(|n| n.0.clone());
        if ui.still {
            self.label.jump(self.label.target);
        }
        ui.moving |= self.label.step(dt);
        if let (Some((_, name, cx, y)), true) = (named, self.label.value > 0.01) {
            let tw = ui.d.measure(&name, BODY_MEDIUM, 320.0);
            let lw = tw + 24.0;
            let x = (cx - lw * 0.5).clamp(8.0, (w - lw - 8.0).max(8.0));
            let r = Rect::new(x, y - LABEL_GAP - LABEL_H, lw, LABEL_H);
            ui.d.opacity = self.label.value;
            ui.d.glass(GlassSpec {
                rect: r,
                second: None,
                radius: LABEL_H * 0.5,
                reach: 0.0,
                optics: oedess_core::style::Optics { bezel: 9.0, ..t.panel },
                // A label may float over any window, where there is no system blur to help: keep it nearly opaque.
                picture: 1.0,
                calm: 0.72,
                shadow: t.shadow * 0.7,
                opacity: self.label.value,
            });
            ui.d.text(&name, BODY_MEDIUM, r.inset_xy(12.0, 0.0), Align::Center, t.text);
            ui.d.opacity = 1.0;
        }
    }
}

/// How far the wave spreads on each side of the pointer.
fn reach(icon: f32) -> f32 {
    icon * 2.9
}

fn draw_icon(ui: &mut Ui, item: &DockItem, r: Rect) {
    let t = ui.t;
    let radius = r.w * t.icon_radius;
    let info = item.icon.and_then(|i| ui.d.icons.info(i));
    let (Some(id), Some(info)) = (item.icon, info) else {
        // No picture (yet): the trash has its own drawing, anything else gets a neutral tile.
        let glyph = match item.kind {
            ItemKind::Trash if item.running => Glyph::BinFull,
            ItemKind::Trash => Glyph::Bin,
            ItemKind::App => Glyph::App,
        };
        let ink = if matches!(t.icon_look, IconLook::Mono | IconLook::Tinted) {
            pane(ui, r, radius)
        } else {
            tile(ui, r, radius, t.dark);
            if t.dark { Color::WHITE.alpha(0.88) } else { Color::hex(0x3a4250) }
        };
        sheen(ui, r, radius);
        ui.d.glyph(glyph, r.inset(r.w * 0.21), ink);
        return;
    };
    let glyph = |ink: Color, ui: &mut Ui, rect: Rect| {
        ui.d.icon(IconDraw { id, rect, radius: if info.full_bleed { radius } else { 0.0 }, glyph: 1.0, ink, opacity: 1.0 })
    };
    match t.icon_look {
        IconLook::Natural => ui.d.icon(IconDraw { id, rect: r, radius: 0.0, glyph: 0.0, ink: Color::WHITE, opacity: 1.0 }),
        IconLook::Tile if info.full_bleed => {
            ui.d.icon(IconDraw { id, rect: r, radius, glyph: 0.0, ink: Color::WHITE, opacity: 1.0 });
            sheen(ui, r, radius);
        }
        IconLook::Tile => {
            // Dark icons go on a light tile and the other way round, whatever the theme.
            tile(ui, r, radius, if t.dark { info.lightness > 0.22 } else { info.lightness > 0.88 });
            ui.d.icon(IconDraw { id, rect: r.inset(r.w * 0.15), radius: 0.0, glyph: 0.0, ink: Color::WHITE, opacity: 1.0 });
            sheen(ui, r, radius);
        }
        IconLook::Mono | IconLook::Tinted => {
            let ink = pane(ui, r, radius);
            sheen(ui, r, radius);
            let inner = if info.full_bleed { r } else { r.inset(r.w * 0.19) };
            glyph(ink, ui, inner);
        }
    }
}

/// A small pane of clear or tinted glass, for the monochrome looks. Returns the colour to draw on it.
fn pane(ui: &mut Ui, r: Rect, radius: f32) -> Color {
    let t = ui.t;
    let tinted = t.icon_look == IconLook::Tinted;
    let base = if tinted { t.accent } else { t.text.alpha(1.0) };
    ui.d.gradient(r, radius, base.alpha(if tinted { 0.34 } else { 0.17 }), base.alpha(if tinted { 0.20 } else { 0.08 }));
    if tinted && t.dark { t.accent.mix(Color::WHITE, 0.72) } else { t.text.alpha(1.0) }
}

fn tile(ui: &mut Ui, r: Rect, radius: f32, dark: bool) {
    let (top, bottom) = if dark { (0x3b414c, 0x20242b) } else { (0xffffff, 0xe6eaf0) };
    ui.d.gradient(r, radius, Color::hex(top), Color::hex(bottom));
}

/// The edge every icon shares: it is what makes a row of unrelated icons look like a set.
fn sheen(ui: &mut Ui, r: Rect, radius: f32) {
    ui.d.stroke(r, radius, 1.0, Color::WHITE.alpha(0.16));
}
