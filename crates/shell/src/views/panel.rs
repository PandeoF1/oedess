use oedess_core::color::Color;
use oedess_core::geom::Rect;
use oedess_core::style::Theme;
use oedess_core::text::{Lang, S, bytes, gigabytes, percent};

use super::bar::speaker;
use super::{MARGIN, Reveal, about, calendar, control, displays, goings, launcher, network, notices, player};
use crate::gfx::draw::{Align, IconDraw};
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Charge, Model, Pad, PanelKind, Phone, Process, SAMPLES, SystemOp};
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, CAPTION_BOLD, DISPLAY, Node, Range, Role, STRONG, Ui, id};

const W: f32 = 312.0;
pub(super) const PAD: f32 = 14.0;
pub(super) const GAP: f32 = 10.0;
const GRAPH: f32 = 62.0;
const ROW: f32 = 24.0;
pub(super) const HEAD: f32 = 30.0;
const CORES_PER_ROW: usize = 16;
const CORE_H: f32 = 44.0;
const TRAY_W: f32 = 236.0;
const TRAY_ROW: f32 = 34.0;
const PAD_ROW: f32 = 46.0;

/// One that can neither vibrate nor be sent away has no buttons.
fn pad_row(p: &Pad) -> f32 {
    PAD_ROW + if p.seat.is_some() || can_leave(p) { 36.0 } else { 0.0 }
}

/// A controller at the end of a cable stays.
fn can_leave(p: &Pad) -> bool {
    p.radio.is_some() || matches!(p.charge, Charge::Level(_))
}

/// Processes listed in a panel.
pub const TOP: usize = 5;

pub fn size(kind: PanelKind, m: &Model) -> (f32, f32) {
    let list = |n: usize| HEAD + n as f32 * ROW + 8.0;
    let hero = 88.0 + GRAPH + 14.0;
    let (w, h) = match kind {
        PanelKind::Cpu => {
            let rows = m.stats.cores.len().max(1).div_ceil(CORES_PER_ROW) as f32;
            let heat = if m.stats.cpu_heat.is_some() {
                GAP + HEAT
            } else if advice(m, Lang::En).is_some() {
                GAP + ADVICE
            } else {
                0.0
            };
            (W, hero + heat + GAP + list(TOP) + GAP + HEAD + rows * (CORE_H + 8.0) + 4.0)
        }
        PanelKind::Memory => (W, hero + GAP + list(TOP)),
        PanelKind::Gpu => {
            let heat = if m.stats.card.is_some_and(|c| c.heat.is_some()) { GAP + HEAT } else { 0.0 };
            (W, hero + heat + GAP + facts(m, Lang::En).len() as f32 * FACT + 16.0)
        }
        PanelKind::Media if m.bar.island.is_some() => (player::ISLAND, player::island_height(m) - 2.0 * PAD),
        PanelKind::Media => (W, player::height(m)),
        PanelKind::Pads => {
            let rows = if m.bar.pads.is_empty() { 32.0 } else { m.bar.pads.iter().map(pad_row).sum() };
            (290.0, HEAD + rows + 2.0 * LINK)
        }
        PanelKind::Phone => {
            let rows = if m.bar.phones.is_empty() { 32.0 } else { m.bar.phones.iter().map(phone_row).sum() };
            (W, HEAD + rows + if m.bar.phone_link { 2.0 } else { 1.0 } * LINK)
        }
        PanelKind::Volume => (W, 96.0),
        PanelKind::Tray => {
            let rows = m.bar.tray_split(m.bar.tray_room).1.len().max(1) as f32;
            (TRAY_W, HEAD - 4.0 + rows * TRAY_ROW + 22.0)
        }
        PanelKind::Control => control::size(m),
        PanelKind::Calendar => calendar::size(m),
        PanelKind::Network => network::size(m),
        PanelKind::Battery => network::BATTERY,
        PanelKind::Launcher => launcher::size(m),
        PanelKind::About => about::SIZE,
        PanelKind::Displays => displays::SIZE,
        PanelKind::Notices => notices::panel_size(m),
        PanelKind::Timer | PanelKind::Bluetooth | PanelKind::Call => goings::size(kind, m),
    };
    (w + 2.0 * MARGIN, h + 2.0 * PAD + 2.0 * MARGIN)
}

