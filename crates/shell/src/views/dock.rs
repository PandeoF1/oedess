use std::collections::HashMap;

use oedess_core::color::Color;
use oedess_core::config::{Edge, IconLook, Visibility};
use oedess_core::dock::{self, Layout, Wave};
use oedess_core::geom::Rect;
use oedess_core::motion::{Spring, launch_bounce};
use oedess_core::style::{Optics, Theme};
use oedess_core::text::S;
use oedess_core::timer;

use crate::gfx::GlassSpec;
use crate::gfx::draw::{Align, IconDraw};
use crate::gfx::glyphs::Glyph;
use crate::gfx::icons::IconId;
use crate::model::{Action, CallOp, DockItem, ItemKind, Model, PanelKind, Tick};
use crate::ui::{BODY_MEDIUM, CAPTION_BOLD, Node, Role, STRONG, Ui, id};

const LABEL_H: f32 = 28.0;
const LABEL_GAP: f32 = 12.0;
/// Longest name next to a vertical dock.
const LABEL_W: f32 = 230.0;
/// Space between the dock and the drop that holds the trash.
const SPLIT: f32 = 9.0;
const SEPARATOR: f32 = 1.0;
/// How far beyond its ends the edge of the screen still calls the dock.
const AIM: f32 = 180.0;
/// Between the dock and the drops beside it, and how thick these are.
const ASIDE: f32 = 10.0;
const DROP: f32 = 44.0;
/// How far beyond the glass an icon must be let go of to leave the dock.
const PULL: f32 = 70.0;

struct Slot {
    item: DockItem,
    /// 0 = gone, 1 = fully there. Width and opacity follow it.
    presence: Spring,
    /// Distance still to travel after a reorder.
    shift: Spring,
    active: Spring,
    launched: Option<f32>,
    rest_x: f32,
    /// Its middle as it was last drawn, wave included.
    seen: f32,
}

/// A drop of glass beside the dock, for what goes on meanwhile. It stays as it was on its way out.
struct Aside {
    there: Spring,
    glyph: Glyph,
    text: String,
    label: String,
    ink: Color,
    /// How full it is.
    part: f32,
    actions: (Action, Action),
    /// Its length along the edge, then where it is: now, and when nobody touches the dock.
    len: f32,
    now: Rect,
    rest: (f32, f32),
}

impl Aside {
    fn new() -> Self {
        Self {
            there: Spring::new(0.0, 0.42, 0.78),
            glyph: Glyph::Timer,
            text: String::new(),
            label: String::new(),
            ink: Color::WHITE,
            part: 0.0,
            actions: (Action::Cancel, Action::Cancel),
            len: 0.0,
            now: Rect::default(),
            rest: (0.0, 0.0),
        }
    }
}

/// The dock is laid out along the edge of the screen it sits on, and up from that edge, wherever the edge is.
#[derive(Clone, Copy)]
struct Frame {
    edge: Edge,
    w: f32,
    h: f32,
}

impl Frame {
    fn length(&self) -> f32 {
        if self.edge == Edge::Bottom { self.w } else { self.h }
    }

    fn rect(&self, along: f32, len: f32, up: f32, thick: f32) -> Rect {
        match self.edge {
            Edge::Bottom => Rect::new(along, self.h - up - thick, len, thick),
            Edge::Left => Rect::new(up, along, thick, len),
            Edge::Right => Rect::new(self.w - up - thick, along, thick, len),
        }
    }

    /// Position along the edge, and distance from it.
    fn point(&self, (x, y): (f32, f32)) -> (f32, f32) {
        match self.edge {
            Edge::Bottom => (x, self.h - y),
            Edge::Left => (y, x),
            Edge::Right => (y, self.w - x),
        }
    }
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
    edge: Edge,
    /// Extent of the glass along the edge, and how far it reaches from it.
    span: (f32, f32, f32),
    /// The same at rest, on the screen.
    rest: (f32, f32, f32),
    /// Middle of the separator between what is pinned and what is only open.
    rule: f32,
    /// The call before the dock, the timer after it.
    aside: [Aside; 2],
}

pub struct Drag {
    pub key: String,
    /// Pointer, along the edge.
    pub x: f32,
    /// Its distance from the edge.
    pub up: f32,
    /// From the pointer to the middle of the icon.
    pub grab: f32,
    /// It was pinned when it was taken.
    pub pinned: bool,
    /// It comes from the launcher, and is not over the dock yet: only its place shows.
    pub away: bool,
}

