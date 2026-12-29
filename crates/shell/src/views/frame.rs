//! What a terminal and a file window have in common: the glass, the tabs that stand for a title bar, a small menu, and a
//! question before something is lost.

use oedess_core::geom::Rect;
use oedess_core::style::Optics;
use oedess_core::text::S;

use crate::gfx::draw::{Align, GlassSpec};
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Do};
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, Node, Role, STRONG, Ui, id};

/// Height of the tabs.
pub const STRIP: f32 = 46.0;
const BUTTON: f32 = 34.0;
const ROW: f32 = 30.0;
const RULE: f32 = 9.0;

/// A choice of a small menu. Without an action it is a line between two groups.
#[derive(Clone, Debug)]
pub struct Choice {
    pub label: String,
    pub hint: &'static str,
    pub action: Option<Do>,
    pub checked: bool,
}

impl Choice {
    pub fn new(label: impl Into<String>, hint: &'static str, action: Do) -> Self {
        Self { label: label.into(), hint, action: Some(action), checked: false }
    }

    pub fn rule() -> Self {
        Self { label: String::new(), hint: "", action: None, checked: false }
    }

    fn height(&self) -> f32 {
        if self.action.is_some() { ROW } else { RULE }
    }
}

/// A small menu inside the window.
#[derive(Clone, Debug)]
pub struct Pop {
    pub at: (f32, f32),
    pub choices: Vec<Choice>,
}

pub struct Frame<'a> {
    pub tabs: Vec<&'a str>,
    pub glyph: Glyph,
    pub at: usize,
    /// There are other kinds of tab to choose from.
    pub kinds: bool,
    pub zoomed: bool,
    /// The window has the keyboard.
    pub front: bool,
}

/// The glass itself, that everything else is drawn on. `veil`: how much of a plain colour is laid over it, for what is read.
pub fn ground(ui: &mut Ui, size: (f32, f32), zoomed: bool, veil: f32) {
    let t = ui.t;
    let r = Rect::new(0.0, 0.0, size.0, size.1);
    let tint = t.window.tint;
    // One veil in the glass, rather than another layer over its rim.
    let a = 1.0 - (1.0 - tint.a) * (1.0 - veil);
    ui.d.glass(GlassSpec {
        rect: if zoomed { r.inset(-40.0) } else { r },
        second: None,
        // As the system cuts the corners.
        radius: if zoomed { 0.0 } else { 8.0 },
        reach: 0.0,
        optics: Optics { tint: tint.alpha(a), bezel: t.window.bezel * 0.65, ..t.window },
        picture: ui.picture,
        calm: 1.0,
        shadow: 0.0,
        opacity: 1.0,
    });
    if t.high_contrast {
        ui.d.stroke(r.inset(1.0), 8.0, 2.0, t.text);
    }
}

fn act(d: Do) -> Action {
    Action::Suite(d)
}