pub fn draw(ui: &mut Ui, reveal: &mut Reveal, size: (f32, f32), kind: PanelKind, m: &Model) {
    let pane = Rect::new(MARGIN, MARGIN, size.0 - 2.0 * MARGIN, size.1 - 2.0 * MARGIN);
    if let (PanelKind::Media, Some(isle), Some(p)) = (kind, m.bar.island, &m.playing) {
        return player::island(ui, reveal, pane, isle, p, m);
    }
    if kind == PanelKind::Control {
        // Many small panes rather than a large one.
        let sweep = reveal.come(ui);
        return control::draw(ui, pane, m, sweep);
    }
    reveal.pane(ui, pane);
    if let (PanelKind::Media, Some(p)) = (kind, &m.playing) {
        player::ground(ui, pane, ui.t.panel_radius, p);
    }
    let area = pane.inset(PAD);
    match kind {
        PanelKind::Cpu => cpu(ui, area, m),
        PanelKind::Memory => memory(ui, area, m),
        PanelKind::Gpu => gpu(ui, area, m),
        PanelKind::Pads => pads(ui, area, m),
        PanelKind::Phone => phones(ui, area, m),
        PanelKind::Media => player::draw(ui, area, m),
        PanelKind::Volume => volume(ui, area, m),
        PanelKind::Tray => tray(ui, area, m),
        PanelKind::Control => {}
        PanelKind::Calendar => calendar::draw(ui, area, m),
        PanelKind::Network => network::draw(ui, area, m),
        PanelKind::Battery => network::battery(ui, area, m),
        PanelKind::Launcher => launcher::draw(ui, area, m),
        PanelKind::About => about::draw(ui, area, m),
        PanelKind::Displays => displays::draw(ui, area, m),
        PanelKind::Notices => notices::list(ui, area, m),
        PanelKind::Timer | PanelKind::Bluetooth | PanelKind::Call => goings::draw(ui, area, kind, m),
    }
}

struct Hero<'a> {
    glyph: Glyph,
    title: &'a str,
    detail: &'a str,
    value: String,
    unit: String,
}

/// Title, one large figure, and the last minutes. Returns the y coordinate below it.
fn hero(ui: &mut Ui, a: Rect, h: Hero, samples: impl Iterator<Item = f32>) -> f32 {
    let t = ui.t;
    ui.d.glyph(h.glyph, Rect::new(a.x + 2.0, a.y + 1.0, 18.0, 18.0), t.text);
    let tw = ui.d.text(h.title, STRONG, Rect::new(a.x + 27.0, a.y, a.w - 27.0, 20.0), Align::Left, t.text);
    ui.d.text(h.detail, CAPTION, Rect::new(a.x + 37.0 + tw, a.y, a.w - 39.0 - tw, 20.0), Align::Right, t.text_dim);
    let vw = ui.d.text(&h.value, DISPLAY, Rect::new(a.x + 1.0, a.y + 28.0, a.w, 44.0), Align::Left, t.text);
    ui.d.text(&h.unit, BODY, Rect::new(a.x + vw + 9.0, a.y + 43.5, a.w - vw - 10.0, 24.0), Align::Left, t.text_dim);
    ui.label(id(("hero", h.title)), Rect::new(a.x, a.y, a.w, 76.0), format!("{} {} {}", h.title, h.value, h.unit));

    graph(ui, Rect::new(a.x, a.y + 88.0, a.w, GRAPH), samples);
    a.y + 88.0 + GRAPH + 14.0
}

/// One bar per sample.
pub(super) fn graph(ui: &mut Ui, g: Rect, samples: impl Iterator<Item = f32>) {
    let t = ui.t;
    let step = g.w / SAMPLES as f32;
    for (i, v) in samples.enumerate() {
        let x = g.x + i as f32 * step;
        let bw = (step - 2.0).max(1.0);
        let bh = (g.h * v.clamp(0.0, 1.0)).max(bw);
        // Older samples fade into the glass: the eye lands on now.
        let age = 0.30 + 0.70 * (i as f32 / SAMPLES as f32);
        let c = load_color(t, v).fade(age);
        ui.d.gradient(Rect::new(x, g.bottom() - bh, bw, bh), bw * 0.5, c, c.fade(0.55));
    }
    ui.d.hairline(Rect::new(g.x, g.bottom() + 3.0, g.w, 0.0), t.hairline);
}

