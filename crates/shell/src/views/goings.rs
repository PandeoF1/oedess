//! What goes on meanwhile: the timer, the call, and the devices around.

use oedess_core::color::Color;
use oedess_core::geom::Rect;
use oedess_core::text::S;
use oedess_core::timer;

use super::panel::{GAP, HEAD, LINK, gauge, link, plate};
use super::player;
use crate::gfx::atlas::{TextStyle, Weight};
use crate::gfx::draw::{Align, IconDraw};
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, CallOp, Device, DeviceKind, Model, PanelKind, RadioKind, SystemOp, Tick};
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, Node, Role, STRONG, Ui, id};

const W: f32 = 264.0;
const KEY: f32 = 38.0;
const SOON: [u32; 6] = [1, 5, 10, 15, 30, 60];
const LARGE: TextStyle = TextStyle::new(46.0, Weight::Semibold);
const ROW: f32 = 48.0;
const LISTED: usize = 8;

pub fn size(kind: PanelKind, m: &Model) -> (f32, f32) {
    match kind {
        PanelKind::Timer => (W, HEAD + 3.0 * KEY + 2.0 * GAP),
        PanelKind::Call => (W, 44.0 + GAP + 2.0 * (KEY + GAP) + 28.0 + GAP + 30.0),
        _ => {
            let n = if m.control.bluetooth == Some(false) { 1 } else { m.devices.len().clamp(1, LISTED) };
            (300.0, HEAD + 6.0 + n as f32 * ROW + 8.0 + LINK)
        }
    }
}

pub fn draw(ui: &mut Ui, a: Rect, kind: PanelKind, m: &Model) {
    match kind {
        PanelKind::Timer => countdown(ui, a, m),
        PanelKind::Call => call(ui, a, m),
        _ => bluetooth(ui, a, m),
    }
}

fn head(ui: &mut Ui, a: Rect, g: Glyph, s: S) {
    let (s, t) = (ui.tr(s), ui.t);
    ui.d.glyph(g, Rect::new(a.x + 2.0, a.y + 1.0, 18.0, 18.0), t.text);
    ui.d.text(s, STRONG, Rect::new(a.x + 27.0, a.y, a.w - 27.0, 20.0), Align::Left, t.text);
    ui.label(id(("head", s)), Rect::new(a.x, a.y, a.w, 20.0), s.into());
}

/// A wide button. `strong`: the one that matters.
fn key(ui: &mut Ui, r: Rect, g: Option<Glyph>, s: &str, strong: bool, action: Action) {
    let t = ui.t;
    let nid = id(("key", s));
    let touch = ui.button(nid, r, s, action);
    let radius = r.h * 0.5;
    ui.d.fill(r, radius, if strong { t.accent } else { t.card });
    let ink = if strong { t.on_accent } else { t.text };
    ui.wash(r, radius, touch, ink);
    let w = ui.d.measure(s, BODY_MEDIUM, r.w - 16.0);
    let mut x = r.x + (r.w - w) * 0.5;
    if let Some(g) = g {
        x += 11.0;
        ui.d.glyph(g, Rect::new(x - 23.0, r.y + (r.h - 16.0) * 0.5, 16.0, 16.0), ink);
    }
    ui.d.text(s, BODY_MEDIUM, Rect::new(x, r.y, r.right() - x, r.h), Align::Left, ink);
    ui.focus_ring(nid, r, radius);
}

/// Three in a row.
fn third(a: Rect, y: f32, i: usize) -> Rect {
    let w = (a.w - 2.0 * GAP) / 3.0;
    Rect::new(a.x + (i % 3) as f32 * (w + GAP), y + (i / 3) as f32 * (KEY + GAP), w, KEY)
}

