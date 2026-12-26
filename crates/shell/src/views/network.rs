//! Network and battery panels.

use oedess_core::color::Color;
use oedess_core::geom::Rect;
use oedess_core::text::{S, duration, percent, rate};

use super::bar::link as link_glyph;
use super::panel::{GAP, HEAD, LINK, PAD, card, gauge, link};
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Model, SAMPLES, SystemOp};
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, DISPLAY, Node, Role, STRONG, Ui, id};

const W: f32 = 312.0;
const GRAPH: f32 = 40.0;
const RATES: f32 = 78.0 + GRAPH;
const ROW: f32 = 32.0;
const LISTED: usize = 7;
const DENIED: f32 = 74.0;

/// Content of the battery panel.
pub const BATTERY: (f32, f32) = (280.0, 100.0 + LINK);

pub fn size(m: &Model) -> (f32, f32) {
    let c = &m.connection;
    let list = match (c.wireless, c.denied) {
        (false, _) => 0.0,
        (_, true) => GAP + HEAD + DENIED,
        _ => GAP + HEAD + c.networks.len().clamp(1, LISTED) as f32 * ROW + 6.0,
    };
    (W, RATES + list + 8.0 + LINK)
}

pub fn draw(ui: &mut Ui, a: Rect, m: &Model) {
    let (c, t, l) = (&m.connection, ui.t, ui.lang);
    let online = !c.adapter.is_empty();
    ui.d.glyph(link_glyph(m.bar.link), Rect::new(a.x + 2.0, a.y + 1.0, 18.0, 18.0), t.text);
    let name = match (online, c.name.is_empty()) {
        (false, _) => ui.tr(S::Offline),
        (_, true) => ui.tr(S::Connected),
        _ => &c.name,
    };
    ui.d.text(name, STRONG, Rect::new(a.x + 27.0, a.y, a.w - 130.0, 20.0), Align::Left, t.text);
    ui.d.text(&c.address, CAPTION, Rect::new(a.x, a.y, a.w - 2.0, 20.0), Align::Right, t.text_dim);
    ui.d.text(&c.adapter, CAPTION, Rect::new(a.x + 27.0, a.y + 20.0, a.w - 30.0, 16.0), Align::Left, t.text_dim);
    ui.label(id("connection"), Rect::new(a.x, a.y, a.w, 36.0), format!("{name}, {} {}", ui.tr(S::Address), c.address));

    let half = a.w * 0.5;
    for (i, (g, s, v)) in [(Glyph::Down, S::Download, c.down), (Glyph::Up, S::Upload, c.up)].into_iter().enumerate() {
        let r = Rect::new(a.x + i as f32 * half, a.y + 44.0, half, 22.0);
        let shown = rate(v, l);
        ui.d.glyph(g, Rect::new(r.x + 2.0, r.y + 3.0, 16.0, 16.0), t.text_dim);
        ui.d.text(&shown, BODY_MEDIUM, Rect::new(r.x + 24.0, r.y, r.w - 24.0, r.h), Align::Left, t.text);
        ui.label(id(("rate", i)), r, format!("{} {shown}", ui.tr(s)));
    }
    let g = Rect::new(a.x, a.y + 74.0, a.w, GRAPH);
    let step = g.w / SAMPLES as f32;
    let peak = m.traffic.iter().fold(64e3f32, f32::max);
    for (i, v) in m.traffic.iter().enumerate() {
        let bw = (step - 2.0).max(1.0);
        let bh = (g.h * (v / peak)).max(bw);
        let c = t.accent.fade(0.30 + 0.70 * (i as f32 / SAMPLES as f32));
        ui.d.gradient(Rect::new(g.x + i as f32 * step, g.bottom() - bh, bw, bh), bw * 0.5, c, c.fade(0.55));
    }

    let mut y = a.y + RATES;
    if c.wireless {
        y += GAP;
        let title = ui.tr(S::Networks);
        if c.denied {
            let r = card(ui, a, y, HEAD + DENIED, title);
            let s = ui.tr(S::WifiDenied);
            let h = ui.d.paragraph(s, CAPTION, r.x, r.y - 2.0, r.w, t.text_dim);
            ui.label(id("denied"), Rect::new(r.x, r.y, r.w, h), s.into());
            let r = Rect::new(r.x - 8.0, r.y + DENIED - LINK - 4.0, r.w + 16.0, LINK);
            link(ui, r, S::LocationSettings, Action::System(SystemOp::LocationSettings));
            y += HEAD + DENIED;
        } else {
            let n = c.networks.len().clamp(1, LISTED);
            let h = HEAD + n as f32 * ROW + 6.0;
            let r = card(ui, a, y, h, title);
            if c.networks.is_empty() {
                let s = ui.tr(S::NoNetwork);
                ui.d.text(s, BODY, Rect::new(r.x, r.y, r.w, ROW), Align::Left, t.text_dim);
                ui.label(id("no-network"), r, s.into());
            }
            for (i, w) in c.networks.iter().take(LISTED).enumerate() {
                let r = Rect::new(r.x - 6.0, r.y + i as f32 * ROW, r.w + 12.0, ROW);
                // Windows asks for passwords itself, and better than we would.
                let action = match (w.connected, w.known) {
                    (true, _) => None,
                    (_, true) => Some(Action::Connect(w.name.clone())),
                    _ => Some(Action::System(SystemOp::WifiSettings)),
                };
                let nid = id(("network", &w.name));
                let mut label = w.name.clone();
                for (on, s) in [(w.connected, S::Connected), (w.secured, S::Secured)] {
                    if on {
                        label += ", ";
                        label += ui.tr(s);
                    }
                }
                let role = if action.is_some() { Role::Button } else { Role::Text };
                let touch = ui.node(Node { id: nid, rect: r, role, label, action, alt: None, checked: None, range: None });
                ui.wash(r, 9.0, touch, t.text);
                let ink = if w.connected { t.accent } else { t.text };
                let bars = link_glyph(crate::model::Link::Wifi(w.bars));
                ui.d.glyph(bars, Rect::new(r.x + 6.0, r.y + 7.5, 17.0, 17.0), ink);
                let style = if w.connected { BODY_MEDIUM } else { BODY };
                ui.d.text(&w.name, style, Rect::new(r.x + 32.0, r.y, r.w - 62.0, r.h), Align::Left, t.text);
                if w.secured {
                    ui.d.glyph(Glyph::Padlock, Rect::new(r.right() - 21.0, r.y + 9.0, 14.0, 14.0), t.text_dim);
                }
                ui.focus_ring(nid, r, 9.0);
            }
            y += h;
        }
    }
    link(ui, Rect::new(a.x - 6.0, y + 8.0, a.w + 12.0, LINK), S::NetworkSettings, Action::System(SystemOp::NetworkSettings));
}