/// Accent colour, warming up when the load gets serious.
pub(super) fn load_color(t: &Theme, v: f32) -> Color {
    t.accent.mix(Color::hex(0xff6a4d), ((v - 0.75) / 0.2).clamp(0.0, 1.0))
}

/// A line of text that leads somewhere else.
pub(super) fn link(ui: &mut Ui, r: Rect, s: S, action: Action) {
    let label = ui.tr(s);
    let nid = id(("link", label));
    let touch = ui.button(nid, r, label, action);
    ui.wash(r, 9.0, touch, ui.t.text);
    ui.d.text(label, BODY, r.inset_xy(8.0, 0.0), Align::Left, ui.t.text);
    ui.focus_ring(nid, r, 9.0);
}

/// Height of a [`link`].
pub(super) const LINK: f32 = 28.0;

/// A horizontal gauge.
pub(super) fn gauge(ui: &mut Ui, r: Rect, v: f32, c: Color) {
    let radius = r.h * 0.5;
    ui.d.fill(r, radius, ui.t.track);
    ui.d.fill(Rect { w: (r.w * v.clamp(0.0, 1.0)).max(r.h), ..r }, radius, c);
}

/// A plain block on a slightly lighter card.
pub(super) fn plate(ui: &mut Ui, r: Rect) {
    let radius = (ui.t.panel_radius - PAD * 0.55).max(8.0);
    ui.d.fill(r, radius, ui.t.card);
}

/// A titled block on a slightly lighter card. Returns the area for its content.
pub(super) fn card(ui: &mut Ui, a: Rect, y: f32, h: f32, title: &str) -> Rect {
    let r = Rect::new(a.x, y, a.w, h);
    plate(ui, r);
    ui.d.text(title, CAPTION_BOLD, Rect::new(r.x + 12.0, r.y + 6.0, r.w - 24.0, 18.0), Align::Left, ui.t.text_dim);
    Rect::new(r.x + 12.0, r.y + HEAD - 2.0, r.w - 24.0, r.h - HEAD)
}

fn processes(ui: &mut Ui, a: Rect, y: f32, list: &[Process], value: impl Fn(&Process) -> String) -> f32 {
    let h = HEAD + TOP as f32 * ROW + 8.0;
    let title = ui.tr(S::Processes);
    let c = card(ui, a, y, h, title);
    for (i, p) in list.iter().take(TOP).enumerate() {
        let r = Rect::new(c.x, c.y + i as f32 * ROW, c.w, ROW);
        let v = value(p);
        ui.label(id(("process", i)), r, format!("{} {v}", p.name));
        let ic = Rect::new(r.x, r.y + 4.0, 16.0, 16.0);
        match p.icon {
            Some(icon) => ui.d.icon(IconDraw { id: icon, rect: ic, radius: 0.0, glyph: 0.0, ink: Color::WHITE, opacity: 1.0 }),
            None => ui.d.glyph(Glyph::App, ic, ui.t.text_dim),
        }
        let vw = ui.d.text(&v, BODY_MEDIUM, r, Align::Right, ui.t.text);
        ui.d.text(&p.name, BODY, Rect::new(r.x + 25.0, r.y, r.w - 35.0 - vw, r.h), Align::Left, ui.t.text);
    }
    y + h
}