/// Where the icon that was dragged ends up.
pub struct Landing {
    /// The keys of all applications, in their new order.
    pub order: Vec<String>,
    /// On which side of the separator.
    pub pinned: bool,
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
            edge: Edge::Bottom,
            span: (0.0, 0.0, 0.0),
            rest: (0.0, 0.0, 0.0),
            rule: f32::MAX,
            aside: [Aside::new(), Aside::new()],
        }
    }
}

impl DockView {
    /// Reconciles the animated slots with the current list of items.
    pub fn sync(&mut self, items: &[DockItem], instant: bool) {
        // Not under the hand of the user: the drop will ask again.
        if self.drag.is_some() && !instant {
            return;
        }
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
                        seen: f32::MAX,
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

    pub fn is_pinned(&self, key: &str) -> bool {
        self.slots.iter().any(|s| s.item.key == key && s.item.pinned)
    }

    /// What dropping the icon being dragged would do.
    pub fn landing(&self) -> Option<Landing> {
        let drag = self.drag.as_ref()?;
        let apps = self.slots.iter().filter(|s| s.item.kind == ItemKind::App);
        let pinned = self.slots.iter().find(|s| s.item.key == drag.key)?.item.pinned;
        Some(Landing { order: apps.map(|s| s.item.key.clone()).collect(), pinned })
    }

    /// The icon being dragged takes the place of a neighbour once past its middle, and crosses the separator the same way.
    /// Returns whether anything moved.
    fn make_room(&mut self) -> bool {
        let Some(d) = self.drag.as_ref().filter(|d| d.up <= self.span.2 + PULL) else { return false };
        let x = d.x + d.grab;
        let Some(i) = self.slots.iter().position(|s| s.item.key == d.key && s.item.kind == ItemKind::App) else { return false };
        let app = |s: &&Slot| s.item.kind == ItemKind::App;
        let (next, before) = (self.slots.get(i + 1).filter(app), i.checked_sub(1).map(|p| &self.slots[p]).filter(app));
        let me = &self.slots[i].item;
        let rule = self.rule;
        if let Some(n) = next {
            if n.item.pinned == me.pinned && x > n.seen {
                self.slots.swap(i, i + 1);
                return true;
            }
            // Beyond it are only applications that are open: another one is taken out of the dock there. One that comes from the
            // launcher is not, that is the opposite of what it came for.
            if me.pinned && !n.item.pinned && (me.running || d.pinned) && x > rule {
                self.slots[i].item.pinned = false;
                return true;
            }
        }
        // With nothing beyond, there is no separator to cross yet: towards the trash makes one.
        let last = next.is_none() && me.pinned && me.running;
        if last && self.slots.get(i + 1).is_some_and(|n| x > (n.seen + self.slots[i].seen) * 0.5) {
            self.slots[i].item.pinned = false;
            return true;
        }
        if let Some(b) = before {
            if b.item.pinned == me.pinned && x < b.seen {
                self.slots.swap(i, i - 1);
                return true;
            }
            if !me.pinned && b.item.pinned && x < rule {
                self.slots[i].item.pinned = true;
                return true;
            }
        }
        false
    }

    /// Icon size once a crowded dock has been squeezed into the screen.
    fn icon(&self, t: &Theme, count: usize, room: f32) -> f32 {
        dock::fit_icon(t.icon_size, t.icon_gap, count, 4.0 * t.dock_pad + SPLIT + 40.0, room)
    }

    /// Size of the surface needed for `count` items, with room for the wave, the label and the shadow. `room` is the length
    /// of the edge.
    pub fn size(&self, t: &Theme, count: usize, room: f32) -> (f32, f32) {
        let icon = self.icon(t, count, room);
        let gain = t.magnification - 1.0;
        let w = count as f32 * (icon + t.icon_gap) + 4.0 * t.dock_pad + SPLIT + 24.0 + gain * reach(icon) + 2.0 * super::MARGIN + 2.0 * AIM;
        let label = if t.dock_edge == Edge::Bottom { LABEL_H } else { LABEL_W };
        let h = t.dock_margin + 2.0 * t.dock_pad + icon * t.magnification.max(1.35) + LABEL_GAP + label + 24.0;
        // Rounded up so that one more icon does not always mean a new swap chain.
        let (w, h) = (((w / 96.0).ceil() * 96.0).min(room), h.ceil());
        if t.dock_edge == Edge::Bottom { (w, h) } else { (h, w) }
    }

    fn frame(&self, (w, h): (f32, f32)) -> Frame {
        Frame { edge: self.edge, w, h }
    }

    /// Coordinate of a point of the surface along the edge.
    pub fn along(&self, surface: (f32, f32), at: (f32, f32)) -> f32 {
        self.frame(surface).point(at).0
    }

    pub fn away(&self, surface: (f32, f32), at: (f32, f32)) -> f32 {
        self.frame(surface).point(at).1
    }

    /// How many pinned applications come before this point of the edge.
    pub fn rank(&self, along: f32) -> usize {
        let pinned = |s: &&Slot| s.item.kind == ItemKind::App && s.item.pinned;
        self.slots.iter().filter(pinned).filter(|s| s.rest_x < along).count()
    }

    /// An icon dropped there has been pulled out of the dock.
    pub fn pulled(&self, surface: (f32, f32), at: (f32, f32)) -> bool {
        self.away(surface, at) > self.span.2 + PULL
    }

    /// What the window keeps for itself; clicks beyond go to whatever is behind.
    pub fn catch_area(&self, surface: (f32, f32), v: Visibility, moving: bool) -> Vec<Rect> {
        let f = self.frame(surface);
        let (from, to, top) = self.span;
        let hot = self.hot_area(surface, false);
        // One throws the pointer at the edge without aiming: it answers well beyond the ends of the dock. As long as the dock is
        // there, too, or it would leave under the pointer that has just called it.
        let edge = f.rect((from - AIM).max(0.0), to - from + 2.0 * AIM, 0.0, 2.0);
        if self.shown.target == 0.0 {
            // What is left of it on its way out.
            return vec![f.rect(from, to - from, 0.0, (top + 10.0).max(2.0)), edge];
        }
        let own = if self.hovering() || moving || self.drag.is_some() {
            f.rect(from - 60.0, to - from + 120.0, 0.0, 4096.0)
        } else if v == Visibility::Always {
            // The strip around the dock is reserved: there is only wallpaper to click, so the shadow can be whole.
            hot.inset(-36.0)
        } else {
            hot.inset(-10.0)
        };
        let asides = self.aside.iter().filter(|a| a.there.target > 0.0).map(|a| a.now.inset(-14.0));
        asides.chain([own, if v == Visibility::Always { own } else { edge }]).collect()
    }

    /// Area that must react to the mouse, in surface coordinates.
    pub fn hot_area(&self, surface: (f32, f32), hovering: bool) -> Rect {
        let (mut from, mut to, mut top) = self.span;
        if hovering {
            // While the wave is up, magnified icons stick out of the glass.
            (from, to, top) = (from - 8.0, to + 8.0, top * 1.55);
        }
        // Down to the last pixel of the screen: throwing the pointer at the edge must work.
        self.frame(surface).rect(from, to - from, 0.0, top)
    }

    /// Where the dock is when it is there and nobody touches it. Whether a window is in its way must depend on neither the wave
    /// nor the slide: a dock that has left would find its place free, come back, be in the way, and so on.
    pub fn rest_area(&self, surface: (f32, f32)) -> Rect {
        let (from, to, top) = self.rest;
        self.frame(surface).rect(from, to - from, 0.0, top)
    }

    /// The same with what lies beside it: all the glass there is.
    pub fn rest_glass(&self, surface: (f32, f32)) -> Rect {
        let (from, to, top) = self.rest;
        let asides = || self.aside.iter().filter(|a| a.there.target > 0.0 && a.len > 0.0);
        let (from, to) = (asides().fold(from, |v, a| v.min(a.rest.0)), asides().fold(to, |v, a| v.max(a.rest.1)));
        self.frame(surface).rect(from, to - from, 0.0, top)
    }

    pub fn hovering(&self) -> bool {
        self.hover.target > 0.0
    }

    /// What there is to say beside the dock.
    fn tell(&mut self, ui: &mut Ui, m: &Model) {
        let t = ui.t;
        let flat = self.edge == Edge::Bottom;
        let [call, count] = &mut self.aside;
        call.there.target = m.call.is_some() as u8 as f32;
        if let Some(c) = &m.call {
            let lasted = timer::show(c.lasted());
            let state = if c.muted { ui.tr(S::MicIsOff) } else { ui.tr(S::OnCall) };
            call.label = format!("{}, {state}, {lasted}", c.app);
            (call.glyph, call.ink) = if c.muted { (Glyph::MicMuted, Color::hex(0xff5147)) } else { (Glyph::Handset, Color::hex(0x35c759)) };
            (call.text, call.part) = (lasted, 0.0);
            call.actions = (Action::Panel(PanelKind::Call), Action::Call(CallOp::Mute(!c.muted)));
        }
        let here = m.timer.as_ref().filter(|_| !m.bar.counts);
        count.there.target = here.is_some() as u8 as f32;
        if let Some(c) = here {
            count.text = timer::show(c.left);
            let state = if c.runs { String::new() } else { format!(", {}", ui.tr(S::TimerRests)) };
            count.label = format!("{} {}{state}", ui.tr(S::Timer), count.text);
            (count.glyph, count.ink) = if c.runs { (Glyph::Timer, t.text) } else { (Glyph::Pause, t.text_dim) };
            count.part = c.left as f32 / c.total.max(1) as f32;
            count.actions = (Action::Panel(PanelKind::Timer), Action::Timer(Tick::Toggle));
        }
        for a in self.aside.iter_mut().filter(|a| a.there.target > 0.0) {
            // As wide whatever the figures: it would tremble once a second.
            let wide: String = a.text.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect();
            a.len = if flat { 48.0 + ui.d.measure(&wide, STRONG, 200.0).ceil() } else { 50.0 };
        }
    }

    /// `base`: from the edge of the screen to the glass; `bar_h`: how thick it is.
    fn draw_aside(&mut self, ui: &mut Ui, f: Frame, base: f32, bar_h: f32) {
        let t = ui.t;
        let flat = f.edge == Edge::Bottom;
        let thick = if flat { bar_h.min(DROP) } else { bar_h.min(58.0) };
        for (i, a) in self.aside.iter_mut().enumerate() {
            let before = i == 0;
            let beside = |(from, to, _): (f32, f32, f32)| if before { from - ASIDE - a.len } else { to + ASIDE };
            a.rest = (beside(self.rest), beside(self.rest) + a.len);
            let v = a.there.value;
            if v < 0.01 {
                continue;
            }
            // It comes out of the dock.
            let along = beside(self.span) + (1.0 - v) * if before { 1.0 } else { -1.0 } * (a.len * 0.5 + ASIDE);
            let full = f.rect(along, a.len, base + (bar_h - thick) * 0.5, thick);
            a.now = full;
            let nid = id(("aside", i));
            let touch = ui.node(Node {
                id: nid,
                rect: full,
                role: Role::Button,
                label: a.label.clone(),
                action: Some(a.actions.0.clone()),
                alt: Some(a.actions.1.clone()),
                checked: None,
                range: None,
            });
            let r = full.inset((1.0 - v.min(1.0)) * thick * 0.25 + if touch.press { 1.0 } else { 0.0 });
            let radius = if flat { r.h * 0.5 } else { r.w * 0.36 };
            let was = ui.d.opacity;
            ui.d.opacity *= v.clamp(0.0, 1.0);
            super::control::lens(ui, r, radius, 1.0, 0.0);
            if a.part > 0.0 {
                // What is left of it, as if it drained away.
                let clip = ui.d.clip;
                let left = Rect { w: r.w * a.part.min(1.0), ..r };
                ui.d.clip = Some(left);
                ui.d.fill(r.inset(1.5), radius - 1.5, t.accent.alpha(0.42));
                ui.d.clip = clip;
            }
            ui.wash(r, radius, touch, t.text);
            if flat {
                let (_, cy) = r.center();
                ui.d.glyph(a.glyph, Rect::new(r.x + 13.0, cy - 9.0, 18.0, 18.0), a.ink);
                ui.d.text(&a.text, STRONG, Rect::new(r.x + 37.0, r.y, r.w - 40.0, r.h), Align::Left, t.text);
            } else {
                let (cx, _) = r.center();
                ui.d.glyph(a.glyph, Rect::new(cx - 9.0, r.y + 7.0, 18.0, 18.0), a.ink);
                ui.d.text(&a.text, CAPTION_BOLD, Rect::new(r.x, r.bottom() - 23.0, r.w, 16.0), Align::Center, t.text);
            }
            ui.d.opacity = was;
            ui.focus_ring(nid, r, radius);
        }
    }

    pub fn draw(&mut self, ui: &mut Ui, surface: (f32, f32), room: f32, labels: bool, m: &Model) {
        let t = ui.t;
        let dt = ui.dt;
        self.edge = t.dock_edge;
        let f = self.frame(surface);
        let (w, h) = surface;
        self.tell(ui, m);
        for a in &mut self.aside {
            if ui.still {
                a.there.jump(a.there.target);
            }
            ui.moving |= a.there.step(dt);
        }
        // The dock is in the middle: what one side needs is missing on the other one as well.
        let beside = self.aside.iter().filter(|a| a.there.target > 0.0).fold(0.0f32, |v, a| v.max(a.len + ASIDE));
        let icon = self.icon(t, self.slots.len(), room - 2.0 * beside);
        let bar_h = icon + 2.0 * t.dock_pad;

        // Motion ---------------------------------------------------------------------------------------------------------
        if ui.still {
            self.shown.jump(self.shown.target);
        }
        ui.moving |= self.shown.step(dt);
        let slide = (1.0 - self.shown.value) * (bar_h + t.dock_margin + 12.0);
        // Distance from the edge of the screen to the glass.
        let base = t.dock_margin - slide;

        let probe = self.hot_area(surface, self.hover.value > 0.1);
        let over = self.shown.target > 0.0 && ui.input.pointer.is_some_and(|(x, y)| probe.contains(x, y));
        self.hover.target = (over || self.drag.is_some()) as u8 as f32;
        if let (true, Some(at)) = (over, ui.input.pointer) {
            self.cursor = f.point(at).0;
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

        let before: Option<HashMap<String, f32>> =
            self.make_room().then(|| self.slots.iter().map(|s| (s.item.key.clone(), s.rest_x)).collect());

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
        let center = f.length() * 0.5;
        dock::layout(&self.widths, t.icon_gap, center, wave, &mut self.layout);

        // Remember resting places; a slot that moved starts from where it was.
        let half = dock::rest_width(&self.widths, t.icon_gap) * 0.5;
        self.rest = (center - half - t.dock_pad, center + half + t.dock_pad, t.dock_margin + bar_h);
        let mut x = center - half;
        for (c, cw) in cells.iter().zip(&self.widths) {
            if let Cell::Item(i) = *c {
                let s = &mut self.slots[i];
                s.rest_x = x;
            }
            x += cw + t.icon_gap;
        }
        // Neighbours slide into the place that was left.
        if let Some(old) = before {
            for s in &mut self.slots {
                s.shift.value += old.get(&s.item.key).map_or(0.0, |o| o - s.rest_x);
            }
            ui.moving = true;
        }
        self.rule = cells.iter().position(|c| *c == Cell::Rule).map_or(f32::MAX, |i| self.layout.slots[i].center());
        for (c, l) in cells.iter().zip(&self.layout.slots) {
            if let Cell::Item(i) = *c {
                self.slots[i].seen = l.center();
            }
        }

        // Glass ----------------------------------------------------------------------------------------------------------
        let pane = |l: f32, r: f32| f.rect(l - t.dock_pad, r - l + 2.0 * t.dock_pad, base, bar_h);
        self.span = (self.layout.left - t.dock_pad, self.layout.right + t.dock_pad, base + bar_h);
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
            calm: 0.5,
            shadow: t.shadow * 0.8,
            opacity: 1.0,
        });
        if t.high_contrast {
            for r in [Some(self.glass), self.drop].into_iter().flatten() {
                ui.d.stroke(r, radius, 2.0, t.text);
            }
        }

        self.draw_aside(ui, f, base, bar_h);

        // Icons ----------------------------------------------------------------------------------------------------------
        let hit = if over && self.drag.is_none() { dock::hit(&self.layout, self.cursor) } else { None };
        let mut hovered = None;
        for (ci, c) in cells.iter().enumerate() {
            let l = self.layout.slots[ci];
            let i = match *c {
                Cell::Item(i) => i,
                Cell::Rule => {
                    let line = f.rect(l.center() - 0.5, 1.0, base + bar_h * 0.22, bar_h * 0.56);
                    ui.d.hairline(line, t.text.alpha(if t.high_contrast { 1.0 } else { 0.26 }));
                    continue;
                }
                Cell::Split => continue,
            };
            let s = &self.slots[i];
            let nid = id(("dock", &s.item.key));
            let mut size = l.w.max(0.0);
            let mut cx = l.center() + s.shift.value;
            let mut lift = s.launched.and_then(|a| launch_bounce(a, 5)).unwrap_or(0.0) * icon * 0.38;
            let dragged = self.drag.as_ref().filter(|d| d.key == s.item.key && !d.away);
            let away = self.drag.as_ref().is_some_and(|d| d.key == s.item.key && d.away);
            if let Some(d) = dragged {
                // It stays in the hand, away from the dock as well as along it.
                let thick = if self.edge == Edge::Bottom { h } else { w };
                let far = (d.up - base - t.dock_pad - size * 0.5).min(thick - size * 1.1 - base - t.dock_pad);
                (cx, size, lift) = (d.x + d.grab, size * 1.06, (lift + 8.0).max(if d.up > base + bar_h { far } else { 0.0 }));
            }
            let out = !s.item.pinned && !s.item.running;
            let leaving = dragged.is_some_and(|d| d.pinned && (out || d.up > self.span.2 + PULL));
            if size < 2.0 {
                continue;
            }
            let up = base + t.dock_pad + lift;
            let rect = f.rect(cx - size * 0.5, size, up, size);
            let cell = f.rect(l.x - t.icon_gap * 0.5, l.w + t.icon_gap, 0.0, (up + size).max(base + bar_h));
            let (action, alt) = match s.item.kind {
                ItemKind::App => (Action::Activate(s.item.key.clone()), Action::DockMenu(s.item.key.clone())),
                ItemKind::Launcher => (Action::Panel(PanelKind::Launcher), Action::DockMenu(s.item.key.clone())),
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
                hovered = Some((s.item.key.clone(), s.item.name.clone(), cx, up + size));
            }

            if leaving {
                hovered = Some((String::new(), ui.tr(S::PullOut).to_owned(), cx, base + bar_h));
            }
            ui.d.opacity = s.presence.value.clamp(0.0, 1.0)
                * if leaving {
                    0.45
                } else if away {
                    0.35
                } else {
                    1.0
                };
            let r = if touch.press && dragged.is_none() { rect.inset(size * 0.025) } else { rect };
            draw_item(ui, &s.item, r);
            if app && s.active.value > 0.01 {
                let iw = t.indicator * if s.item.active { 1.0 } else { 4.0 / t.indicator.max(4.0) };
                let k = s.active.value;
                let y = base + t.dock_pad * 0.5 - 1.5;
                let c = if s.item.active && t.indicator > 4.0 { t.accent.mix(t.text, 0.25) } else { t.text.alpha(0.85) };
                ui.d.fill(f.rect(l.center() - iw * k * 0.5, iw * k, y, 3.0), 1.5, c.fade(k));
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
            Some((s.item.key.clone(), s.item.name.clone(), self.layout.slots[ci].center(), base + t.dock_pad + self.layout.slots[ci].w))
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
        if let (Some((_, name, cx, up)), true) = (named, self.label.value > 0.01) {
            let tw = ui.d.measure(&name, BODY_MEDIUM, if self.edge == Edge::Bottom { 320.0 } else { LABEL_W - 40.0 });
            let lw = tw + 24.0;
            let r = match self.edge {
                Edge::Bottom => {
                    let x = (cx - lw * 0.5).clamp(8.0, (w - lw - 8.0).max(8.0));
                    Rect::new(x, h - up - LABEL_GAP - LABEL_H, lw, LABEL_H)
                }
                Edge::Left => Rect::new(up + LABEL_GAP, cx - LABEL_H * 0.5, lw, LABEL_H),
                Edge::Right => Rect::new(w - up - LABEL_GAP - lw, cx - LABEL_H * 0.5, lw, LABEL_H),
            };
            ui.d.opacity = self.label.value;
            ui.d.glass(GlassSpec {
                rect: r,
                second: None,
                radius: LABEL_H * 0.5,
                reach: 0.0,
                optics: oedess_core::style::Optics { bezel: 9.0, ..t.panel },
                // A label may float over any window, where there is no system blur to help: keep it nearly opaque.
                picture: 1.0,
                calm: 1.0,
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

fn draw_item(ui: &mut Ui, item: &DockItem, r: Rect) {
    let glyph = match item.kind {
        ItemKind::Trash if item.running => Glyph::BinFull,
        ItemKind::Trash => Glyph::Bin,
        ItemKind::Launcher => Glyph::Grid,
        ItemKind::App => Glyph::App,
    };
    draw_icon(ui, item.icon, glyph, r);
}

/// An application icon in the look chosen for all of them. `glyph` stands in when there is no picture (yet).
pub fn draw_icon(ui: &mut Ui, icon: Option<IconId>, glyph: Glyph, r: Rect) {
    let t = ui.t;
    let radius = r.w * t.icon_radius;
    let info = icon.and_then(|i| ui.d.icons.info(i));
    let (Some(id), Some(info)) = (icon, info) else {
        let ink = if t.icon_look == IconLook::Lens {
            drop_of(ui, r, radius);
            return ui.d.glyph(glyph, r.inset(r.w * 0.24), t.text);
        } else if matches!(t.icon_look, IconLook::Mono | IconLook::Tinted) {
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
        IconLook::Lens => {
            drop_of(ui, r, radius);
            // One that fills its square is a picture of its own: smaller, it would be a stamp on a stone.
            let (inner, round) = if info.full_bleed { (r.inset(r.w * 0.13), radius * 0.74) } else { (r.inset(r.w * 0.16), 0.0) };
            ui.d.icon(IconDraw { id, rect: inner, radius: round, glyph: 0.0, ink: Color::WHITE, opacity: 1.0 });
        }
        IconLook::Mono | IconLook::Tinted => {
            let ink = pane(ui, r, radius);
            sheen(ui, r, radius);
            let inner = if info.full_bleed { r } else { r.inset(r.w * 0.19) };
            glyph(ink, ui, inner);
        }
    }
}

/// A pebble of real glass, that bends what is behind the dock.
fn drop_of(ui: &mut Ui, r: Rect, radius: f32) {
    let t = ui.t;
    // Nothing to ask of the system for so small a piece: what it lies on has done so.
    let asked = ui.d.panes.len();
    ui.d.glass(GlassSpec {
        rect: r,
        second: None,
        radius,
        reach: 0.0,
        optics: Optics { bezel: r.w * 0.30, refraction: t.dock.refraction.max(0.7), hollow: t.hollow * 0.5, ..t.dock },
        picture: ui.picture,
        calm: 0.35,
        shadow: t.shadow * 0.45,
        opacity: 1.0,
    });
    ui.d.panes.truncate(asked);
}

/// A small pane of clear or tinted glass, for the monochrome looks. Returns the colour to draw on it.
fn pane(ui: &mut Ui, r: Rect, radius: f32) -> Color {
    let t = ui.t;
    let tinted = t.icon_look == IconLook::Tinted;
    let (base, top, foot) = match (tinted, t.dark) {
        (true, _) => (t.accent, 0.34, 0.20),
        (_, true) => (Color::WHITE, 0.17, 0.08),
        // Milk: dark on the bare glass would be lost over a dark or a colourful wallpaper.
        _ => (Color::WHITE, 0.58, 0.44),
    };
    ui.d.gradient(r, radius, base.alpha(top), base.alpha(foot));
    if tinted && t.dark { t.accent.mix(Color::WHITE, 0.72) } else { t.text.alpha(1.0) }
}

fn tile(ui: &mut Ui, r: Rect, radius: f32, dark: bool) {
    if dark {
        // Smoked glass: enough of a ground for any colour, and what is behind still shows.
        ui.d.gradient(r, radius, Color::hex(0x2b313b).alpha(0.46), Color::hex(0x12151a).alpha(0.56));
    } else {
        ui.d.gradient(r, radius, Color::hex(0xffffff).alpha(0.94), Color::hex(0xe6eaf0).alpha(0.90));
    }
}

fn sheen(ui: &mut Ui, r: Rect, radius: f32) {
    ui.d.stroke(r, radius, 1.0, Color::WHITE.alpha(0.20));
}

#[cfg(test)]
mod tests {
    use oedess_core::config::Config;
    use oedess_core::style::System;
    use oedess_core::text::Lang;

    use super::*;
    use crate::gfx::draw::Target;
    use crate::paint::{Env, Painter};
    use crate::ui::{Fades, Input};

    struct Hand {
        p: Painter,
        theme: Theme,
        v: DockView,
        input: Input,
        nodes: Vec<Node>,
        model: Model,
    }

    const ROOM: f32 = 1920.0;

    impl Hand {
        /// `names`: the applications. In capitals: pinned. With a dot: running.
        fn new(edge: Edge, names: &[&str]) -> Self {
            let mut c = Config::default();
            c.dock.position = edge;
            let item = |key: &str, kind, pinned, running| DockItem {
                key: key.into(),
                name: key.into(),
                icon: None,
                kind,
                pinned,
                running,
                active: false,
            };
            let app = |n: &&str| {
                let key = n.trim_end_matches('.');
                item(key, ItemKind::App, key.chars().all(char::is_uppercase), n.ends_with('.'))
            };
            let mut items = vec![item("launcher", ItemKind::Launcher, true, false)];
            items.extend(names.iter().map(app));
            items.push(item("trash", ItemKind::Trash, true, false));
            let mut v = DockView::default();
            v.sync(&items, true);
            let theme = Theme::resolve(&c, &System::default());
            let mut me = Self {
                p: Painter::new("Segoe UI", 1.0).unwrap(),
                theme,
                v,
                input: Input::default(),
                nodes: Vec::new(),
                model: Model::default(),
            };
            me.frames(2);
            me
        }

        fn size(&self) -> (f32, f32) {
            self.v.size(&self.theme, self.v.slots.len(), ROOM)
        }

        fn frames(&mut self, n: usize) {
            let size = self.size();
            let tex = self.p.gfx.texture(size.0 as u32, size.1 as u32, None, true).unwrap();
            let rtv = tex.rtv.clone().unwrap();
            for _ in 0..n {
                let target = Target { rtv: &rtv, size, origin: (0.0, 0.0), scale: 1.0, clear: true, backdrop: [0.0; 4] };
                let env = Env {
                    backdrop: None,
                    theme: &self.theme,
                    lang: Lang::En,
                    input: &self.input,
                    fades: &mut Fades::default(),
                    dt: 1.0 / 60.0,
                    still: false,
                    lamp: false,
                    picture: 0.0,
                };
                self.nodes = self.p.paint(&target, env, |ui| self.v.draw(ui, size, ROOM, true, &self.model)).unwrap().nodes;
            }
        }

        fn point(&mut self, at: (f32, f32)) {
            self.input.pointer = Some(at);
            let size = self.size();
            let (x, up) = (self.v.along(size, at), self.v.away(size, at));
            if let Some(d) = &mut self.v.drag {
                (d.x, d.up) = (x, up);
            }
        }

        fn middle(&self, key: &str) -> (f32, f32) {
            self.nodes.iter().find(|n| n.id == id(("dock", key))).unwrap().rect.center()
        }

        /// Takes `key` to where `to` is, the way `App::pointer_moved` does, and says how the applications end up.
        fn carry(&mut self, key: &str, to: &str) -> (Vec<String>, bool) {
            self.point(self.middle(key));
            self.frames(30);
            let (from, end) = (self.middle(key), self.middle(to));
            let size = self.size();
            let pinned = self.v.is_pinned(key);
            self.v.drag =
                Some(Drag { key: key.into(), x: self.v.along(size, from), up: self.v.away(size, from), grab: 0.0, pinned, away: false });
            for i in 1..=20 {
                let k = i as f32 / 20.0;
                self.point((from.0 + (end.0 - from.0) * k, from.1 + (end.1 - from.1) * k));
                self.frames(1);
            }
            self.frames(30);
            let l = self.v.landing().unwrap();
            self.v.drag = None;
            (l.order, l.pinned)
        }
    }

    #[test]
    fn what_goes_on_lies_beside_the_dock() {
        for edge in [Edge::Bottom, Edge::Left, Edge::Right] {
            let mut h = Hand::new(edge, &["A", "B", "c."]);
            let size = h.size();
            let bare = h.v.rest_glass(size);
            h.model.timer = Some(crate::model::Ticking { left: 296, total: 600, runs: true });
            h.frames(90);
            let place = |h: &Hand, a: Action| h.nodes.iter().find(|n| n.action.as_ref() == Some(&a)).map(|n| n.rect);
            let timer = place(&h, Action::Panel(PanelKind::Timer)).unwrap();
            let end = |r: Rect| if edge == Edge::Bottom { (r.x, r.right()) } else { (r.y, r.bottom()) };
            assert!(end(timer).0 > end(bare).1 && end(timer).1 <= if edge == Edge::Bottom { size.0 } else { size.1 }, "{edge:?}");
            // Where a window is in the way of the dock does not change, what its glass covers does.
            assert_eq!(end(h.v.rest_area(size)), end(bare));
            assert!(end(h.v.rest_glass(size)).1 >= end(timer).1 - 0.5);
            // It can be clicked.
            let (x, y) = timer.center();
            assert!(h.v.catch_area(size, Visibility::Smart, false).iter().any(|r| r.contains(x, y)), "{edge:?}");
            // In the bar: not here as well.
            h.model.bar.counts = true;
            h.frames(120);
            assert!(place(&h, Action::Panel(PanelKind::Timer)).is_none());
            h.model.timer = None;
            h.frames(1);
            assert!(place(&h, Action::Panel(PanelKind::Timer)).is_none() && end(h.v.rest_glass(size)) == end(bare));
        }
    }

    #[test]
    fn icons_go_where_they_are_carried() {
        for edge in [Edge::Bottom, Edge::Left, Edge::Right] {
            let said = |(order, pinned): (Vec<String>, bool)| (order.join(" "), pinned);
            let take = |names: &[&str], key, to| said(Hand::new(edge, names).carry(key, to));
            // None of them is open: what the dock is like when the computer has just started.
            assert_eq!(take(&["A", "B", "C", "D"], "A", "C"), ("B C A D".into(), true), "{edge:?}");
            assert_eq!(take(&["A", "B", "C", "D"], "D", "A"), ("D A B C".into(), true), "{edge:?}");
            assert_eq!(take(&["A.", "B", "C.", "D"], "B", "C"), ("A C B D".into(), true), "{edge:?}");
            // Open ones have their own side, and come over.
            assert_eq!(take(&["A", "B", "c.", "d."], "d", "c"), ("A B d c".into(), false), "{edge:?}");
            assert_eq!(take(&["A", "B", "c.", "d."], "d", "A"), ("d A B c".into(), true), "{edge:?}");
            assert_eq!(take(&["A.", "B", "c.", "d."], "A", "c"), ("B c A d".into(), false), "{edge:?}");
            // One that is not open has no place there: it leaves the dock.
            assert_eq!(take(&["A", "B", "c."], "B", "c"), ("A c B".into(), false), "{edge:?}");
            assert_eq!(take(&["A", "B", "c.", "d."], "A", "c"), ("B c A d".into(), false), "{edge:?}");
        }
    }
}
