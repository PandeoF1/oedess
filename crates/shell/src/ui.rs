//! A small immediate-mode layer: a view draws itself and declares what can be clicked in the same pass.
//!
//! The declared nodes serve three purposes: mouse hit-testing, keyboard focus, and the accessibility tree that screen
//! readers see. A control that can be clicked is therefore always reachable and always named.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use oedess_core::color::Color;
use oedess_core::config::Mirror;
use oedess_core::field::Field;
use oedess_core::geom::Rect;
use oedess_core::motion::Spring;
use oedess_core::style::{Light, Theme};
use oedess_core::text::{Lang, S};

use crate::gfx::atlas::{TextStyle, Weight};
use crate::gfx::draw::{Align, Draw};
use crate::gfx::glyphs::Glyph;
use crate::model::Action;

pub type Id = u64;

pub fn id(v: impl Hash) -> Id {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    // 0 is the accessibility root, and some screen readers dislike ids above 63 bits.
    (h.finish() >> 1) | 1
}

pub const CAPTION: TextStyle = TextStyle::new(11.0, Weight::Regular);
pub const CAPTION_BOLD: TextStyle = TextStyle::new(11.0, Weight::Semibold);
pub const BODY: TextStyle = TextStyle::new(13.0, Weight::Regular);
pub const BODY_MEDIUM: TextStyle = TextStyle::new(13.0, Weight::Medium);
pub const STRONG: TextStyle = TextStyle::new(13.0, Weight::Semibold);
pub const TITLE: TextStyle = TextStyle::new(20.0, Weight::Semibold);
pub const DISPLAY: TextStyle = TextStyle::new(32.0, Weight::Semibold);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Button,
    MenuItem,
    Toggle,
    Choice,
    Slider,
    Text,
    /// Where typed text goes.
    Field,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub value: f32,
    pub min: f32,
    pub max: f32,
}

/// Turns a slider position into the action that stores it.
pub type OnSlide = fn(f32) -> Action;

#[derive(Clone, Debug)]
pub struct Node {
    pub id: Id,
    pub rect: Rect,
    pub role: Role,
    pub label: String,
    pub action: Option<Action>,
    /// Right click, or the menu key.
    pub alt: Option<Action>,
    pub checked: Option<bool>,
    pub range: Option<(Range, OnSlide)>,
}

/// Pointer and keyboard state of one surface.
#[derive(Clone, Debug, Default)]
pub struct Input {
    pub pointer: Option<(f32, f32)>,
    pub pressed: Option<Id>,
    pub focus: Option<Id>,
    /// The focus ring only shows once the keyboard has been used.
    pub keyboard: bool,
}

#[derive(Default)]
pub struct Fades {
    map: HashMap<Id, Spring>,
    lamp: Option<(Spring, (f32, f32))>,
}

impl Fades {
    /// The light the pointer carries: where, and how strong. It dies out where the pointer left.
    pub fn lamp(&mut self, pointer: Option<(f32, f32)>, dt: f32, instant: bool, moving: &mut bool) -> [f32; 3] {
        if pointer.is_none() && self.lamp.is_none() {
            return [0.0; 3];
        }
        let (s, at) = self.lamp.get_or_insert((Spring::new(0.0, 0.30, 1.0), (0.0, 0.0)));
        *at = pointer.unwrap_or(*at);
        s.target = pointer.is_some() as u8 as f32;
        if instant {
            s.jump(s.target);
        }
        let more = s.step(dt);
        *moving |= more;
        let out = [at.0, at.1, s.value.clamp(0.0, 1.0)];
        if !more && pointer.is_none() {
            self.lamp = None;
        }
        out
    }

    fn get(&mut self, id: Id, on: bool, dt: f32, instant: bool, moving: &mut bool) -> f32 {
        let target = on as u8 as f32;
        if !on && !self.map.contains_key(&id) {
            return 0.0;
        }
        let s = self.map.entry(id).or_insert(Spring::new(0.0, 0.16, 1.0));
        s.target = target;
        if instant {
            s.jump(target);
        }
        if s.step(dt) {
            *moving = true;
        } else if !on {
            self.map.remove(&id);
            return 0.0;
        }
        s.value
    }
}

#[derive(Clone, Copy)]
pub struct Touch {
    /// 0..=1, animated.
    pub hover: f32,
    pub press: bool,
}

pub struct Ui<'a> {
    pub d: Draw<'a>,
    pub t: &'a Theme,
    pub lang: Lang,
    pub input: &'a Input,
    pub fades: &'a mut Fades,
    pub nodes: Vec<Node>,
    pub dt: f32,
    /// Skip decorative motion.
    pub still: bool,
    /// Set by anything that wants another frame.
    pub moving: bool,
    /// The refracted picture shows through; false when the system blur has to do it.
    pub picture: f32,
}