fn cpu(ui: &mut Ui, a: Rect, m: &Model) {
    let (s, l) = (&m.stats, ui.lang);
    let title = ui.tr(S::Processor);
    let h = Hero {
        glyph: Glyph::Processor,
        title,
        detail: &s.cpu_name,
        value: format!("{:.0}", s.cpu.last() * 100.0),
        unit: if l == Lang::Fr { "% utilisé".into() } else { "% used".into() },
    };
    let mut y = hero(ui, a, h, s.cpu.iter());
    if let Some(h) = s.cpu_heat {
        y = heat(ui, a, y + GAP, h, s.cpu_heats.iter());
    } else if let Some((why, label, action)) = advice(m, l) {
        let title = ui.tr(S::Temperature);
        let c = card(ui, a, y + GAP, ADVICE, title);
        ui.d.text(why, CAPTION, Rect::new(c.x, c.y - 3.0, c.w, 16.0), Align::Left, ui.t.text_dim);
        let nid = id("reader");
        let r = Rect::new(c.x - 8.0, c.y + 14.0, c.w + 16.0, LINK);
        let touch = ui.button(nid, r, &label, action);
        ui.wash(r, 9.0, touch, ui.t.text);
        ui.d.text(&label, BODY_MEDIUM, r.inset_xy(8.0, 0.0), Align::Left, ui.t.text);
        ui.focus_ring(nid, r, 9.0);
        y += GAP + ADVICE;
    }
    let y = processes(ui, a, y + GAP, &s.by_cpu, |p| percent(p.cpu, l));

    // One capsule per core. Sixteen of them fit where sixteen labelled rows would need a second screen.
    let rows = s.cores.len().max(1).div_ceil(CORES_PER_ROW);
    let title = format!("{}  {}", ui.tr(S::Cores), s.cores.len());
    let c = card(ui, a, y + GAP, HEAD + rows as f32 * (CORE_H + 8.0) + 4.0, &title);
    let per_row = s.cores.len().clamp(1, CORES_PER_ROW);
    let step = c.w / per_row as f32;
    let w = (step - 5.0).min(14.0);
    for (i, v) in s.cores.iter().enumerate() {
        let x = c.x + (i % per_row) as f32 * step + (step - w) * 0.5;
        let r = Rect::new(x, c.y + (i / per_row) as f32 * (CORE_H + 8.0), w, CORE_H);
        ui.d.fill(r, w * 0.5, ui.t.track);
        let bh = (r.h * v.clamp(0.0, 1.0)).max(w);
        ui.d.fill(Rect::new(x, r.bottom() - bh, w, bh), w * 0.5, load_color(ui.t, *v));
        ui.label(id(("core", i)), r, format!("{} {} {}", ui.tr(S::Cores), i + 1, percent(*v, l)));
    }
}

fn memory(ui: &mut Ui, a: Rect, m: &Model) {
    let (s, l) = (&m.stats, ui.lang);
    let used = bytes(s.mem_used, l);
    let (value, unit) = used.split_once(' ').unwrap_or((&used, ""));
    let title = ui.tr(S::Memory);
    let of = if l == Lang::Fr { "sur" } else { "of" };
    let kind = s.modules.first().map_or("", |m| m.kind);
    let h =
        Hero { glyph: Glyph::Memory, title, detail: kind, value: value.to_owned(), unit: format!("{unit} {of} {}", bytes(s.mem_total, l)) };
    let y = hero(ui, a, h, s.mem.iter());
    processes(ui, a, y + GAP, &s.by_memory, |p| bytes(p.memory, l));
}

const HEAT: f32 = 84.0;
const ADVICE: f32 = 76.0;

/// How to get the temperature of the processor: why, what to press, and what that does.
fn advice(m: &Model, l: Lang) -> Option<(&'static str, String, Action)> {
    let s = &m.stats;
    if s.cpu_own == Some(false) {
        return Some((S::HeatOnce.get(l), S::HeatOwn.get(l).into(), Action::OwnHeat(true)));
    }
    let (who, path) = s.cpu_reader.as_ref()?;
    Some((S::HeatAdvice.get(l), format!("{} {who}", S::Launch.get(l)), Action::Open(path.clone())))
}
const FACT: f32 = 40.0;

/// Name, value, and share of what it could be.
fn facts(m: &Model, l: Lang) -> Vec<(S, String, f32)> {
    let Some(c) = m.stats.card else { return Vec::new() };
    let share = |a: u64, b: u64| if b > 0 { a as f32 / b as f32 } else { 0.0 };
    let mut out = vec![(S::VideoMemory, format!("{} / {}", bytes(c.used, l), gigabytes(c.total, l)), share(c.used, c.total))];
    out.extend(c.power.map(|p| (S::Power, percent(p, l), p)));
    // No card says how fast its fan can go: about three thousand turns for most.
    let turning =
        |n: u32| if n == 0 { S::FanAtRest.get(l).to_owned() } else { format!("{n} {}", if l == Lang::Fr { "tr/min" } else { "rpm" }) };
    out.extend(c.fan.map(|n| (S::Fan, turning(n), n as f32 / 3000.0)));
    out
}

