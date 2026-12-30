//! The control center: small panes of glass side by side, for the switches, the sliders and what is playing.

use oedess_core::color::Color;
use oedess_core::config::Switch;
use oedess_core::geom::Rect;
use oedess_core::style::Optics;
use oedess_core::text::S;

use super::bar::{link as link_glyph, speaker};
use super::panel::PAD;
use super::player;
use crate::gfx::GlassSpec;
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Link, MediaOp, Model, PanelKind, RadioKind, Setting, SystemOp, TileOp};
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, Node, OnSlide, Role, STRONG, Ui, id};

/// Everything lies on a grid of four by this, with a gap between.
const UNIT: f32 = 66.0;
const GAP: f32 = 12.0;
const W: f32 = 4.0 * UNIT + 3.0 * GAP;
const FOOT: f32 = 32.0;
const ROUND: f32 = 26.0;

pub fn size(m: &Model) -> (f32, f32) {
    let sliders = m.bar.sound.is_some() as usize + m.control.brightness.is_some() as usize;
    let mine = m.tiles.len().div_ceil(4);
    let rows = if m.arranging { mine.max(1) + spare(m).len().div_ceil(4) } else { 2 + mine + sliders };
    // While they are being arranged, a line above each half says what to do.
    let lines = if m.arranging { 2.0 * (FOOT + GAP) } else { 0.0 };
    // A panel adds a padding below and above, that these panes do without.
    (W, rows as f32 * (UNIT + GAP) + lines + FOOT - 2.0 * PAD)
}

/// The round buttons that are not there.
fn spare(m: &Model) -> Vec<Switch> {
    Switch::ALL.iter().copied().filter(|t| !m.tiles.contains(t)).collect()
}

/// Its picture, its name, whether it is on if it can be, and what it does.
fn face(s: Switch, m: &Model) -> (Glyph, S, Option<bool>, Action) {
    let quiet = m.control.focus.unwrap_or(false);
    match s {
        Switch::Dark => (Glyph::Moon, S::DarkMode, Some(m.dark), Action::DarkMode(!m.dark)),
        Switch::Screenshot => (Glyph::Capture, S::Screenshot, None, Action::System(SystemOp::Screenshot)),
        Switch::Displays => (Glyph::Screens, S::Displays, None, Action::System(SystemOp::Displays)),
        Switch::ScreensOff => (Glyph::ScreenOff, S::TurnScreens, None, Action::Panel(PanelKind::Displays)),
        Switch::Focus => (Glyph::Quiet, S::Focus, Some(quiet), Action::Focus),
        Switch::Record => (Glyph::Record, S::Record, None, Action::Record),
        Switch::Timer => (Glyph::Timer, S::Timer, m.timer.map(|_| true), Action::Panel(PanelKind::Timer)),
        Switch::Lock => (Glyph::Padlock, S::DoLock, None, Action::System(SystemOp::Lock)),
        Switch::Settings => (Glyph::Gear, S::OwnSettings, None, Action::OpenSettings),
        Switch::Tasks => (Glyph::Processor, S::TaskManager, None, Action::System(SystemOp::TaskManager)),
        Switch::Snow => (Glyph::Snowman, S::TabSnow, Some(m.snows), Action::Set("snow.enabled", Setting::Flag(!m.snows))),
    }
}