pub fn strip(ui: &mut Ui, f: &Frame, width: f32) {
    let t = ui.t;
    let ink = if f.front { t.text } else { t.text_dim };
    let y = (STRIP - BUTTON) * 0.5 + 1.0;
    let right = width - 8.0 - 3.0 * BUTTON;
    let extra = if f.kinds { 24.0 } else { 0.0 };
    let room = (right - 10.0 - BUTTON - extra - 40.0).max(60.0);
    let w = (room / f.tabs.len() as f32).clamp(44.0, 210.0);
    let mut x = 10.0;
    for (i, name) in f.tabs.iter().enumerate() {
        let r = Rect::new(x, y, w - 4.0, BUTTON);
        if r.right() > right - BUTTON - extra {
            break;
        }
        x += w;
        let nid = id(("tab", i));
        let on = i == f.at;
        let touch = ui.node(Node {
            id: nid,
            rect: r,
            role: Role::Choice,
            label: (*name).into(),
            action: Some(act(Do::Tab(i))),
            alt: None,
            checked: Some(on),
            range: None,
        });
        if on && f.tabs.len() > 1 {
            ui.d.fill(r, 10.0, t.text.alpha(if t.dark { 0.12 } else { 0.10 }));
            ui.d.stroke(r, 10.0, 1.0, t.text.alpha(0.10));
        } else if !on {
            ui.wash(r, 10.0, touch, t.text);
        }
        let c = if on { ink } else { t.text_dim };
        ui.d.glyph(f.glyph, Rect::new(r.x + 10.0, r.y + 9.0, 16.0, 16.0), if on { t.accent.mix(ink, 0.35) } else { c });
        let close = f.tabs.len() > 1 && r.w > 90.0;
        let end = if close { 30.0 } else { 8.0 };
        ui.d.text(name, if on { BODY_MEDIUM } else { BODY }, Rect::new(r.x + 33.0, r.y, r.w - 33.0 - end, r.h), Align::Left, c);
        ui.focus_ring(nid, r, 10.0);
        if close {
            let label = ui.tr(S::Close);
            let c = Rect::new(r.right() - 27.0, r.y + 7.0, 20.0, 20.0);
            ui.icon_button(id(("close", i)), c, Glyph::Close, 11.0, label, act(Do::CloseTab(i)));
        }
    }
    let plus = Rect::new(x + 2.0, y + 3.0, 28.0, 28.0);
    let label = ui.tr(S::NewTab);
    ui.icon_button(id("new-tab"), plus, Glyph::Plus, 14.0, label, act(Do::NewTab));
    if f.kinds {
        let label = ui.tr(S::OtherShells);
        let r = Rect::new(plus.right(), y + 3.0, 22.0, 28.0);
        ui.icon_button(id("shells"), r, Glyph::Down, 11.0, label, act(Do::Shells));
    }

    buttons(ui, width, f.zoomed, ink);
}

/// What every window has at its upper right corner. Returns where that begins.
pub fn buttons(ui: &mut Ui, width: f32, zoomed: bool, ink: oedess_core::color::Color) -> f32 {
    let t = ui.t;
    let y = (STRIP - BUTTON) * 0.5 + 1.0;
    let right = width - 8.0 - 3.0 * BUTTON;
    let buttons = [
        (Glyph::Minus, S::Minimize, Do::Minimize),
        (if zoomed { Glyph::Squares } else { Glyph::Square }, S::Maximize, Do::Maximize),
        (Glyph::Close, S::Close, Do::Close),
    ];
    for (i, (g, s, d)) in buttons.into_iter().enumerate() {
        let r = Rect::new(right + BUTTON * i as f32 + 2.0, y + 2.0, 30.0, 30.0);
        let (nid, label) = (id(("window", i)), ui.tr(s));
        let last = i == 2;
        let touch = ui.button(nid, r, label, act(d));
        if last && touch.hover > 0.0 {
            ui.d.fill(r, 15.0, oedess_core::color::Color::hex(0xe5484d).fade(touch.hover));
        } else {
            ui.wash(r, 15.0, touch, t.text);
        }
        ui.d.glyph(g, r.inset(8.0), ink);
        ui.focus_ring(nid, r, 15.0);
    }
    right
}

/// A plain pane over the content. Glass would show what lies behind the window there, not what lies under the pane.
pub fn sheet(ui: &mut Ui, r: Rect, radius: f32) {
    let t = ui.t;
    ui.d.shadow(r, None, radius, 18.0, 6.0, 0.0, oedess_core::color::Color::BLACK.alpha(t.shadow));
    ui.d.fill(r, radius, t.window.tint.alpha(1.0).mix(t.text.alpha(1.0), 0.05));
    ui.d.stroke(r, radius, 1.0, t.hairline);
}