pub fn degrees(v: f32, l: Lang) -> String {
    if l == Lang::Fr { format!("{v:.0} °C") } else { format!("{v:.0}°C") }
}

/// Degrees, now and lately. Returns the y coordinate below.
fn heat(ui: &mut Ui, a: Rect, y: f32, now: f32, before: impl Iterator<Item = f32>) -> f32 {
    let title = ui.tr(S::Temperature);
    let c = card(ui, a, y, HEAT, title);
    let v = degrees(now, ui.lang);
    ui.d.text(&v, BODY_MEDIUM, Rect::new(c.x, y + 5.0, c.w, 20.0), Align::Right, ui.t.text);
    ui.label(id("heat"), c, format!("{title} {v}"));
    let tw = ui.d.measure(&v, BODY_MEDIUM, 100.0);
    ui.d.glyph(Glyph::Heat, Rect::new(c.right() - tw - 20.0, y + 7.0, 15.0, 15.0), ui.t.text_dim);
    graph(ui, Rect::new(c.x, c.y + 2.0, c.w, c.h - 6.0), before);
    y + HEAT
}

fn gpu(ui: &mut Ui, a: Rect, m: &Model) {
    let (s, l) = (&m.stats, ui.lang);
    let title = ui.tr(S::Graphics);
    let h = Hero {
        glyph: Glyph::Graphics,
        title,
        detail: &s.card_name,
        value: format!("{:.0}", s.gpu.last() * 100.0),
        unit: if l == Lang::Fr { "% utilisé".into() } else { "% used".into() },
    };
    let mut y = hero(ui, a, h, s.gpu.iter());
    if let Some(h) = s.card.and_then(|c| c.heat) {
        y = heat(ui, a, y + GAP, h, s.heat.iter());
    }
    let all = facts(m, l);
    let r = Rect::new(a.x, y + GAP, a.w, all.len() as f32 * FACT + 16.0);
    plate(ui, r);
    for (i, (name, value, share)) in all.into_iter().enumerate() {
        let c = Rect::new(r.x + 12.0, r.y + 8.0 + i as f32 * FACT, r.w - 24.0, FACT);
        let name = ui.tr(name);
        ui.label(id(("fact", i)), c, format!("{name} {value}"));
        ui.d.text(name, BODY, Rect { h: 22.0, ..c }, Align::Left, ui.t.text);
        ui.d.text(&value, BODY_MEDIUM, Rect { h: 22.0, ..c }, Align::Right, ui.t.text);
        let color = load_color(ui.t, share);
        gauge(ui, Rect::new(c.x, c.y + 26.0, c.w, 5.0), share, color);
    }
}

pub fn charge(c: Charge) -> Option<S> {
    match c {
        Charge::Wired => Some(S::Wired),
        Charge::Level(0) => Some(S::ChargeEmpty),
        Charge::Level(1) => Some(S::ChargeLow),
        Charge::Level(2) => Some(S::ChargeMedium),
        Charge::Level(_) => Some(S::ChargeFull),
        Charge::Unknown => None,
    }
}