/// `sweep`: see `Optics`.
pub fn draw(ui: &mut Ui, a: Rect, m: &Model, sweep: f32) {
    let c = &m.control;
    ui.mirror();
    if m.arranging {
        return arrange(ui, a, m, sweep);
    }
    // `w` and `h` in units.
    let cell = |x: usize, y: usize, w: usize, h: usize| {
        let at = |i: usize| i as f32 * (UNIT + GAP);
        Rect::new(a.x + at(x), a.y + at(y), at(w) - GAP, at(h) - GAP)
    };
    let state = |on: bool| if on { S::On } else { S::Off };
    match c.wifi {
        Some(on) => {
            let action = Action::Radio(RadioKind::Wifi, !on);
            pill(ui, cell(0, 0, 2, 1), sweep, Glyph::Wifi3, S::Wifi, state(on), Some(on), Some(action), Some(PanelKind::Network));
        }
        None => {
            // A desktop computer on a cable: say so, and lead to the details.
            let s = if m.bar.link == Link::Offline { S::Offline } else { S::Connected };
            let action = Action::Panel(PanelKind::Network);
            pill(ui, cell(0, 0, 2, 1), sweep, link_glyph(m.bar.link), S::Network, s, None, Some(action), None);
        }
    }
    let (s, action) = match c.bluetooth {
        Some(on) => (state(on), Some(Action::Radio(RadioKind::Bluetooth, !on))),
        None => (S::Unavailable, None),
    };
    let more = c.bluetooth.map(|_| PanelKind::Bluetooth);
    pill(ui, cell(0, 1, 2, 1), sweep, Glyph::Bluetooth, S::Bluetooth, s, c.bluetooth, action, more);
    media(ui, cell(2, 0, 2, 2), sweep, m);

    // They have no room for a name: it shows below while the pointer is on them.
    let mut named = (0.0, "");
    for (i, tile) in m.tiles.iter().enumerate() {
        let (glyph, name, on, action) = face(*tile, m);
        let name = ui.tr(name);
        let r = cell(i % 4, 2 + i / 4, 1, 1);
        let hover = round(ui, r, sweep, glyph, name, on, action);
        let focus = (ui.input.keyboard && ui.input.focus == Some(id(("round", name)))) as u8 as f32;
        if hover.max(focus) > named.0 {
            named = (hover.max(focus), name);
        }
    }

    let mut row = 2 + m.tiles.len().div_ceil(4);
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
    let s = ui.tr(S::EditTiles);
    let r = Rect::new(a.right() - FOOT, y, FOOT, FOOT);
    lens(ui, r, FOOT * 0.5, sweep, 0.0);
    ui.icon_button(id("edit-tiles"), r, Glyph::Pencil, 16.0, s, Action::Tiles(TileOp::Edit(true)));
    let wide = |ui: &mut Ui, s: &str| (ui.d.measure(s, BODY, W) + 32.0).min(W - 2.0 * (FOOT + 6.0));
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

/// The buttons themselves, larger than life: those that are there, then those that are not.
fn arrange(ui: &mut Ui, a: Rect, m: &Model, sweep: f32) {
    let mut named = [(0.0, ""); 2];
    let mut held = None;
    let mut y = a.y;
    let mut lines = [0.0; 2];
    for (half, list) in [m.tiles.clone(), spare(m)].into_iter().enumerate() {
        if half == 1 && list.is_empty() {
            break;
        }
        lines[half] = y;
        y += FOOT + GAP;
        for (i, tile) in list.iter().enumerate() {
            let (glyph, name, ..) = face(*tile, m);
            let name = ui.tr(name);
            let r = Rect::new(a.x + (i % 4) as f32 * (UNIT + GAP), y + (i / 4) as f32 * (UNIT + GAP), UNIT, UNIT);
            let (s, op) = if half == 0 { (S::RemoveTile, TileOp::Take(*tile)) } else { (S::AddTile, TileOp::Add(*tile)) };
            let label = format!("{}{name}", ui.tr(s));
            if m.held == Some(*tile) {
                // Its place waits for it.
                ui.d.stroke(r.inset(6.0), UNIT * 0.5 - 6.0, 1.5, ui.t.text.alpha(0.35));
                ui.button(id(("round", &label[..])), r, &label, Action::Tiles(op));
                held = Some(glyph);
                continue;
            }
            let was = ui.d.opacity;
            if half == 1 {
                ui.d.opacity *= 0.78;
            }
            let hover = round(ui, r, sweep, glyph, &label, None, Action::Tiles(op));
            ui.d.opacity = was;
            // What a click does to it, in its corner.
            let (sign, ink) = if half == 0 { (Glyph::Minus, Color::hex(0xe5484d)) } else { (Glyph::Plus, Color::hex(0x2fa84f)) };
            let dot = Rect::new(r.x + 1.0, r.y + 1.0, 19.0, 19.0);
            ui.d.fill(dot, 9.5, ink);
            ui.d.glyph(sign, dot.inset(3.5), Color::WHITE);
            if hover > named[half].0 {
                named[half] = (hover, name);
            }
        }
        y += list.len().div_ceil(4).max(1 - half) as f32 * (UNIT + GAP);
    }
    for (half, s) in [S::TilesHint, S::TilesMore].into_iter().enumerate() {
        if lines[half] == 0.0 {
            continue;
        }
        let s = ui.tr(s);
        let r = Rect::new(a.x, lines[half], a.w, FOOT);
        lens(ui, r, FOOT * 0.5, sweep, 0.0);
        let (k, name) = named[half];
        ui.d.text(s, CAPTION, r.inset_xy(12.0, 0.0), Align::Center, ui.t.text.fade((1.0 - 2.0 * k).max(0.0)));
        ui.d.text(name, BODY, r.inset_xy(12.0, 0.0), Align::Center, ui.t.text.fade((2.0 * k - 1.0).max(0.0)));
        ui.label(id(("half", half)), r, s.into());
    }
    let s = ui.tr(S::TilesDone);
    let w = ui.d.measure(s, STRONG, W) + 44.0;
    let r = Rect::new(a.x + (a.w - w) * 0.5, y, w, FOOT);
    lens(ui, r, FOOT * 0.5, sweep, 0.0);
    let nid = id("tiles-done");
    let touch = ui.button(nid, r, s, Action::Tiles(TileOp::Edit(false)));
    ui.wash(r, FOOT * 0.5, touch, ui.t.text);
    ui.d.text(s, STRONG, r, Align::Center, ui.t.text);
    ui.focus_ring(nid, r, FOOT * 0.5);
    if let (Some(glyph), Some((x, y))) = (held, ui.input.pointer) {
        let r = Rect::new(x - UNIT * 0.5, y - UNIT * 0.5, UNIT, UNIT).inset(-3.0);
        lens(ui, r, r.h * 0.5, 1.0, ui.t.hollow);
        ui.d.glyph(glyph, r.inset(24.0), ui.t.text);
    }
}

fn glass(ui: &mut Ui, r: Rect, radius: f32, sweep: f32) {
    lens(ui, r, radius, sweep, 0.0);
}

/// A small piece of glass. `hollow`: see `Optics`.
pub(super) fn lens(ui: &mut Ui, r: Rect, radius: f32, sweep: f32, hollow: f32) {
    let t = ui.t;
    // A small lens is curved nearly to its middle, and that is what makes it one.
    let bezel = t.panel.bezel.min(r.h.min(r.w) * 0.36);
    ui.d.glass(GlassSpec {
        rect: r,
        second: None,
        radius,
        reach: 0.0,
        optics: Optics { sweep, bezel, hollow, ..t.panel },
        picture: ui.picture,
        calm: 1.0,
        shadow: t.shadow * 0.8,
        opacity: 1.0,
    });
    if t.high_contrast {
        ui.d.stroke(r, radius, 2.0, t.text);
    }
}

/// `on`: lit when true, and announced as a switch. `None` for what only opens something. `more`: what there is to see beyond the
/// switch, which is then only its disc.
#[allow(clippy::too_many_arguments)]
fn pill(ui: &mut Ui, r: Rect, sweep: f32, g: Glyph, name: S, state: S, on: Option<bool>, action: Option<Action>, more: Option<PanelKind>) {
    let (name, state) = (ui.tr(name), ui.tr(state));
    let t = ui.t;
    let usable = action.is_some();
    let nid = id(("tile", name));
    let radius = r.h * 0.5;
    glass(ui, r, radius, sweep);
    let c = Rect::new(r.x + 13.0, r.y + (r.h - 38.0) * 0.5, 38.0, 38.0);
    let touch = ui.node(Node {
        id: nid,
        rect: if more.is_some() { Rect { w: c.right() + 4.0 - r.x, ..r } } else { r },
        role: if on.is_some() { Role::Toggle } else { Role::Button },
        label: if on.is_some() { name.into() } else { format!("{name}, {state}") },
        action,
        alt: more.map(Action::Panel),
        checked: on,
        range: None,
    });
    let all = more.map(|k| {
        let nid = id(("more", name));
        (nid, ui.button(nid, r, &format!("{name}, {}", ui.tr(S::Devices)), Action::Panel(k)))
    });
    if let Some((_, touch)) = all {
        ui.wash(r, radius, touch, t.text);
    } else {
        ui.wash(r, radius, touch, t.text);
    }
    let lit = on == Some(true);
    ui.d.fill(c, 19.0, if lit { t.accent } else { t.track });
    let ink = if lit { t.on_accent } else { t.text.fade(if usable { 1.0 } else { 0.5 }) };
    ui.d.glyph(g, c.inset(9.0), ink);
    let x = c.right() + 9.0;
    let w = r.right() - x - 10.0;
    ui.d.text(name, STRONG, Rect::new(x, r.y + 15.0, w, 18.0), Align::Left, t.text);
    ui.d.text(state, CAPTION, Rect::new(x, r.y + 33.0, w, 16.0), Align::Left, t.text_dim);
    if let Some((more, _)) = all {
        ui.wash(c, 19.0, touch, ink);
        ui.focus_ring(nid, c, 19.0);
        return ui.focus_ring(more, r, radius);
    }
    ui.focus_ring(nid, r, radius);
}

/// Says how much of the pointer is on it.
fn round(ui: &mut Ui, r: Rect, sweep: f32, g: Glyph, name: &str, on: Option<bool>, action: Action) -> f32 {
    let t = ui.t;
    let nid = id(("round", name));
    let radius = r.h * 0.5;
    lens(ui, r, radius, sweep, t.hollow);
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