/// Everything under the menu is out of reach while it is open: the click that misses it only closes it.
pub fn pop(ui: &mut Ui, p: &Pop, size: (f32, f32)) {
    ui.nodes.clear();
    let t = ui.t;
    let hints = p.choices.iter().any(|c| !c.hint.is_empty());
    let widest = p.choices.iter().map(|c| ui.d.measure(&c.label, BODY, 400.0)).fold(120.0, f32::max);
    let w = widest + if hints { 120.0 } else { 56.0 };
    let h = p.choices.iter().map(Choice::height).sum::<f32>() + 12.0;
    let x = p.at.0.min(size.0 - w - 8.0).max(8.0);
    let y = p.at.1.min(size.1 - h - 8.0).max(8.0);
    sheet(ui, Rect::new(x, y, w, h), 12.0);
    let mut at = y + 6.0;
    for (i, c) in p.choices.iter().enumerate() {
        let r = Rect::new(x + 6.0, at, w - 12.0, c.height());
        at += r.h;
        let Some(d) = &c.action else {
            ui.d.hairline(Rect::new(r.x + 8.0, r.y + r.h * 0.5, r.w - 16.0, 0.0), t.hairline);
            continue;
        };
        let nid = id(("choice", i));
        let touch = ui.node(Node {
            id: nid,
            rect: r,
            role: Role::MenuItem,
            label: c.label.clone(),
            action: Some(act(d.clone())),
            alt: None,
            checked: c.checked.then_some(true),
            range: None,
        });
        if touch.hover > 0.0 {
            ui.d.fill(r, 8.0, t.accent.fade(touch.hover));
        }
        let ink = t.text.mix(t.on_accent, touch.hover);
        if c.checked {
            ui.d.glyph(Glyph::Check, Rect::new(r.x + 7.0, r.y + 8.5, 13.0, 13.0), ink);
        }
        ui.d.text(&c.label, BODY, Rect::new(r.x + 26.0, r.y, r.w - 34.0, r.h), Align::Left, ink);
        ui.d.text(c.hint, CAPTION, Rect::new(r.x + 26.0, r.y, r.w - 36.0, r.h), Align::Right, t.text_dim.mix(t.on_accent, touch.hover));
        ui.focus_ring(nid, r, 8.0);
    }
}

/// Before something is lost, or done that one may not want. `grave`: yes is the dangerous answer.
pub fn question(ui: &mut Ui, title: &str, hint: &str, yes: &str, grave: bool, size: (f32, f32)) {
    ui.nodes.clear();
    let t = ui.t;
    ui.d.fill(Rect::new(0.0, 0.0, size.0, size.1), 8.0, oedess_core::color::Color::BLACK.alpha(0.35));
    let (w, h) = (380.0f32.min(size.0 - 32.0), 148.0);
    let r = Rect::new((size.0 - w) * 0.5, (size.1 - h) * 0.42, w, h);
    sheet(ui, r, 16.0);
    ui.label(id("question"), Rect::new(r.x, r.y, r.w, 80.0), format!("{title} {hint}"));
    ui.d.text(title, STRONG, Rect::new(r.x + 20.0, r.y + 18.0, w - 40.0, 22.0), Align::Left, t.text);
    ui.d.paragraph(hint, BODY, r.x + 20.0, r.y + 44.0, w - 40.0, t.text_dim);
    let no = ui.tr(S::Cancel);
    let half = (w - 40.0 - 10.0) * 0.5;
    for (i, (label, sure)) in [(no, false), (yes, true)].into_iter().enumerate() {
        let b = Rect::new(r.x + 20.0 + (half + 10.0) * i as f32, r.bottom() - 50.0, half, 32.0);
        let nid = id(("sure", sure));
        let touch = ui.button(nid, b, label, act(Do::Sure(sure)));
        let loud = if grave { oedess_core::color::Color::hex(0xe5484d) } else { t.accent };
        ui.d.fill(b, 10.0, if sure { loud } else { t.track });
        ui.wash(b, 10.0, touch, t.text);
        ui.d.text(
            label,
            BODY_MEDIUM,
            b,
            Align::Center,
            if sure { if grave { oedess_core::color::Color::WHITE } else { t.on_accent } } else { t.text },
        );
        ui.focus_ring(nid, b, 10.0);
    }
}