fn pads(ui: &mut Ui, a: Rect, m: &Model) {
    let t = ui.t;
    let title = ui.tr(S::Gamepads);
    ui.d.text(title, STRONG, Rect::new(a.x + 2.0, a.y, a.w, 20.0), Align::Left, t.text);
    if m.bar.pads.is_empty() {
        let s = ui.tr(S::NoGamepad);
        let r = Rect::new(a.x + 2.0, a.y + HEAD, a.w, 22.0);
        ui.d.text(s, BODY, r, Align::Left, t.text_dim);
        ui.label(id("no-pad"), r, s.into());
    }
    let mut y = a.y + HEAD;
    for (i, p) in m.bar.pads.iter().enumerate() {
        let r = Rect::new(a.x, y, a.w, pad_row(p) - 6.0);
        y += pad_row(p);
        plate(ui, r);
        ui.d.glyph(Glyph::Gamepad, Rect::new(r.x + 10.0, r.y + 9.0, 22.0, 22.0), t.text);
        let number = format!("{} {}", ui.tr(S::Gamepad), p.seat.map_or(i + 1, usize::from));
        let name = if p.name.is_empty() { &number } else { &p.name };
        let state = charge(p.charge).map(|s| ui.tr(s)).unwrap_or_default();
        let kind = if p.radio.is_some() { "Bluetooth" } else { "" };
        // What it is called, then all there is to know about it.
        let known = [if p.name.is_empty() { "" } else { &number }, kind, state];
        let detail = known.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
        ui.label(id(("pad", i)), Rect { h: 40.0, ..r }, format!("{name}, {detail}"));
        ui.d.text(name, BODY_MEDIUM, Rect::new(r.x + 42.0, r.y + 4.0, r.w - 90.0, 18.0), Align::Left, t.text);
        ui.d.text(&detail, CAPTION, Rect::new(r.x + 42.0, r.y + 21.0, r.w - 90.0, 15.0), Align::Left, t.text_dim);
        let buttons = [(S::PadShake, Action::PadShake(i), p.seat.is_some()), (S::PadOff, Action::PadOff(i), can_leave(p))];
        let mut x = r.x + 10.0;
        for (s, action, _) in buttons.into_iter().filter(|b| b.2) {
            let s = ui.tr(s);
            let b = Rect::new(x, r.y + 44.0, ui.d.measure(s, CAPTION, 200.0).ceil() + 22.0, 24.0);
            let nid = id((s, i));
            let touch = ui.button(nid, b, s, action);
            ui.d.fill(b, 12.0, t.track);
            ui.wash(b, 12.0, touch, t.text);
            ui.d.text(s, CAPTION, b, Align::Center, t.text);
            ui.focus_ring(nid, b, 12.0);
            x = b.right() + 7.0;
        }
        if let Charge::Level(n) = p.charge {
            for k in 0..3 {
                let b = Rect::new(r.right() - 38.0 + k as f32 * 9.0, r.y + 14.0, 6.0, 12.0);
                let on = if n <= 1 { Color::hex(0xff6a4d) } else { Color::hex(0x35c759) };
                ui.d.fill(b, 2.0, if k < n.max(1) as usize && n > 0 { on } else { t.track });
            }
        }
    }
    let foot = a.bottom() - 2.0 * LINK;
    link(ui, Rect::new(a.x - 6.0, foot, a.w + 12.0, LINK), S::PadSettings, Action::System(SystemOp::PadSettings));
    link(ui, Rect::new(a.x - 6.0, foot + LINK, a.w + 12.0, LINK), S::BluetoothSettings, Action::System(SystemOp::BluetoothSettings));
}

/// Under this much a battery is shown in red.
pub(super) const LOW: u8 = 20;

fn phone_row(p: &Phone) -> f32 {
    46.0 + if p.room.is_some() { 66.0 } else { 24.0 } + 6.0
}

/// In words: `Pixel 9, 80 %`.
pub(super) fn phone_said(p: &Phone, l: Lang) -> String {
    let name = if p.name.is_empty() { S::Phone.get(l) } else { &p.name };
    let level = p.battery.map_or(String::new(), |b| format!(", {}", whole(b, l)));
    let state = if p.charging { format!(", {}", S::Charging.get(l)) } else { String::new() };
    format!("{name}{level}{state}")
}

fn whole(v: u8, l: Lang) -> String {
    if l == Lang::Fr { format!("{v} %") } else { format!("{v}%") }
}

