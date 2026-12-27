//! The control center: small panes of glass side by side, for the switches, the sliders and what is playing.

use oedess_core::color::Color;
use oedess_core::geom::Rect;
use oedess_core::style::Optics;
use oedess_core::text::S;

use super::bar::{link as link_glyph, speaker};
use super::panel::PAD;
use super::player;
use crate::gfx::GlassSpec;
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Link, MediaOp, Model, PanelKind, RadioKind, SystemOp};
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, Node, OnSlide, Role, STRONG, Ui, id};

/// Everything lies on a grid of four by this, with a gap between.
const UNIT: f32 = 66.0;
const GAP: f32 = 12.0;
const W: f32 = 4.0 * UNIT + 3.0 * GAP;
const FOOT: f32 = 32.0;
const ROUND: f32 = 26.0;

pub fn size(m: &Model) -> (f32, f32) {
    let sliders = m.bar.sound.is_some() as u8 + m.control.brightness.is_some() as u8;
    // A panel adds a padding below and above, that these panes do without.
    (W, (3 + sliders) as f32 * (UNIT + GAP) + FOOT - 2.0 * PAD)
}

/// `sweep`: see `Optics`.
pub fn draw(ui: &mut Ui, a: Rect, m: &Model, sweep: f32) {
    let c = &m.control;
    ui.mirror();
    // `w` and `h` in units.
    let cell = |x: usize, y: usize, w: usize, h: usize| {
        let at = |i: usize| i as f32 * (UNIT + GAP);
        Rect::new(a.x + at(x), a.y + at(y), at(w) - GAP, at(h) - GAP)
    };
    let state = |on: bool| if on { S::On } else { S::Off };
    match c.wifi {
        Some(on) => {
            let action = Action::Radio(RadioKind::Wifi, !on);
            pill(ui, cell(0, 0, 2, 1), sweep, Glyph::Wifi3, S::Wifi, state(on), Some(on), Some(action));
        }
        None => {
            // A desktop computer on a cable: say so, and lead to the details.
            let s = if m.bar.link == Link::Offline { S::Offline } else { S::Connected };
            let action = Action::Panel(PanelKind::Network);
            pill(ui, cell(0, 0, 2, 1), sweep, link_glyph(m.bar.link), S::Network, s, None, Some(action));
        }
    }
    let (s, action) = match c.bluetooth {
        Some(on) => (state(on), Some(Action::Radio(RadioKind::Bluetooth, !on))),
        None => (S::Unavailable, None),
    };
    pill(ui, cell(0, 1, 2, 1), sweep, Glyph::Bluetooth, S::Bluetooth, s, c.bluetooth, action);
    media(ui, cell(2, 0, 2, 2), sweep, m);

    // They have no room for a name: it shows below while the pointer is on them.
    let mut named = (0.0, "");
    let buttons = [
        (Glyph::Moon, S::DarkMode, Some(m.dark), Action::DarkMode(!m.dark)),
        (Glyph::Capture, S::Screenshot, None, Action::System(SystemOp::Screenshot)),
        (Glyph::Screens, S::Displays, None, Action::System(SystemOp::Displays)),
        (Glyph::ScreenOff, S::TurnScreens, None, Action::Panel(PanelKind::Displays)),
    ];
    for (i, (glyph, name, on, action)) in buttons.into_iter().enumerate() {
        let name = ui.tr(name);
        let r = cell(i, 2, 1, 1);
        let hover = round(ui, r, sweep, glyph, name, on, action);
        let focus = (ui.input.keyboard && ui.input.focus == Some(id(("round", name)))) as u8 as f32;
        if hover.max(focus) > named.0 {
            named = (hover.max(focus), name);
        }
    }

    let mut row = 3;
    if let Some(v) = c.brightness {
        let r = cell(0, row, 4, 1);
        slab(ui, r, sweep, S::Brightness, Glyph::Sun, Glyph::Sun, v, Action::Brightness);
        row += 1;
    }
    if let Some(s) = m.bar.sound {
        let r = cell(0, row, 4, 1);
        slab(ui, r, sweep, S::Volume, speaker(m), Glyph::Speaker3, s.level, Action::Volume);
        let mute = ui.tr(S::Mute);
        ui.icon_button(id("mute"), Rect::new(r.x + 9.0, r.y + 30.0, 28.0, 28.0), speaker(m), 17.0, mute, Action::ToggleMute);
        row += 1;
    }

    let label = ui.tr(S::WindowsQuickSettings);
    let y = a.y + row as f32 * (UNIT + GAP);
    let wide = |ui: &mut Ui, s: &str| ui.d.measure(s, BODY, W) + 32.0;
    let (own, other) = (wide(ui, label), wide(ui, named.1));
    let w = if named.1.is_empty() { own } else { own + (other - own) * named.0 };
    let r = Rect::new(a.x + (a.w - w) * 0.5, y, w, FOOT);
    glass(ui, r, FOOT * 0.5, sweep);
    let nid = id(("link", label));
    let touch = ui.button(nid, r, label, Action::System(SystemOp::QuickSettings));
    ui.wash(r, FOOT * 0.5, touch, ui.t.text);
    let ink = ui.t.text;
    ui.d.text(label, BODY, r, Align::Center, ink.fade((1.0 - 2.0 * named.0).max(0.0)));
    ui.d.text(named.1, BODY, r, Align::Center, ink.fade((2.0 * named.0 - 1.0).max(0.0)));
    ui.focus_ring(nid, r, FOOT * 0.5);
}