impl Ui<'_> {
    pub fn tr(&self, s: S) -> &'static str {
        s.get(self.lang)
    }

    /// Draws something with another theme than the rest.
    pub fn dressed(&mut self, t: &Theme, f: impl for<'x> FnOnce(&mut Ui<'x>)) {
        let own = self.t;
        // SAFETY: `f` does not know how long the theme lives, and so cannot keep it; it is out of here before `t` is gone.
        self.t = unsafe { &*std::ptr::from_ref(t) };
        f(self);
        self.t = own;
    }

    /// The glass drawn from now on reflects the pointer, if it may.
    pub fn mirror(&mut self) {
        if self.t.mirror == Mirror::Off || self.d.mirror {
            return;
        }
        self.d.mirror = true;
        // Nobody has looked for it yet.
        if self.t.panel.light != Light::Aurora {
            self.d.lamp = self.fades.lamp(self.input.pointer, self.dt, self.still, &mut self.moving);
        }
    }

    pub fn hovered(&self, r: Rect) -> bool {
        self.input.pointer.is_some_and(|(x, y)| r.contains(x, y))
    }

    pub fn node(&mut self, mut n: Node) -> Touch {
        // What is cut off cannot be clicked either.
        if let Some(c) = self.d.clip {
            let (x, y) = (n.rect.x.max(c.x), n.rect.y.max(c.y));
            n.rect = Rect::new(x, y, (n.rect.right().min(c.right()) - x).max(0.0), (n.rect.bottom().min(c.bottom()) - y).max(0.0));
        }
        let id = n.id;
        // A press keeps the control lit even if the pointer slides off it a little.
        let over = self.input.pressed.map_or_else(|| self.hovered(n.rect), |p| p == id);
        let active = n.action.is_some() || n.range.is_some();
        let hover = self.fades.get(id, over && active, self.dt, self.still, &mut self.moving);
        self.nodes.push(n);
        Touch { hover, press: self.input.pressed == Some(id) }
    }

    pub fn button(&mut self, id: Id, rect: Rect, label: &str, action: Action) -> Touch {
        self.node(Node { id, rect, role: Role::Button, label: label.into(), action: Some(action), alt: None, checked: None, range: None })
    }

    pub fn label(&mut self, id: Id, rect: Rect, text: String) {
        self.nodes.push(Node { id, rect, role: Role::Text, label: text, action: None, alt: None, checked: None, range: None });
    }

    pub fn focus_ring(&mut self, id: Id, r: Rect, radius: f32) {
        if self.input.keyboard && self.input.focus == Some(id) {
            let c = if self.t.high_contrast { self.t.text } else { self.t.accent };
            self.d.stroke(r.inset(-2.5), radius + 2.5, 2.0, c);
        }
    }

    /// The line being written: its text, what is selected of it, and the caret, which is always in sight.
    pub fn writing(&mut self, f: &Field, style: TextStyle, r: Rect, ink: Color) {
        const WIDE: f32 = 6000.0;
        let mut from = 0;
        while self.d.measure(&f.text[from..f.caret], style, WIDE) > r.w - 2.0 {
            from += f.text[from..].chars().next().map_or(1, char::len_utf8);
        }
        let mut x = |to: usize| r.x + self.d.measure(&f.text[from..to.max(from)], style, WIDE).min(r.w);
        let (caret, chosen) = (x(f.caret), f.selection().map(|(a, b)| (x(a), x(b))));
        let h = (r.h - 2.0).min(18.0);
        let line = Rect::new(r.x, r.y + (r.h - h) * 0.5, r.w, h);
        if let Some((a, b)) = chosen {
            self.d.fill(Rect::new(a, line.y, b - a, h), 2.0, self.t.accent.alpha(0.55));
        }
        self.d.text(&f.text[from..], style, r, Align::Left, ink);
        self.d.fill(Rect::new(caret, line.y, 1.5, h), 0.7, self.t.accent);
    }

    /// Hover and press background.
    pub fn wash(&mut self, r: Rect, radius: f32, t: Touch, ink: Color) {
        let a = t.hover * if t.press { 0.20 } else { 0.12 };
        if a > 0.003 {
            self.d.fill(r, radius, ink.alpha(a));
        }
    }

    pub fn toggle(&mut self, id: Id, r: Rect, label: &str, on: bool, action: Action) {
        let t = self.node(Node {
            id,
            rect: r,
            role: Role::Toggle,
            label: label.into(),
            action: Some(action),
            alt: None,
            checked: Some(on),
            range: None,
        });
        let k = self.fades.get(id ^ 1 << 40, on, self.dt, self.still, &mut self.moving);
        let track = self.t.track.mix(self.t.accent, k);
        self.d.fill(r, r.h * 0.5, track);
        if self.t.high_contrast {
            self.d.stroke(r, r.h * 0.5, 1.0, self.t.text);
        }
        let stretch = if t.press { 4.0 } else { 0.0 };
        let knob_w = r.h - 4.0 + stretch;
        let x = r.x + 2.0 + (r.w - 4.0 - knob_w) * k;
        let knob = Rect::new(x, r.y + 2.0, knob_w, r.h - 4.0);
        self.d.shadow(knob, None, knob.h * 0.5, 2.5, 1.0, 0.0, Color::BLACK.alpha(0.28));
        self.d.fill(knob, knob.h * 0.5, if self.t.high_contrast && !on { self.t.text } else { Color::WHITE });
        self.focus_ring(id, r, r.h * 0.5);
    }

    /// A row of mutually exclusive choices with a thumb that slides between them.
    pub fn segmented(&mut self, key: &'static str, r: Rect, options: &[(&str, bool, Action)], thumbs: &mut HashMap<&'static str, Spring>) {
        let w = r.w / options.len() as f32;
        self.d.fill(r, 9.0, self.t.track.fade(0.75));
        let selected = options.iter().position(|o| o.1);
        if let Some(i) = selected {
            let s = thumbs.entry(key).or_insert(Spring::new(i as f32, 0.28, 0.88));
            s.target = i as f32;
            if self.still {
                s.jump(i as f32);
            }
            self.moving |= s.step(self.dt);
            let thumb = Rect::new(r.x + w * s.value, r.y, w, r.h).inset(2.0);
            let c = if self.t.dark { Color::WHITE.alpha(0.20) } else { Color::WHITE };
            self.d.shadow(thumb, None, 7.0, 3.0, 1.0, 0.0, Color::BLACK.alpha(0.18));
            self.d.fill(thumb, 7.0, c);
            if self.t.high_contrast {
                self.d.stroke(thumb, 7.0, 2.0, self.t.text);
            }
        }
        for (i, (label, on, action)) in options.iter().enumerate() {
            let cell = Rect::new(r.x + w * i as f32, r.y, w, r.h);
            let nid = id((key, i));
            let t = self.node(Node {
                id: nid,
                rect: cell,
                role: Role::Choice,
                label: (*label).into(),
                action: Some(action.clone()),
                alt: None,
                checked: Some(*on),
                range: None,
            });
            if !on {
                self.wash(cell.inset(2.0), 7.0, t, self.t.text);
            }
            let c = if *on { self.t.text } else { self.t.text_dim };
            self.d.text(label, if *on { BODY_MEDIUM } else { BODY }, cell.inset_xy(4.0, 0.0), Align::Center, c);
            self.focus_ring(nid, cell.inset(2.0), 7.0);
        }
    }

    pub fn slider(&mut self, nid: Id, r: Rect, label: &str, range: Range, on: OnSlide) {
        let t = self.node(Node {
            id: nid,
            rect: r.inset_xy(-4.0, 0.0),
            role: Role::Slider,
            label: label.into(),
            action: None,
            alt: None,
            checked: None,
            range: Some((range, on)),
        });
        let k = ((range.value - range.min) / (range.max - range.min)).clamp(0.0, 1.0);
        let cy = r.y + r.h * 0.5;
        let track = Rect::new(r.x, cy - 2.5, r.w, 5.0);
        self.d.fill(track, 2.5, self.t.track);
        let knob = 18.0 + 2.0 * t.hover;
        let x = r.x + knob * 0.5 + (r.w - knob) * k;
        self.d.fill(Rect::new(r.x, track.y, (x - r.x).max(5.0), 5.0), 2.5, self.t.accent);
        let kr = Rect::new(x - knob * 0.5, cy - knob * 0.5, knob, knob);
        self.d.shadow(kr, None, knob * 0.5, 3.0, 1.0, 0.0, Color::BLACK.alpha(0.30));
        self.d.fill(kr, knob * 0.5, Color::WHITE);
        self.focus_ring(nid, kr, knob * 0.5);
    }

    pub fn icon_button(&mut self, nid: Id, r: Rect, g: Glyph, size: f32, label: &str, action: Action) {
        let t = self.button(nid, r, label, action);
        self.wash(r, r.h * 0.5, t, self.t.text);
        let (cx, cy) = r.center();
        self.d.glyph(g, Rect::new(cx - size * 0.5, cy - size * 0.5, size, size), self.t.text);
        self.focus_ring(nid, r, r.h * 0.5);
    }
}
