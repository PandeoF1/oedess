use oedess_core::color::Color;
use oedess_core::geom::Rect;
use oedess_core::style::Theme;
use oedess_core::text::{Lang, S, bytes, percent};

use super::bar::speaker;
use super::{MARGIN, Reveal, about, calendar, control, launcher, network};
use crate::gfx::draw::{Align, IconDraw};
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Model, PanelKind, Process, SAMPLES, SystemOp};
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, CAPTION_BOLD, DISPLAY, Node, Range, Role, STRONG, Ui, id};

const W: f32 = 312.0;
pub(super) const PAD: f32 = 14.0;
pub(super) const GAP: f32 = 10.0;
const GRAPH: f32 = 62.0;
const ROW: f32 = 24.0;
pub(super) const HEAD: f32 = 30.0;
const CORES_PER_ROW: usize = 16;
const CORE_H: f32 = 44.0;
const TRAY_CELL: f32 = 44.0;
const TRAY_COLS: usize = 5;

/// Processes listed in a panel.
pub const TOP: usize = 5;

pub fn size(kind: PanelKind, m: &Model) -> (f32, f32) {
    let list = |n: usize| HEAD + n as f32 * ROW + 8.0;
    let hero = 88.0 + GRAPH + 14.0;
    let (w, h) = match kind {
        PanelKind::Cpu => {
            let rows = m.stats.cores.len().max(1).div_ceil(CORES_PER_ROW) as f32;
            (W, hero + GAP + list(TOP) + GAP + HEAD + rows * (CORE_H + 8.0) + 4.0)
        }
        PanelKind::Memory => {
            let modules = m.stats.modules.len();
            let extra = if modules > 0 { GAP + HEAD + modules.div_ceil(2) as f32 * 52.0 + 4.0 } else { 0.0 };
            (W, hero + GAP + list(TOP) + extra)
        }
        PanelKind::Volume => (W, 96.0),
        PanelKind::Tray => {
            let rows = m.bar.tray.len().max(1).div_ceil(TRAY_COLS) as f32;
            (TRAY_COLS as f32 * TRAY_CELL + 2.0 * PAD, rows * TRAY_CELL)
        }
        PanelKind::Control => control::size(m),
        PanelKind::Calendar => calendar::size(),
        PanelKind::Network => network::size(m),
        PanelKind::Battery => network::BATTERY,
        PanelKind::Launcher => launcher::size(m),
        PanelKind::About => about::SIZE,
    };
    (w + 2.0 * MARGIN, h + 2.0 * PAD + 2.0 * MARGIN)
}

pub fn draw(ui: &mut Ui, reveal: &mut Reveal, size: (f32, f32), kind: PanelKind, m: &Model) {
    let pane = Rect::new(MARGIN, MARGIN, size.0 - 2.0 * MARGIN, size.1 - 2.0 * MARGIN);
    reveal.pane(ui, pane);
    let area = pane.inset(PAD);
    match kind {
        PanelKind::Cpu => cpu(ui, area, m),
        PanelKind::Memory => memory(ui, area, m),
        PanelKind::Volume => volume(ui, area, m),
        PanelKind::Tray => tray(ui, area, m),
        PanelKind::Control => control::draw(ui, area, m),
        PanelKind::Calendar => calendar::draw(ui, area, m),
        PanelKind::Network => network::draw(ui, area, m),
        PanelKind::Battery => network::battery(ui, area, m),
        PanelKind::Launcher => launcher::draw(ui, area, m),
        PanelKind::About => about::draw(ui, area, m),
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

    let g = Rect::new(a.x, a.y + 88.0, a.w, GRAPH);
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
    a.y + 88.0 + GRAPH + 14.0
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
    let y = hero(ui, a, h, s.cpu.iter());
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
    let y = processes(ui, a, y + GAP, &s.by_memory, |p| bytes(p.memory, l));
    if s.modules.is_empty() {
        return;
    }
    let rows = s.modules.len().div_ceil(2) as f32;
    let title = ui.tr(S::Modules);
    let c = card(ui, a, y + GAP, HEAD + rows * 52.0 + 4.0, title);
    let w = (c.w - 8.0) * 0.5;
    for (i, d) in s.modules.iter().enumerate() {
        let r = Rect::new(c.x + (i % 2) as f32 * (w + 8.0), c.y + (i / 2) as f32 * 52.0, w, 44.0);
        ui.d.fill(r, 8.0, ui.t.track.fade(0.7));
        // The contacts along the bottom make it read as a memory stick at a glance.
        for k in 0..13 {
            let x = r.x + 9.0 + k as f32 * (r.w - 20.0) / 13.0 + if k > 7 { 3.0 } else { 0.0 };
            ui.d.fill(Rect::new(x, r.bottom() - 5.0, 4.0, 3.0), 1.0, Color::hex(0xe2b45a).alpha(0.85));
        }
        let vendor = if d.vendor.is_empty() { "—" } else { &d.vendor };
        let size = bytes((d.size_mb as u64) << 20, l).replace(",0", "").replace(".0", "");
        let speed = if d.speed > 0 { format!("{size} · {} MT/s", d.speed) } else { size };
        ui.label(id(("module", i)), r, format!("{vendor} {speed}"));
        ui.d.text(vendor, CAPTION_BOLD, Rect::new(r.x + 9.0, r.y + 4.0, r.w - 18.0, 16.0), Align::Left, ui.t.text);
        ui.d.text(&speed, CAPTION, Rect::new(r.x + 9.0, r.y + 19.0, r.w - 18.0, 16.0), Align::Left, ui.t.text_dim);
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
    if m.bar.tray.is_empty() {
        let s = ui.tr(S::NoIcons);
        ui.d.text(s, BODY, a, Align::Center, ui.t.text_dim);
        ui.label(id("no-tray"), a, s.into());
        return;
    }
    for (i, t) in m.bar.tray.iter().enumerate() {
        let r = Rect::new(a.x + (i % TRAY_COLS) as f32 * TRAY_CELL, a.y + (i / TRAY_COLS) as f32 * TRAY_CELL, TRAY_CELL, TRAY_CELL);
        let nid = id(("tray", i));
        let touch = ui.node(Node {
            id: nid,
            rect: r,
            role: Role::Button,
            label: t.tip.clone(),
            action: Some(Action::TrayClick(i, false)),
            alt: Some(Action::TrayClick(i, true)),
            checked: None,
            range: None,
        });
        ui.wash(r.inset(2.0), 11.0, touch, ui.t.text);
        let ic = r.inset((TRAY_CELL - 20.0) * 0.5);
        match t.icon {
            Some(icon) => {
                // Windows expects these to sit on a taskbar, whose colour is not ours.
                let lost = ui.d.icons.info(icon).is_some_and(|i| i.lost_on(ui.t.dark));
                let (glyph, ink) = if lost { (-1.0, ui.t.text) } else { (0.0, Color::WHITE) };
                ui.d.icon(IconDraw { id: icon, rect: ic, radius: 0.0, glyph, ink, opacity: 1.0 })
            }
            None => ui.d.glyph(Glyph::App, ic, ui.t.text_dim),
        }
        ui.focus_ring(nid, r.inset(2.0), 11.0);
    }
}