pub fn battery(ui: &mut Ui, a: Rect, m: &Model) {
    let (t, l) = (ui.t, ui.lang);
    let b = m.bar.battery.unwrap_or_default();
    let title = ui.tr(S::Battery);
    ui.d.text(title, STRONG, Rect::new(a.x + 2.0, a.y, a.w, 20.0), Align::Left, t.text);
    let state = ui.tr(match (b.charging, b.plugged) {
        (true, _) => S::Charging,
        (_, true) => S::PluggedIn,
        _ => S::OnBattery,
    });
    ui.d.text(state, CAPTION, Rect::new(a.x, a.y, a.w - 2.0, 20.0), Align::Right, t.text_dim);
    let level = percent(b.level, l).replace(",0", "").replace(".0", "");
    let w = ui.d.text(&level, DISPLAY, Rect::new(a.x + 1.0, a.y + 24.0, a.w, 44.0), Align::Left, t.text);
    let detail = match b.left {
        Some(left) if !b.plugged => format!("{} {}", duration(left as u64, l), ui.tr(S::Remaining)),
        _ if b.saver => ui.tr(S::BatterySaver).into(),
        _ => String::new(),
    };
    ui.d.text(&detail, BODY, Rect::new(a.x + w + 10.0, a.y + 39.5, a.w - w - 12.0, 24.0), Align::Left, t.text_dim);
    ui.label(id("battery"), Rect::new(a.x, a.y, a.w, 70.0), format!("{title} {level}, {state}. {detail}"));
    let c = if b.charging {
        Color::hex(0x35c759)
    } else if b.level <= 0.2 {
        Color::hex(0xff5147)
    } else {
        t.accent
    };
    gauge(ui, Rect::new(a.x + 1.0, a.y + 78.0, a.w - 2.0, 8.0), b.level, c);
    let r = Rect::new(a.x - PAD * 0.45, a.y + 98.0, a.w + PAD * 0.9, LINK);
    link(ui, r, S::PowerSettings, Action::System(SystemOp::PowerSettings));
}