fn countdown(ui: &mut Ui, a: Rect, m: &Model) {
    let t = ui.t;
    head(ui, a, Glyph::Timer, S::Timer);
    let top = a.y + HEAD;
    let foot = a.bottom() - KEY;
    if let Some(c) = &m.timer {
        let left = timer::show(c.left);
        let ink = if c.runs { t.text } else { t.text_dim };
        ui.d.text(&left, LARGE, Rect::new(a.x, top - 8.0, a.w, 58.0), Align::Center, ink);
        let state = if c.runs { timer::say(c.total) } else { ui.tr(S::TimerRests).into() };
        ui.label(id("left"), Rect::new(a.x, top - 8.0, a.w, 58.0), format!("{left}, {state}"));
        ui.d.text(&state, CAPTION, Rect::new(a.x, top + 47.0, a.w, 16.0), Align::Center, t.text_dim);
        gauge(ui, Rect::new(a.x + 2.0, top + 70.0, a.w - 4.0, 6.0), c.left as f32 / c.total.max(1) as f32, t.accent);
        let (g, s) = if c.runs { (Glyph::Pause, S::TimerPause) } else { (Glyph::Play, S::TimerResume) };
        for (i, (g, s, op)) in [(g, s, Tick::Toggle), (Glyph::Plus, S::TimerMinute, Tick::Minute), (Glyph::Close, S::TimerStop, Tick::Stop)]
            .into_iter()
            .enumerate()
        {
            let r = third(a, foot, i);
            let s = ui.tr(s);
            let nid = id(("tick", i));
            let touch = ui.button(nid, r, s, Action::Timer(op));
            let lit = i == 0;
            ui.d.fill(r, KEY * 0.5, if lit { t.accent } else { t.card });
            let ink = if lit { t.on_accent } else { t.text };
            ui.wash(r, KEY * 0.5, touch, ink);
            if op == Tick::Minute {
                ui.d.text("+1 min", BODY_MEDIUM, r, Align::Center, ink);
            } else {
                let (cx, cy) = r.center();
                ui.d.glyph(g, Rect::new(cx - 9.0, cy - 9.0, 18.0, 18.0), ink);
            }
            ui.focus_ring(nid, r, KEY * 0.5);
        }
        return;
    }
    for (i, n) in SOON.into_iter().enumerate() {
        key(ui, third(a, top, i), None, &timer::say(n * 60), false, Action::Timer(Tick::Start(n * 60)));
    }
    // Any other length: less, how much, more, and go.
    let s = [ui.tr(S::TimerLess), ui.tr(S::TimerMore)];
    ui.icon_button(id("less"), Rect::new(a.x, foot + 4.0, 30.0, 30.0), Glyph::Minus, 16.0, s[0], Action::Timer(Tick::Aim(false)));
    let shown = timer::say(m.aim * 60);
    let r = Rect::new(a.x + 30.0, foot, 72.0, KEY);
    ui.d.text(&shown, STRONG, r, Align::Center, t.text);
    ui.label(id("aim"), r, shown);
    ui.icon_button(id("more"), Rect::new(a.x + 102.0, foot + 4.0, 30.0, 30.0), Glyph::Plus, 16.0, s[1], Action::Timer(Tick::Aim(true)));
    let s = ui.tr(S::TimerStart);
    key(ui, Rect::new(a.x + 142.0, foot, a.w - 142.0, KEY), None, s, true, Action::Timer(Tick::Start(m.aim * 60)));
}

fn call(ui: &mut Ui, a: Rect, m: &Model) {
    let t = ui.t;
    // It may have ended with the panel open.
    let Some(c) = &m.call else {
        let s = ui.tr(S::NotConnected);
        ui.d.text(s, BODY, a, Align::Center, t.text_dim);
        return ui.label(id("no-call"), a, s.into());
    };
    let face = Rect::new(a.x, a.y, 44.0, 44.0);
    match c.icon {
        Some(icon) => ui.d.icon(IconDraw { id: icon, rect: face, radius: 0.0, glyph: 0.0, ink: Color::WHITE, opacity: 1.0 }),
        None => ui.d.glyph(Glyph::Handset, face.inset(9.0), t.text),
    }
    let state = format!("{} · {}", ui.tr(S::OnCall), timer::show(c.lasted()));
    ui.d.text(&c.app, STRONG, Rect::new(a.x + 56.0, a.y + 4.0, a.w - 58.0, 20.0), Align::Left, t.text);
    ui.d.text(&state, CAPTION, Rect::new(a.x + 56.0, a.y + 23.0, a.w - 58.0, 16.0), Align::Left, t.text_dim);
    ui.label(id("call"), Rect::new(a.x, a.y, a.w, 44.0), format!("{}, {state}", c.app));

    let mut y = a.y + 44.0 + GAP;
    let r = Rect::new(a.x, y, a.w, KEY);
    let s = ui.tr(if c.muted { S::MicIsOff } else { S::MicOff });
    let nid = id("mic");
    let touch = ui.node(Node {
        id: nid,
        rect: r,
        role: Role::Toggle,
        label: ui.tr(S::MicOff).into(),
        action: Some(Action::Call(CallOp::Mute(!c.muted))),
        alt: None,
        checked: Some(c.muted),
        range: None,
    });
    ui.d.fill(r, KEY * 0.5, if c.muted { Color::hex(0xe5484d) } else { t.card });
    let ink = if c.muted { Color::WHITE } else { t.text };
    ui.wash(r, KEY * 0.5, touch, ink);
    let g = if c.muted { Glyph::MicMuted } else { Glyph::Mic };
    let w = ui.d.measure(s, BODY_MEDIUM, a.w);
    let x = r.x + (r.w - w) * 0.5 + 11.0;
    ui.d.glyph(g, Rect::new(x - 24.0, r.y + 10.5, 17.0, 17.0), ink);
    ui.d.text(s, BODY_MEDIUM, Rect::new(x, r.y, r.right() - x, r.h), Align::Left, ink);
    ui.focus_ring(nid, r, KEY * 0.5);
    y += KEY + GAP;
    let s = ui.tr(S::BackToCall);
    key(ui, Rect::new(a.x, y, a.w, KEY), None, s, false, Action::Call(CallOp::Show));
    y += KEY + GAP;
    let quiet = if c.volume.is_some() { t.text } else { t.text.fade(0.4) };
    ui.d.glyph(Glyph::Speaker1, Rect::new(a.x + 2.0, y + 5.0, 17.0, 17.0), quiet);
    ui.d.glyph(Glyph::Speaker3, Rect::new(a.right() - 19.0, y + 5.0, 17.0, 17.0), quiet);
    if let Some(v) = c.volume {
        player::line(ui, Rect::new(a.x + 28.0, y + 3.0, a.w - 56.0, 22.0), S::Volume, v, Action::CallVolume);
    }
    y += 28.0 + GAP;
    let s = ui.tr(S::MicHint);
    let h = ui.d.paragraph(s, CAPTION, a.x, y - 2.0, a.w, t.text_dim);
    ui.label(id("mic-hint"), Rect::new(a.x, y, a.w, h), s.into());
}