fn phones(ui: &mut Ui, a: Rect, m: &Model) {
    let (t, l) = (ui.t, ui.lang);
    let title = ui.tr(if m.bar.phones.len() > 1 { S::Phones } else { S::Phone });
    ui.d.text(title, STRONG, Rect::new(a.x + 2.0, a.y, a.w, 20.0), Align::Left, t.text);
    let mut y = a.y + HEAD;
    if m.bar.phones.is_empty() {
        let s = ui.tr(S::NoPhone);
        let r = Rect::new(a.x + 2.0, y, a.w, 22.0);
        ui.d.text(s, BODY, r, Align::Left, t.text_dim);
        ui.label(id("no-phone"), r, s.into());
    }
    for (i, p) in m.bar.phones.iter().enumerate() {
        let r = Rect::new(a.x, y, a.w, phone_row(p) - 6.0);
        y += phone_row(p);
        plate(ui, r);
        ui.d.glyph(Glyph::Phone, Rect::new(r.x + 9.0, r.y + 11.0, 24.0, 24.0), t.text);
        let name = if p.name.is_empty() { ui.tr(S::Phone) } else { &p.name };
        ui.label(id(("phone", i)), Rect { h: 40.0, ..r }, phone_said(p, l));
        let right = r.right() - 12.0;
        let end = if p.battery.is_some() { 52.0 } else { 0.0 } + if p.charging { 18.0 } else { 0.0 };
        ui.d.text(name, BODY_MEDIUM, Rect::new(r.x + 42.0, r.y + 7.0, right - r.x - 42.0 - end, 18.0), Align::Left, t.text);
        if p.charging {
            let said = p.battery.map_or(0.0, |b| ui.d.measure(&whole(b, l), BODY, 50.0) + 3.0);
            ui.d.glyph(Glyph::Bolt, Rect::new(right - said - 15.0, r.y + 8.5, 15.0, 15.0), Color::hex(0x35c759));
        }
        if let Some(b) = p.battery {
            ui.d.text(&whole(b, l), BODY, Rect::new(right - 50.0, r.y + 7.0, 50.0, 18.0), Align::Right, t.text);
            let c = Color::hex(if b <= LOW && !p.charging { 0xff5147 } else { 0x35c759 });
            gauge(ui, Rect::new(r.x + 42.0, r.y + 31.0, right - r.x - 42.0, 5.0), b as f32 / 100.0, c);
        }
        let Some((used, whole)) = p.room else {
            // Android asks what the cable is for, an iPhone whether it trusts this PC.
            let s = ui.tr(if p.name.contains("iPhone") { S::PhoneLocked } else { S::PhoneCharging });
            let line = Rect::new(r.x + 12.0, r.y + 45.0, r.w - 24.0, 16.0);
            ui.d.text(s, CAPTION, line, Align::Left, t.text_dim);
            ui.label(id(("phone-locked", i)), line, s.into());
            continue;
        };
        let free = ui.tr(S::FreeOf).replace("{}", &bytes(whole.saturating_sub(used), l)).replace("{all}", &bytes(whole, l));
        let line = Rect::new(r.x + 12.0, r.y + 46.0, r.w - 24.0, 16.0);
        ui.d.text(&free, CAPTION, line, Align::Left, t.text_dim);
        ui.label(id(("phone-room", i)), line, free);
        gauge(ui, Rect::new(line.x, r.y + 65.0, line.w, 4.0), used as f32 / whole as f32, t.accent);
        let mut x = r.x + 10.0;
        for (s, photos) in [(S::PhoneFiles, false), (S::PhonePhotos, true)] {
            let s = ui.tr(s);
            let b = Rect::new(x, r.y + 78.0, ui.d.measure(s, CAPTION, 200.0).ceil() + 26.0, 26.0);
            let nid = id((s, i));
            let touch = ui.button(nid, b, s, Action::PhoneOpen(i, photos));
            ui.d.fill(b, 13.0, t.track);
            ui.wash(b, 13.0, touch, t.text);
            ui.d.text(s, CAPTION, b, Align::Center, t.text);
            ui.focus_ring(nid, b, 13.0);
            x = b.right() + 7.0;
        }
    }
    let mut foot = Rect::new(a.x - 6.0, a.bottom() - LINK, a.w + 12.0, LINK);
    link(ui, foot, S::PhoneSettings, Action::System(SystemOp::PhoneSettings));
    if m.bar.phone_link {
        foot.y -= LINK;
        link(ui, foot, S::PhoneLink, Action::System(SystemOp::PhoneLink));
    }
}

