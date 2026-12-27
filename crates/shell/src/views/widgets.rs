//! Cards that live on the desktop, under every window.

use oedess_core::config::Widget;
use oedess_core::geom::Rect;
use oedess_core::text::{S, percent};

use super::calendar::{self, capital};
use super::panel::{PAD, degrees, gauge, load_color};
use super::player;
use crate::gfx::GlassSpec;
use crate::gfx::atlas::{TextStyle, Weight};
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Model, PanelKind};
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, STRONG, Ui, id};

const W: f32 = calendar::PAGE.0 + 2.0 * PAD;
const TIME: TextStyle = TextStyle::new(54.0, Weight::Light);
const DEGREES: TextStyle = TextStyle::new(44.0, Weight::Light);
const ROW: f32 = 38.0;

pub fn size(w: Widget) -> (f32, f32) {
    let h = match w {
        Widget::Clock => 92.0,
        Widget::Dial => return (184.0, 184.0),
        Widget::Calendar => calendar::PAGE.1,
        Widget::System => 4.0 * ROW - 6.0,
        Widget::Weather => 142.0,
        Widget::Media => player::HEIGHT - 6.0,
    };
    (W, h + 2.0 * PAD)
}

pub fn draw(ui: &mut Ui, r: Rect, w: Widget, m: &Model) {
    let t = ui.t;
    let radius = if w == Widget::Dial { r.w * 0.5 } else { t.panel_radius };
    ui.d.glass(GlassSpec {
        rect: r,
        second: None,
        radius,
        reach: 0.0,
        optics: t.panel,
        // Nothing but the wallpaper can be behind them.
        picture: 1.0,
        calm: 1.0,
        clear: false,
        shadow: t.shadow * 0.6,
        opacity: 1.0,
    });
    if t.high_contrast {
        ui.d.stroke(r, radius, 2.0, t.text);
    }
    let a = r.inset(PAD);
    match w {
        Widget::Clock => clock(ui, a, m),
        Widget::Dial => dial(ui, r, m),
        Widget::Calendar => calendar::page(ui, a, m, false),
        Widget::System => system(ui, a, m),
        Widget::Weather => weather(ui, a, m),
        Widget::Media => player::draw(ui, a, m),
    }
}

fn clock(ui: &mut Ui, a: Rect, m: &Model) {
    let t = ui.t;
    ui.d.text(&m.bar.time, TIME, Rect::new(a.x, a.y, a.w, 66.0), Align::Center, t.text);
    ui.d.text(&capital(&m.calendar.long), BODY_MEDIUM, Rect::new(a.x, a.y + 68.0, a.w, 20.0), Align::Center, t.text_dim);
    ui.label(id("widget-clock"), a, format!("{} {}", m.bar.time, m.calendar.long));
}

/// A clock with hands. They are drawn as strings of dots, close enough to be lines.
fn dial(ui: &mut Ui, r: Rect, m: &Model) {
    let t = ui.t;
    let (cx, cy) = r.center();
    let radius = r.w * 0.5;
    let at = |turn: f32, d: f32| {
        let a = turn * std::f32::consts::TAU;
        (cx + a.sin() * d, cy - a.cos() * d)
    };
    for i in 0..60 {
        let hour = i % 5 == 0;
        let (x, y) = at(i as f32 / 60.0, radius - 13.0);
        let d = if hour { 4.0 } else { 1.8 };
        ui.d.fill(Rect::new(x - d * 0.5, y - d * 0.5, d, d), d * 0.5, if hour { t.text } else { t.text_dim.fade(0.7) });
    }
    let (h, min) = m.clock;
    let mut hand = |turn: f32, from: f32, to: f32, w: f32, c| {
        let n = ((to - from) * 2.0) as u32;
        for i in 0..=n {
            let (x, y) = at(turn, from + (to - from) * i as f32 / n as f32);
            ui.d.fill(Rect::new(x - w * 0.5, y - w * 0.5, w, w), w * 0.5, c);
        }
    };
    hand((h as f32 + min as f32 / 60.0) / 12.0, 0.0, radius * 0.48, 6.0, t.text.alpha(1.0));
    hand(min as f32 / 60.0, 0.0, radius * 0.72, 4.0, t.text.alpha(1.0));
    ui.d.fill(Rect::new(cx - 6.0, cy - 6.0, 12.0, 12.0), 6.0, t.accent);
    ui.label(id("widget-dial"), r, m.bar.time.clone());
}