fn picture(k: DeviceKind) -> Glyph {
    match k {
        DeviceKind::Headphones => Glyph::Headphones,
        DeviceKind::Speaker => Glyph::SpeakerBox,
        DeviceKind::Phone => Glyph::Phone,
        DeviceKind::Keyboard => Glyph::Keyboard,
        DeviceKind::Mouse => Glyph::Mouse,
        DeviceKind::Pad => Glyph::Gamepad,
        DeviceKind::Other => Glyph::Bluetooth,
    }
}

/// What a click on it does. The others come by themselves, and most of them leave the same way.
fn turn(d: &Device) -> Option<Action> {
    let able = if d.on { d.kind.sounds() || d.radio.is_some() } else { d.kind.sounds() };
    (able && !d.waits).then(|| Action::Link(d.id.clone(), !d.on))
}

fn bluetooth(ui: &mut Ui, a: Rect, m: &Model) {
    let t = ui.t;
    head(ui, a, Glyph::Bluetooth, S::Bluetooth);
    let on = m.control.bluetooth;
    if let Some(on) = on {
        let r = Rect::new(a.right() - 40.0, a.y - 1.0, 38.0, 22.0);
        let s = ui.tr(S::Bluetooth);
        ui.toggle(id("radio"), r, s, on, Action::Radio(RadioKind::Bluetooth, !on));
    }
    let list = Rect::new(a.x, a.y + HEAD, a.w, a.h - HEAD - 8.0 - LINK);
    plate(ui, list);
    let nothing = match on {
        Some(false) => Some(S::BluetoothIsOff),
        _ if m.devices.is_empty() => Some(S::NothingPaired),
        _ => None,
    };
    if let Some(s) = nothing {
        let s = ui.tr(s);
        ui.d.text(s, BODY, list, Align::Center, t.text_dim);
        ui.label(id("nothing-paired"), list, s.into());
    }
    for (i, d) in m.devices.iter().take(if nothing.is_some() { 0 } else { LISTED }).enumerate() {
        let r = Rect::new(list.x + 3.0, list.y + 3.0 + i as f32 * ROW, list.w - 6.0, ROW);
        let action = turn(d);
        let level = d.level.map(|l| format!(" · {l} %")).unwrap_or_default();
        let state = match (d.waits, d.on) {
            (true, _) => ui.tr(S::OneMoment).to_owned(),
            (_, true) => format!("{}{level}", ui.tr(S::Connected)),
            _ => ui.tr(S::NotConnected).into(),
        };
        let does = action.as_ref().map(|_| ui.tr(if d.on { S::Disconnect } else { S::Connect }));
        let nid = id(("device", &d.id));
        let touch = ui.node(Node {
            id: nid,
            rect: r,
            role: if action.is_some() { Role::Button } else { Role::Text },
            label: format!("{}, {state}{}", d.name, does.map(|s| format!(". {s}")).unwrap_or_default()),
            action,
            alt: None,
            checked: None,
            range: None,
        });
        ui.wash(r, 10.0, touch, t.text);
        let disc = Rect::new(r.x + 8.0, r.y + 8.0, 32.0, 32.0);
        ui.d.fill(disc, 16.0, if d.on { t.accent } else { t.track });
        ui.d.glyph(picture(d.kind), disc.inset(7.5), if d.on { t.on_accent } else { t.text });
        // What a click would do shows where the state was.
        let k = if does.is_some() { touch.hover } else { 0.0 };
        let line = Rect::new(disc.right() + 10.0, r.y + 24.0, r.right() - disc.right() - 18.0, 16.0);
        ui.d.text(&d.name, BODY_MEDIUM, Rect { y: r.y + 7.0, h: 18.0, ..line }, Align::Left, t.text);
        ui.d.text(&state, CAPTION, line, Align::Left, t.text_dim.fade((1.0 - 2.0 * k).max(0.0)));
        if let Some(s) = does {
            ui.d.text(s, CAPTION, line, Align::Left, t.text.fade((2.0 * k - 1.0).max(0.0)));
        }
        ui.focus_ring(nid, r, 10.0);
    }
    link(ui, Rect::new(a.x - 6.0, a.bottom() - LINK, a.w + 12.0, LINK), S::BluetoothSettings, Action::System(SystemOp::BluetoothSettings));
}
