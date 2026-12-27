//! The control center: switches, sliders, and what is playing.

use oedess_core::geom::Rect;
use oedess_core::text::S;

use super::bar::{link as link_glyph, speaker};
use super::panel::{GAP, LINK, PAD, link, plate};
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Link, MediaOp, Model, PanelKind, RadioKind, SystemOp};
use crate::ui::{BODY_MEDIUM, CAPTION, Node, OnSlide, Range, Role, Ui, id};

const W: f32 = 348.0;
const TILE: f32 = 58.0;
const SLIDER: f32 = 48.0;
const MEDIA: f32 = 62.0;

pub fn size(m: &Model) -> (f32, f32) {
    let mut h = 2.0 * TILE + GAP;
    for (shown, block) in [(m.bar.sound.is_some(), SLIDER), (m.control.brightness.is_some(), SLIDER), (playing(m), MEDIA)] {
        if shown {
            h += GAP + block;
        }
    }
    (W, h + 8.0 + 3.0 * LINK)
}

fn playing(m: &Model) -> bool {
    m.control.media.as_ref().is_some_and(|p| !p.title.is_empty())
}

pub fn draw(ui: &mut Ui, a: Rect, m: &Model) {
    let c = &m.control;
    let w = (a.w - GAP) * 0.5;
    let cell = |i: usize| Rect::new(a.x + (i % 2) as f32 * (w + GAP), a.y + (i / 2) as f32 * (TILE + GAP), w, TILE);
    let state = |on: bool| if on { S::On } else { S::Off };
    match c.wifi {
        Some(on) => tile(ui, cell(0), Glyph::Wifi3, S::Wifi, state(on), Some(on), Some(Action::Radio(RadioKind::Wifi, !on))),
        None => {
            // A desktop computer on a cable: say so, and lead to the details.
            let s = if m.bar.link == Link::Offline { S::Offline } else { S::Connected };
            tile(ui, cell(0), link_glyph(m.bar.link), S::Network, s, None, Some(Action::Panel(PanelKind::Network)));
        }
    }
    match c.bluetooth {
        Some(on) => tile(ui, cell(1), Glyph::Bluetooth, S::Bluetooth, state(on), Some(on), Some(Action::Radio(RadioKind::Bluetooth, !on))),
        None => tile(ui, cell(1), Glyph::Bluetooth, S::Bluetooth, S::Unavailable, None, None),
    }
    tile(ui, cell(2), Glyph::Moon, S::DarkMode, state(m.dark), Some(m.dark), Some(Action::DarkMode(!m.dark)));
    tile(ui, cell(3), Glyph::Capture, S::Screenshot, S::ChooseArea, None, Some(Action::System(SystemOp::Screenshot)));

    let mut y = a.y + 2.0 * TILE + GAP;
    let mut block = |h: f32| {
        let r = Rect::new(a.x, y + GAP, a.w, h);
        y += GAP + h;
        r
    };
    if let Some(s) = m.bar.sound {
        let r = block(SLIDER);
        plate(ui, r);
        let mute = ui.tr(S::Mute);
        ui.icon_button(id("mute"), Rect::new(r.x + 8.0, r.y + 8.0, 32.0, 32.0), speaker(m), 19.0, mute, Action::ToggleMute);
        slider(ui, r, S::Volume, s.level, Action::Volume);
    }
    if let Some(v) = c.brightness {
        let r = block(SLIDER);
        plate(ui, r);
        ui.d.glyph(Glyph::Sun, Rect::new(r.x + 14.5, r.y + 14.5, 19.0, 19.0), ui.t.text);
        slider(ui, r, S::Brightness, v, Action::Brightness);
    }
    if playing(m) {
        let r = block(MEDIA);
        media(ui, r, m);
    }
    let row = |i: usize| Rect::new(a.x - 6.0, y + 8.0 + i as f32 * LINK, a.w + 12.0, LINK);
    link(ui, row(2), S::TurnScreens, Action::Panel(PanelKind::Displays));
    link(ui, row(0), S::Displays, Action::System(SystemOp::Displays));
    link(ui, row(1), S::WindowsQuickSettings, Action::System(SystemOp::QuickSettings));
}

fn slider(ui: &mut Ui, r: Rect, s: S, v: f32, on: OnSlide) {
    let label = ui.tr(s);
    ui.slider(id(("slide", label)), Rect::new(r.x + 48.0, r.y + 10.0, r.w - 66.0, 28.0), label, Range { value: v, min: 0.0, max: 1.0 }, on);
}

/// `on`: lit when true, and announced as a switch. `None` for what only opens something.
fn tile(ui: &mut Ui, r: Rect, g: Glyph, name: S, state: S, on: Option<bool>, action: Option<Action>) {
    let (name, state) = (ui.tr(name), ui.tr(state));
    let t = ui.t;
    let usable = action.is_some();
    let nid = id(("tile", name));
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
    plate(ui, r);
    ui.wash(r, (t.panel_radius - PAD * 0.55).max(8.0), touch, t.text);
    let lit = on == Some(true);
    let c = Rect::new(r.x + 11.0, r.y + (r.h - 34.0) * 0.5, 34.0, 34.0);
    ui.d.fill(c, 17.0, if lit { t.accent } else { t.track });
    let ink = if lit { t.on_accent } else { t.text.fade(if usable { 1.0 } else { 0.5 }) };
    ui.d.glyph(g, c.inset(8.0), ink);
    let x = c.right() + 10.0;
    let w = r.right() - x - 8.0;
    ui.d.text(name, BODY_MEDIUM, Rect::new(x, r.y + 11.0, w, 18.0), Align::Left, t.text);
    ui.d.text(state, CAPTION, Rect::new(x, r.y + 29.0, w, 16.0), Align::Left, t.text_dim);
    ui.focus_ring(nid, r, (t.panel_radius - PAD * 0.55).max(8.0));
}

fn media(ui: &mut Ui, r: Rect, m: &Model) {
    let Some(p) = &m.control.media else { return };
    let t = ui.t;
    plate(ui, r);
    let w = r.w - 14.0 - 112.0;
    ui.d.text(&p.title, BODY_MEDIUM, Rect::new(r.x + 14.0, r.y + 12.0, w, 19.0), Align::Left, t.text);
    ui.d.text(&p.artist, CAPTION, Rect::new(r.x + 14.0, r.y + 32.0, w, 16.0), Align::Left, t.text_dim);
    ui.label(id("playing"), Rect::new(r.x, r.y, w, r.h), format!("{}, {}", p.title, p.artist));
    let toggle = if p.playing { Glyph::Pause } else { Glyph::Play };
    let buttons = [
        (Glyph::SkipBack, S::Previous, MediaOp::Previous),
        (toggle, S::PlayPause, MediaOp::Toggle),
        (Glyph::SkipNext, S::Next, MediaOp::Next),
    ];
    for (i, (g, s, op)) in buttons.into_iter().enumerate() {
        let b = Rect::new(r.right() - 110.0 + i as f32 * 34.0, r.y + 14.0, 34.0, 34.0);
        let label = ui.tr(s);
        ui.icon_button(id(("media", i)), b, g, 18.0, label, Action::Media(op));
    }
}