fn volume(ui: &mut Ui, a: Rect, m: &Model) {
    let sound = m.bar.sound.unwrap_or_default();
    let l = ui.lang;
    let t = ui.t;
    let title = ui.tr(S::Volume);
    ui.d.text(title, STRONG, Rect::new(a.x + 2.0, a.y, a.w, 20.0), Align::Left, t.text);
    let v = if sound.muted { ui.tr(S::Muted).to_owned() } else { percent(sound.level, l).replace(",0", "").replace(".0", "") };
    ui.d.text(&v, BODY, Rect::new(a.x, a.y, a.w - 2.0, 20.0), Align::Right, t.text_dim);
    let mute = ui.tr(S::Mute);
    ui.icon_button(id("mute"), Rect::new(a.x - 4.0, a.y + 28.0, 32.0, 32.0), speaker(m), 19.0, mute, Action::ToggleMute);
    ui.slider(
        id("volume"),
        Rect::new(a.x + 38.0, a.y + 30.0, a.w - 44.0, 28.0),
        title,
        Range { value: sound.level, min: 0.0, max: 1.0 },
        Action::Volume,
    );
    link(ui, Rect::new(a.x - 6.0, a.y + 68.0, a.w + 12.0, LINK), S::SoundSettings, Action::System(SystemOp::SoundSettings));
}

fn tray(ui: &mut Ui, a: Rect, m: &Model) {
    let (_, icons) = m.bar.tray_split(m.bar.tray_room);
    let t = ui.t;
    let title = ui.tr(S::HiddenIcons);
    ui.d.text(title, CAPTION_BOLD, Rect::new(a.x + 2.0, a.y - 1.0, a.w, 18.0), Align::Left, t.text_dim);
    let top = a.y + HEAD - 4.0;
    if icons.is_empty() {
        let s = ui.tr(S::NoIcons);
        let r = Rect::new(a.x + 2.0, top, a.w, 24.0);
        ui.d.text(s, BODY, r, Align::Left, t.text_dim);
        ui.label(id("no-tray"), r, s.into());
        return;
    }
    let to_bar = ui.tr(S::ToBar);
    let mut held = None;
    for (i, icon) in icons.into_iter().enumerate() {
        let r = Rect::new(a.x - 6.0, top + i as f32 * TRAY_ROW, a.w + 12.0, TRAY_ROW);
        let nid = id(("tray", icon.key));
        // Beside the button, not under it.
        let clicks = if icon.shown { r } else { Rect { w: r.w - 36.0, ..r } };
        let touch = ui.node(Node {
            id: nid,
            rect: clicks,
            role: Role::Button,
            label: icon.label().into(),
            action: Some(Action::TrayClick(icon.key, false)),
            alt: Some(Action::TrayClick(icon.key, true)),
            checked: None,
            range: None,
        });
        ui.wash(r.inset_xy(0.0, 1.0), 10.0, touch, t.text);
        let pulled = m.pulled.as_ref().filter(|p| p.key == icon.key);
        let face = Rect::new(r.x + 10.0, r.y + (TRAY_ROW - 16.0) * 0.5, 16.0, 16.0);
        super::tray_icon(ui, icon, face, t.text, if pulled.is_some() { 0.3 } else { 1.0 });
        held = pulled.map(|p| (icon, p.at)).or(held);
        // Some tell a whole story in there: the first line is the name.
        let name = icon.label().lines().next().unwrap_or_default();
        ui.d.text(name, BODY, Rect::new(r.x + 37.0, r.y, r.w - 75.0, r.h), Align::Left, t.text);
        ui.focus_ring(nid, r.inset_xy(0.0, 1.0), 10.0);
        // One that is only here for lack of room has been asked for already.
        if !icon.shown {
            let b = Rect::new(r.right() - 32.0, r.y + 4.0, 26.0, 26.0);
            ui.icon_button(id(("to-bar", icon.key)), b, Glyph::Plus, 14.0, to_bar, Action::TrayShow(icon.program.clone(), true));
        }
    }
    let hint = ui.tr(S::TrayHint);
    ui.d.text(hint, CAPTION, Rect::new(a.x + 2.0, a.bottom() - 16.0, a.w, 16.0), Align::Left, t.text_dim);
    if let Some((icon, (x, y))) = held {
        let r = Rect::new(x - 17.0, y - 17.0, 34.0, 34.0);
        ui.d.shadow(r, None, 11.0, 9.0, 3.0, 0.0, Color::BLACK.alpha(0.35));
        ui.d.fill(r, 11.0, t.accent.alpha(0.9));
        super::tray_icon(ui, icon, r.inset(9.0), t.on_accent, 1.0);
    }
}