fn glass(ui: &mut Ui, r: Rect, radius: f32, sweep: f32) {
    let t = ui.t;
    // A small lens is curved nearly to its middle, and that is what makes it one.
    let bezel = t.panel.bezel.min(r.h.min(r.w) * 0.36);
    ui.d.glass(GlassSpec {
        rect: r,
        second: None,
        radius,
        reach: 0.0,
        optics: Optics { sweep, bezel, ..t.panel },
        picture: ui.picture,
        calm: 1.0,
        shadow: t.shadow * 0.8,
        opacity: 1.0,
    });
    if t.high_contrast {
        ui.d.stroke(r, radius, 2.0, t.text);
    }
}

/// `on`: lit when true, and announced as a switch. `None` for what only opens something.
#[allow(clippy::too_many_arguments)]
fn pill(ui: &mut Ui, r: Rect, sweep: f32, g: Glyph, name: S, state: S, on: Option<bool>, action: Option<Action>) {
    let (name, state) = (ui.tr(name), ui.tr(state));
    let t = ui.t;
    let usable = action.is_some();
    let nid = id(("tile", name));
    let radius = r.h * 0.5;
    glass(ui, r, radius, sweep);
    let touch = ui.node(Node {
        id: nid,
        rect: r,
        role: if on.is_some() { Role::Toggle } else { Role::Button },
        label: if on.is_some() { name.into() } else { format!("{name}, {state}") },
        action,
        alt: None,
        checked: on,
        range: None,
    });
    ui.wash(r, radius, touch, t.text);
    let lit = on == Some(true);
    let c = Rect::new(r.x + 13.0, r.y + (r.h - 38.0) * 0.5, 38.0, 38.0);
    ui.d.fill(c, 19.0, if lit { t.accent } else { t.track });
    let ink = if lit { t.on_accent } else { t.text.fade(if usable { 1.0 } else { 0.5 }) };
    ui.d.glyph(g, c.inset(9.0), ink);
    let x = c.right() + 9.0;
    let w = r.right() - x - 10.0;
    ui.d.text(name, STRONG, Rect::new(x, r.y + 15.0, w, 18.0), Align::Left, t.text);
    ui.d.text(state, CAPTION, Rect::new(x, r.y + 33.0, w, 16.0), Align::Left, t.text_dim);
    ui.focus_ring(nid, r, radius);
}

/// Says how much of the pointer is on it.
fn round(ui: &mut Ui, r: Rect, sweep: f32, g: Glyph, name: &str, on: Option<bool>, action: Action) -> f32 {
    let t = ui.t;
    let nid = id(("round", name));
    let radius = r.h * 0.5;
    glass(ui, r, radius, sweep);
    let touch = ui.node(Node {
        id: nid,
        rect: r,
        role: if on.is_some() { Role::Toggle } else { Role::Button },
        label: name.into(),
        action: Some(action),
        alt: None,
        checked: on,
        range: None,
    });
    let lit = on == Some(true);
    if lit {
        ui.d.fill(r.inset(1.0), radius - 1.0, t.text);
    }
    let ink = if !lit {
        t.text
    } else if t.dark {
        Color::hex(0x15171c)
    } else {
        Color::WHITE
    };
    ui.wash(r, radius, touch, ink);
    ui.d.glyph(g, r.inset(21.0), ink);
    ui.focus_ring(nid, r, radius);
    touch.hover
}