fn system(ui: &mut Ui, a: Rect, m: &Model) {
    let (t, l) = (ui.t, ui.lang);
    let (free, total) = m.about.disk;
    let disk = if total > 0 { 1.0 - free as f32 / total as f32 } else { 0.0 };
    let heat = m.stats.card.and_then(|c| c.heat);
    let rows = [
        (Glyph::Processor, S::Processor, m.stats.cpu.last(), None, Some(PanelKind::Cpu)),
        (Glyph::Memory, S::Memory, m.stats.mem.last(), None, Some(PanelKind::Memory)),
        (Glyph::Graphics, S::Graphics, m.stats.gpu.last(), heat, Some(PanelKind::Gpu)),
        (Glyph::Disk, S::Storage, disk, None, None),
    ];
    for (i, (g, s, v, heat, panel)) in rows.into_iter().enumerate() {
        let r = Rect::new(a.x, a.y + i as f32 * ROW, a.w, 32.0);
        let (name, mut value) = (ui.tr(s), percent(v, l));
        if let Some(h) = heat {
            value = format!("{} · {value}", degrees(h, l));
        }
        let nid = id(("widget", i));
        let hot = r.inset_xy(-6.0, -2.0);
        match panel {
            Some(k) => {
                let touch = ui.button(nid, hot, &format!("{name} {value}"), Action::Panel(k));
                ui.wash(hot, 10.0, touch, t.text);
                ui.focus_ring(nid, hot, 10.0);
            }
            None => ui.label(nid, r, format!("{name} {value}")),
        }
        ui.d.glyph(g, Rect::new(r.x, r.y + 7.0, 18.0, 18.0), t.text);
        let c = Rect::new(r.x + 28.0, r.y, r.w - 28.0, 20.0);
        ui.d.text(name, BODY, c, Align::Left, t.text);
        ui.d.text(&value, BODY_MEDIUM, c, Align::Right, t.text);
        gauge(ui, Rect::new(c.x, r.y + 24.0, c.w, 5.0), v, load_color(t, v));
    }
}

/// Picture and name of a WMO weather code.
fn sky(code: u8, daylight: bool) -> (Glyph, S) {
    match code {
        0 | 1 if daylight => (Glyph::Sun, S::SkyClear),
        0 | 1 => (Glyph::Moon, S::SkyClear),
        2 => (Glyph::SunCloud, S::SkyPartly),
        3 => (Glyph::Cloud, S::SkyOvercast),
        45 | 48 => (Glyph::Fog, S::SkyFog),
        71..=77 | 85 | 86 => (Glyph::Snow, S::SkySnow),
        95.. => (Glyph::Storm, S::SkyStorm),
        _ => (Glyph::Rain, S::SkyRain),
    }
}

fn weather(ui: &mut Ui, a: Rect, m: &Model) {
    let t = ui.t;
    let Some(w) = &m.weather else {
        ui.d.glyph(Glyph::SunCloud, Rect::new(a.x + (a.w - 44.0) * 0.5, a.y + 18.0, 44.0, 44.0), t.text_dim);
        let s = ui.tr(if m.weather_failed { S::WeatherFailed } else { S::ChooseCity });
        let nid = id("choose-city");
        let r = Rect::new(a.x, a.y + 76.0, a.w, 32.0);
        let touch = ui.button(nid, r, s, Action::EditCity);
        ui.wash(r, 12.0, touch, t.text);
        ui.d.text(s, BODY, r, Align::Center, t.text);
        ui.focus_ring(nid, r, 12.0);
        return;
    };
    let (glyph, name) = sky(w.code, w.daylight);
    let name = ui.tr(name);
    ui.d.text(&w.city, STRONG, Rect::new(a.x, a.y, a.w - 60.0, 20.0), Align::Left, t.text);
    ui.d.text(&format!("{:.0}°", w.now), DEGREES, Rect::new(a.x - 2.0, a.y + 18.0, 140.0, 54.0), Align::Left, t.text);
    ui.d.glyph(glyph, Rect::new(a.right() - 48.0, a.y + 2.0, 44.0, 44.0), t.text);
    ui.d.text(name, BODY, Rect::new(a.x + 110.0, a.y + 50.0, a.w - 112.0, 20.0), Align::Right, t.text_dim);
    ui.label(id("widget-weather"), Rect::new(a.x, a.y, a.w, 72.0), format!("{} {:.0}° {name}", w.city, w.now));
    ui.d.hairline(Rect::new(a.x, a.y + 78.0, a.w, 0.0), t.hairline);
    let step = a.w / w.days.len().max(1) as f32;
    for (i, d) in w.days.iter().enumerate() {
        let c = Rect::new(a.x + i as f32 * step, a.y + 84.0, step, 58.0);
        let (g, name) = sky(d.code, true);
        ui.d.text(&capital(&d.day), CAPTION, Rect { h: 15.0, ..c }, Align::Center, t.text_dim);
        ui.d.glyph(g, Rect::new(c.x + (c.w - 21.0) * 0.5, c.y + 17.0, 21.0, 21.0), t.text);
        ui.d.text(&format!("{:.0}° {:.0}°", d.high, d.low), CAPTION, Rect::new(c.x, c.y + 42.0, c.w, 15.0), Align::Center, t.text);
        let label = format!("{} {} {:.0}° {:.0}°", d.day, name.get(ui.lang), d.high, d.low);
        ui.label(id(("day", i)), c, label);
    }
}