/// A name, and a line to slide along between less and more.
#[allow(clippy::too_many_arguments)]
fn slab(ui: &mut Ui, r: Rect, sweep: f32, name: S, less: Glyph, more: Glyph, v: f32, on: OnSlide) {
    let t = ui.t;
    glass(ui, r, ROUND, sweep);
    let label = ui.tr(name);
    ui.d.text(label, STRONG, Rect::new(r.x + 17.0, r.y + 9.0, r.w - 34.0, 18.0), Align::Left, t.text);
    let y = r.y + 44.0;
    if less == more {
        ui.d.glyph(less, Rect::new(r.x + 16.0, y - 6.5, 13.0, 13.0), t.text);
    }
    ui.d.glyph(more, Rect::new(r.right() - 34.0, y - 8.5, 17.0, 17.0), t.text);
    player::line(ui, Rect::new(r.x + 42.0, y - 11.0, r.w - 86.0, 22.0), name, v, on);
}

/// What is playing, on its cover. A click on the upper part leads to the rest of it.
fn media(ui: &mut Ui, r: Rect, sweep: f32, m: &Model) {
    let t = ui.t;
    glass(ui, r, ROUND, sweep);
    let known = m.playing.as_ref().map(|p| (&p.track.title, &p.track.artist, p.track.playing));
    let heard = m.control.media.as_ref().map(|p| (&p.title, &p.artist, p.playing));
    let Some((title, artist, playing)) = known.or(heard).filter(|p| !p.0.is_empty()) else {
        let s = ui.tr(S::NothingPlaying);
        let (x, y) = r.center();
        ui.d.glyph(Glyph::Music, Rect::new(x - 17.0, y - 34.0, 34.0, 34.0), t.text_dim);
        ui.d.text(s, BODY, Rect::new(r.x + 8.0, y + 10.0, r.w - 16.0, 20.0), Align::Center, t.text_dim);
        return ui.label(id("nothing-playing"), r, s.into());
    };
    let a = r.inset(14.0);
    let small = Rect::new(a.x, a.y, 42.0, 42.0);
    if let Some(p) = &m.playing {
        player::ground(ui, r, ROUND, p);
        player::cover(ui, small, 10.0, p);
        let nid = id("playing");
        let part = Rect::new(r.x, r.y, r.w, 98.0);
        let touch = ui.button(nid, part, &format!("{title}, {artist}"), Action::Panel(PanelKind::Media));
        ui.wash(small, 10.0, touch, t.text);
        ui.focus_ring(nid, small, 10.0);
    } else {
        ui.d.fill(small, 10.0, t.track);
        ui.d.glyph(Glyph::Music, small.inset(11.0), t.text);
        ui.label(id("playing"), Rect::new(r.x, r.y, r.w, 98.0), format!("{title}, {artist}"));
    }
    ui.d.text(title, BODY_MEDIUM, Rect::new(a.x, a.y + 48.0, a.w, 18.0), Align::Left, t.text);
    ui.d.text(artist, CAPTION, Rect::new(a.x, a.y + 65.0, a.w, 16.0), Align::Left, t.text_dim);
    let toggle = if playing { Glyph::Pause } else { Glyph::Play };
    let buttons = [
        (Glyph::SkipBack, S::Previous, MediaOp::Previous, 18.0),
        (toggle, S::PlayPause, MediaOp::Toggle, 22.0),
        (Glyph::SkipNext, S::Next, MediaOp::Next, 18.0),
    ];
    for (i, (g, s, op, size)) in buttons.into_iter().enumerate() {
        let b = Rect::new(r.x + r.w * 0.5 - 17.0 + (i as f32 - 1.0) * 40.0, r.bottom() - 43.0, 34.0, 34.0);
        let label = ui.tr(s);
        ui.icon_button(id(("media", i)), b, g, size, label, Action::Media(op));
    }
}
