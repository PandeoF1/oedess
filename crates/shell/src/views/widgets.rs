//! Cards that live on the desktop, under every window. They come in two sizes that fit together: a square, and two of them.

use std::f32::consts::TAU;

use oedess_core::color::Color;
use oedess_core::config::Widget;
use oedess_core::geom::Rect;
use oedess_core::text::{S, gigabytes, rate};

use super::calendar::capital;
use super::panel::{gauge, load_color};
use super::player;
use crate::gfx::GlassSpec;
use crate::gfx::atlas::{TextStyle, Weight};
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Model, PanelKind, SAMPLES};
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, CAPTION_BOLD, STRONG, Ui, id};

pub const UNIT: f32 = 170.0;
pub const GAP: f32 = 20.0;
const PAD: f32 = 16.0;
const RED: Color = Color::hex(0xff453a);
const ORANGE: Color = Color::hex(0xff9f0a);

const TIME: TextStyle = TextStyle::new(46.0, Weight::Semibold);
const DAY: TextStyle = TextStyle::new(74.0, Weight::Semibold);
const DEGREES: TextStyle = TextStyle::new(40.0, Weight::Regular);
const FIGURE: TextStyle = TextStyle::new(24.0, Weight::Semibold);
const SHARE: TextStyle = TextStyle::new(18.0, Weight::Semibold);
const TINY: TextStyle = TextStyle::new(9.0, Weight::Semibold);

pub fn size(w: Widget) -> (f32, f32) {
    let wide = matches!(w, Widget::Weather | Widget::World | Widget::Media | Widget::System | Widget::Disks);
    (if wide { 2.0 * UNIT + GAP } else { UNIT }, UNIT)
}

pub fn draw(ui: &mut Ui, r: Rect, w: Widget, m: &Model) {
    let t = ui.t;
    // The date is written on the wallpaper itself.
    if w == Widget::Date {
        return date(ui, r, m);
    }
    let radius = t.panel_radius * 1.35;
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
        Widget::Dial => {
            let (x, y) = r.center();
            dial(ui, (x, y), r.w * 0.5 - 14.0, m.clock.0 * 60 + m.clock.1);
            ui.label(id("widget-dial"), r, m.bar.time.clone());
        }
        Widget::World => world(ui, a, m),
        Widget::Calendar => month(ui, a, m),
        Widget::System => system(ui, a, m),
        Widget::Disks => disks(ui, a, m),
        Widget::Network => network(ui, a, m),
        Widget::Weather => weather(ui, r, radius, m),
        Widget::Sun => sun(ui, r, m),
        Widget::Media => player::card(ui, a, m),
        Widget::Date => {}
    }
}

/// White text on a wallpaper of any colour: a shadow all around keeps it readable.
pub fn on_wallpaper(ui: &mut Ui, s: &str, style: TextStyle, r: Rect, c: Color) {
    for (dx, dy, a) in [(0.0, 1.0, 0.75), (1.0, 0.0, 0.30), (-1.0, 0.0, 0.30), (0.0, 2.0, 0.25)] {
        ui.d.text(s, style, r.translate(dx, dy), Align::Center, Color::BLACK.alpha(a));
    }
    ui.d.text(s, style, r, Align::Center, c);
}

/// First and last words of the date: the day of the week and the month.
fn words(m: &Model) -> (String, String) {
    let long = &m.calendar.long;
    let mut w = long.split_whitespace();
    let first = w.next().unwrap_or_default().trim_end_matches(',');
    (capital(first), capital(w.next_back().unwrap_or_default()))
}

fn date(ui: &mut Ui, r: Rect, m: &Model) {
    let (day, month) = words(m);
    on_wallpaper(ui, &day.to_uppercase(), STRONG, Rect::new(r.x, r.y + 20.0, r.w, 20.0), Color::WHITE.alpha(0.85));
    on_wallpaper(ui, &m.calendar.today.day.to_string(), DAY, Rect::new(r.x, r.y + 38.0, r.w, 84.0), Color::WHITE);
    on_wallpaper(ui, &month, TextStyle::new(16.0, Weight::Medium), Rect::new(r.x, r.y + 124.0, r.w, 22.0), Color::WHITE.alpha(0.85));
    ui.label(id("widget-date"), r, m.calendar.long.clone());
}

fn clock(ui: &mut Ui, a: Rect, m: &Model) {
    let t = ui.t;
    ui.d.text(&m.bar.time, TIME, Rect::new(a.x - 8.0, a.y + 14.0, a.w + 16.0, 58.0), Align::Center, t.text);
    let day = words(m).0;
    ui.d.text(&day, STRONG, Rect::new(a.x, a.y + 86.0, a.w, 18.0), Align::Center, t.text_dim);
    let rest = m.calendar.long.split_once(' ').map_or("", |r| r.1);
    ui.d.text(rest, BODY, Rect::new(a.x, a.y + 104.0, a.w, 18.0), Align::Center, t.text_dim);
    ui.label(id("widget-clock"), a, format!("{} {}", m.bar.time, m.calendar.long));
}

/// A line drawn as a string of dots, close enough to look like one. `turn`: 0 is up, 1 a full turn clockwise.
fn hand(ui: &mut Ui, (cx, cy): (f32, f32), turn: f32, from: f32, to: f32, w: f32, c: Color) {
    let (sin, cos) = (turn * TAU).sin_cos();
    let n = ((to - from) * 1.6) as u32 + 1;
    for i in 0..=n {
        let d = from + (to - from) * i as f32 / n as f32;
        ui.d.fill(Rect::new(cx + sin * d - w * 0.5, cy - cos * d - w * 0.5, w, w), w * 0.5, c);
    }
}

fn dial(ui: &mut Ui, at: (f32, f32), radius: f32, minutes: u32) {
    let t = ui.t;
    let face = Rect::new(at.0 - radius, at.1 - radius, 2.0 * radius, 2.0 * radius);
    ui.d.fill(face, radius, t.track.fade(0.8));
    let style = TextStyle::new((radius * 0.2).clamp(8.0, 15.0), Weight::Semibold);
    for h in 1..=12 {
        let (sin, cos) = (h as f32 / 12.0 * TAU).sin_cos();
        let d = radius * 0.80;
        let cell = Rect::new(at.0 + sin * d - 12.0, at.1 - cos * d - 9.0, 24.0, 18.0);
        ui.d.text(&h.to_string(), style, cell, Align::Center, t.text);
    }
    let ink = t.text.alpha(1.0);
    let w = (radius * 0.055).max(2.0);
    hand(ui, at, minutes as f32 / 720.0, 0.0, radius * 0.46, w * 1.3, ink);
    hand(ui, at, (minutes % 60) as f32 / 60.0, 0.0, radius * 0.68, w, ink);
    let d = w * 2.2;
    ui.d.fill(Rect::new(at.0 - d * 0.5, at.1 - d * 0.5, d, d), d * 0.5, ORANGE);
}

fn world(ui: &mut Ui, a: Rect, m: &Model) {
    let t = ui.t;
    let step = a.w / m.world.len().max(1) as f32;
    for (i, c) in m.world.iter().enumerate() {
        let x = a.x + i as f32 * step;
        dial(ui, (x + step * 0.5, a.y + 40.0), 35.0, c.minutes);
        let line = |y: f32| Rect::new(x - 2.0, a.y + y, step + 4.0, 16.0);
        ui.d.text(c.name, BODY_MEDIUM, line(84.0), Align::Center, t.text);
        let day = match c.day {
            ..0 => S::Yesterday,
            0 => S::Today,
            _ => S::Tomorrow,
        };
        let day = ui.tr(day);
        ui.d.text(day, CAPTION, line(103.0), Align::Center, t.text_dim);
        // Some places are half an hour off.
        let hours = c.ahead as f32 / 60.0;
        let ahead = if hours.fract() == 0.0 { format!("{hours:+.0} h") } else { format!("{hours:+.1} h") };
        ui.d.text(&ahead, CAPTION, line(118.0), Align::Center, t.text_dim);
        let label = format!("{} {:02}:{:02}, {day}", c.name, c.minutes / 60, c.minutes % 60);
        ui.label(id(("world", i)), Rect::new(x, a.y, step, a.h), label);
    }
}

fn month(ui: &mut Ui, a: Rect, m: &Model) {
    let (c, t) = (&m.calendar, ui.t);
    ui.d.text(&words(m).1.to_uppercase(), CAPTION_BOLD, Rect::new(a.x + 3.0, a.y - 3.0, a.w, 16.0), Align::Left, RED);
    let (cw, ch) = (a.w / 7.0, 17.6);
    let cell = |i: usize, row: usize| Rect::new(a.x + i as f32 * cw, a.y + 15.0 + row as f32 * ch, cw, ch);
    for (i, d) in c.days.iter().enumerate() {
        let first: String = d.chars().take(1).flat_map(char::to_uppercase).collect();
        ui.d.text(&first, TINY, cell(i, 0), Align::Center, t.text_dim);
    }
    let day = TextStyle::new(11.0, Weight::Semibold);
    for (i, d) in c.today.page(c.first).enumerate().filter(|(_, d)| d.month == c.today.month) {
        let r = cell(i % 7, 1 + i / 7);
        if d == c.today {
            let (x, y) = r.center();
            ui.d.fill(Rect::new(x - 9.0, y - 9.0, 18.0, 18.0), 9.0, RED);
        }
        let ink = if d == c.today {
            Color::WHITE
        } else if d.weekday() >= 5 {
            t.text_dim
        } else {
            t.text
        };
        ui.d.text(&d.day.to_string(), day, r, Align::Center, ink);
    }
    let nid = id("widget-month");
    let touch = ui.button(nid, a.inset(-6.0), &c.long, Action::Panel(PanelKind::Calendar));
    ui.wash(a.inset(-6.0), 16.0, touch, t.text.fade(0.5));
}

/// A share, all around.
fn ring(ui: &mut Ui, at: (f32, f32), radius: f32, w: f32, v: f32, c: Color) {
    let r = Rect::new(at.0 - radius, at.1 - radius, 2.0 * radius, 2.0 * radius);
    ui.d.stroke(r, radius, w, ui.t.track);
    let v = v.clamp(0.0, 1.0);
    let middle = radius - w * 0.5;
    let n = (v * middle * TAU / 1.1) as u32;
    for i in 0..=n {
        let (sin, cos) = (v * i as f32 / n.max(1) as f32 * TAU).sin_cos();
        ui.d.fill(Rect::new(at.0 + sin * middle - w * 0.5, at.1 - cos * middle - w * 0.5, w, w), w * 0.5, c);
    }
}

fn system(ui: &mut Ui, a: Rect, m: &Model) {
    let t = ui.t;
    let (free, total) = m.about.disk;
    let disk = if total > 0 { 1.0 - free as f32 / total as f32 } else { 0.0 };
    let mut rings = vec![
        (ui.tr(S::ShortProcessor), m.stats.cpu.last(), "%", Some(PanelKind::Cpu)),
        ("RAM", m.stats.mem.last(), "%", Some(PanelKind::Memory)),
    ];
    if let Some(c) = m.stats.card {
        rings.push(("GPU", c.load, "%", Some(PanelKind::Gpu)));
        rings.extend(c.heat.map(|h| ("GPU °C", h / 100.0, "°", Some(PanelKind::Gpu))));
    }
    if rings.len() < 4 {
        rings.push((ui.tr(S::Storage), disk, "%", None));
    }
    let step = a.w / rings.len() as f32;
    for (i, (name, v, unit, panel)) in rings.into_iter().enumerate() {
        let cell = Rect::new(a.x + i as f32 * step, a.y, step, a.h);
        let value = format!("{:.0}", v * 100.0);
        let label = format!("{name} {value}{unit}");
        let nid = id(("ring", i));
        if let Some(k) = panel {
            let touch = ui.button(nid, cell, &label, Action::Panel(k));
            ui.wash(cell.inset_xy(1.0, 4.0), 14.0, touch, t.text);
            ui.focus_ring(nid, cell.inset_xy(1.0, 4.0), 14.0);
        } else {
            ui.label(nid, cell, label);
        }
        let at = (cell.x + step * 0.5, a.y + 54.0);
        ring(ui, at, 34.0, 6.0, v, load_color(t, if unit == "°" { v - 0.1 } else { v }));
        let w = ui.d.measure(&value, SHARE, 60.0);
        let uw = ui.d.measure(unit, CAPTION, 20.0);
        let x = at.0 - (w + uw + 1.0) * 0.5;
        ui.d.text(&value, SHARE, Rect::new(x, at.1 - 13.0, w + 2.0, 26.0), Align::Left, t.text);
        ui.d.text(unit, CAPTION, Rect::new(x + w + 1.0, at.1 - 9.0, uw + 2.0, 16.0), Align::Left, t.text_dim);
        ui.d.text(name, BODY_MEDIUM, Rect::new(cell.x, a.y + 98.0, step, 18.0), Align::Center, t.text_dim);
    }
}

fn disks(ui: &mut Ui, a: Rect, m: &Model) {
    let (t, l) = (ui.t, ui.lang);
    let shown = m.drives.len().min(4);
    let step = a.h / shown.max(2) as f32;
    let top = a.y + (a.h - step * shown as f32) * 0.5;
    for (i, d) in m.drives.iter().take(shown).enumerate() {
        let r = Rect::new(a.x + 4.0, top + i as f32 * step + (step - 30.0) * 0.5, a.w - 8.0, 30.0);
        let used = 1.0 - d.free as f32 / d.total.max(1) as f32;
        let name = format!("{} {}", S::Disk.get(l), d.name);
        let free = format!("{} {}", gigabytes(d.free, l), S::Free.get(l));
        let nid = id(("disk", i));
        let touch = ui.button(nid, r.inset_xy(-8.0, -2.0), &format!("{name} {free}"), Action::Open(format!("{}\\", d.name)));
        ui.wash(r.inset_xy(-8.0, -2.0), 9.0, touch, t.text);
        ui.d.glyph(Glyph::Disk, Rect::new(r.x, r.y + 1.0, 16.0, 16.0), t.text);
        ui.d.text(&name, STRONG, Rect::new(r.x + 23.0, r.y, r.w * 0.5, 18.0), Align::Left, t.text);
        ui.d.text(&free, BODY, Rect { h: 18.0, ..r }, Align::Right, t.text_dim);
        gauge(ui, Rect::new(r.x, r.y + 22.0, r.w, 6.0), used, load_color(t, used - 0.12));
    }
}

fn network(ui: &mut Ui, a: Rect, m: &Model) {
    let (t, l) = (ui.t, ui.lang);
    for (i, (g, v, s)) in [(Glyph::Down, m.flow.down, S::Download), (Glyph::Up, m.flow.up, S::Upload)].into_iter().enumerate() {
        let r = Rect::new(a.x, a.y + i as f32 * 36.0, a.w, 32.0);
        let text = rate(v as f64, l);
        let (figure, unit) = text.split_once(' ').unwrap_or((&text, ""));
        ui.d.glyph(g, Rect::new(r.x, r.y + 7.0, 18.0, 18.0), t.accent);
        let w = ui.d.text(figure, FIGURE, Rect::new(r.x + 26.0, r.y, 80.0, r.h), Align::Left, t.text);
        ui.d.text(unit, CAPTION_BOLD, Rect::new(r.x + 30.0 + w, r.y + 3.0, 40.0, r.h), Align::Left, t.text_dim);
        ui.label(id(("traffic", i)), r, format!("{} {text}", s.get(l)));
    }
    let g = Rect::new(a.x, a.y + 82.0, a.w, a.h - 82.0);
    // Against its own summit, but a trickle must not look like a flood.
    let top = m.flow.past.iter().fold(200e3, f32::max);
    let step = g.w / SAMPLES as f32;
    for (i, v) in m.flow.past.iter().enumerate() {
        let w = (step - 1.2).max(1.2);
        let h = (g.h * (v / top).sqrt()).max(w);
        let c = t.accent.fade(0.35 + 0.65 * i as f32 / SAMPLES as f32);
        ui.d.fill(Rect::new(g.x + i as f32 * step, g.bottom() - h, w, h), w * 0.5, c);
    }
}

/// Picture and name of a WMO weather code.
fn sky(code: u8, daylight: bool) -> (Glyph, S) {
    match code {
        0 | 1 if daylight => (Glyph::Sun, S::SkyClear),
        0 | 1 => (Glyph::Moon, S::SkyClear),
        2 if daylight => (Glyph::SunCloud, S::SkyPartly),
        2 => (Glyph::Cloud, S::SkyPartly),
        3 => (Glyph::Cloud, S::SkyOvercast),
        45 | 48 => (Glyph::Fog, S::SkyFog),
        71..=77 | 85 | 86 => (Glyph::Snow, S::SkySnow),
        95.. => (Glyph::Storm, S::SkyStorm),
        _ => (Glyph::Rain, S::SkyRain),
    }
}

/// Neither card can say anything before a city has been chosen.
fn ask_city(ui: &mut Ui, r: Rect, key: &str, m: &Model) {
    let t = ui.t;
    let s = ui.tr(if m.weather_failed { S::WeatherFailed } else { S::ChooseCity });
    let nid = id(key);
    let touch = ui.button(nid, r.inset(8.0), s, Action::EditCity);
    ui.wash(r.inset(8.0), 18.0, touch, t.text);
    let (x, y) = r.center();
    ui.d.glyph(Glyph::SunCloud, Rect::new(x - 24.0, y - 44.0, 48.0, 48.0), t.text_dim);
    ui.d.text(s, BODY_MEDIUM, Rect::new(r.x + 8.0, y + 16.0, r.w - 16.0, 20.0), Align::Center, t.text);
    ui.focus_ring(nid, r.inset(8.0), 18.0);
}

fn weather(ui: &mut Ui, r: Rect, radius: f32, m: &Model) {
    let l = ui.lang;
    let Some(w) = &m.weather else { return ask_city(ui, r, "choose-city", m) };
    // The colour of the sky, over the glass.
    let (top, bottom) = match (w.daylight, w.code) {
        (true, 0..=2) => (0x2f7fd6, 0x7db8ee),
        (true, _) => (0x4d6a85, 0x8099ae),
        (false, 0..=2) => (0x0d1b3f, 0x2a3f75),
        (false, _) => (0x1d2833, 0x3b4c5a),
    };
    ui.d.gradient(r.inset(1.0), radius - 1.0, Color::hex(top).alpha(0.62), Color::hex(bottom).alpha(0.42));
    let (ink, dim) = (Color::WHITE, Color::WHITE.alpha(0.78));
    let a = r.inset(PAD);
    let (glyph, name) = sky(w.code, w.daylight);
    let name = name.get(l);
    ui.d.text(&w.city, STRONG, Rect::new(a.x, a.y - 4.0, a.w * 0.6, 20.0), Align::Left, ink);
    ui.d.text(&format!("{:.0}°", w.now), DEGREES, Rect::new(a.x - 1.0, a.y + 13.0, 130.0, 48.0), Align::Left, ink);
    ui.d.glyph(glyph, Rect::new(a.right() - 23.0, a.y - 4.0, 23.0, 23.0), ink);
    ui.d.text(name, BODY_MEDIUM, Rect::new(a.x + 120.0, a.y + 21.0, a.w - 120.0, 18.0), Align::Right, ink);
    let ends = format!("{} {:.0}°  {} {:.0}°", S::Highest.get(l), w.high, S::Lowest.get(l), w.low);
    ui.d.text(&ends, BODY, Rect::new(a.x + 120.0, a.y + 39.0, a.w - 120.0, 18.0), Align::Right, dim);
    ui.label(id("widget-weather"), Rect::new(a.x, a.y, a.w, 60.0), format!("{} {:.0}° {name}, {ends}", w.city, w.now));
    let step = a.w / w.hours.len().max(1) as f32;
    for (i, h) in w.hours.iter().enumerate() {
        let c = Rect::new(a.x + i as f32 * step, a.y + 72.0, step, 66.0);
        let (g, sky) = sky(h.code, h.daylight);
        ui.d.text(&format!("{:02}", h.hour), CAPTION_BOLD, Rect { h: 15.0, ..c }, Align::Center, dim);
        ui.d.glyph(g, Rect::new(c.x + (c.w - 22.0) * 0.5, c.y + 19.0, 22.0, 22.0), ink);
        ui.d.text(&format!("{:.0}°", h.heat), BODY_MEDIUM, Rect::new(c.x, c.y + 46.0, c.w, 18.0), Align::Center, ink);
        ui.label(id(("hour", i)), c, format!("{} h {} {:.0}°", h.hour, sky.get(l), h.heat));
    }
}

/// `08:59`
fn hour(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60)
}

fn sun(ui: &mut Ui, r: Rect, m: &Model) {
    let (t, l) = (ui.t, ui.lang);
    let Some(w) = m.weather.as_ref().filter(|w| !w.sun.is_empty()) else { return ask_city(ui, r, "choose-city-sun", m) };
    let a = r.inset(PAD);
    let now = (m.utc as i32 + w.offset / 60).rem_euclid(1440) as u32;
    let (rise, set) = w.sun[0];
    let next = w.sun.get(1).map_or(rise, |s| s.0);
    let (first, at, then, last) = if now < rise {
        (S::Sunrise, rise, S::Sunset, set)
    } else if now < set {
        (S::Sunset, set, S::Sunrise, next)
    } else {
        (S::Sunrise, next, S::Sunset, set)
    };
    ui.d.glyph(Glyph::Sun, Rect::new(a.x - 1.0, a.y - 2.0, 15.0, 15.0), t.text);
    ui.d.text(&first.get(l).to_uppercase(), CAPTION_BOLD, Rect::new(a.x + 18.0, a.y - 3.0, a.w - 18.0, 17.0), Align::Left, t.text);
    let big = TextStyle::new(28.0, Weight::Medium);
    ui.d.text(&hour(at), big, Rect::new(a.x - 1.0, a.y + 14.0, a.w, 36.0), Align::Left, t.text);
    let then = format!("{} {}", then.get(l), hour(last));
    ui.d.text(&then, CAPTION_BOLD, Rect::new(a.x, a.bottom() - 12.0, a.w, 15.0), Align::Left, t.text_dim);
    ui.label(id("widget-sun"), r, format!("{} {}, {then}", first.get(l), hour(at)));

    // The height of the sun through the day; it crosses the horizon when it rises and when it sets.
    let noon = (rise + set) as f32 * 0.5;
    let height = |min: f32| ((min - noon) / 1440.0 * TAU).cos();
    let (middle, tall) = (a.y + 86.0, 21.0);
    let horizon = middle - height(rise as f32) * tall;
    let y = |min: f32| middle - height(min) * tall;
    ui.d.hairline(Rect::new(r.x + 1.0, horizon, r.w - 2.0, 0.0), t.text_dim.fade(0.7));
    let n = 150;
    for i in 0..=n {
        let k = i as f32 / n as f32;
        let min = k * 1440.0;
        let up = min >= rise as f32 && min <= set as f32;
        let (x, d) = (r.x + 3.0 + k * (r.w - 6.0), if up { 2.4 } else { 1.8 });
        let c = if up { t.text } else { t.text_dim.fade(0.6) };
        ui.d.fill(Rect::new(x - d * 0.5, y(min) - d * 0.5, d, d), d * 0.5, c);
    }
    let (x, y) = (r.x + 3.0 + now as f32 / 1440.0 * (r.w - 6.0), y(now as f32));
    ui.d.fill(Rect::new(x - 9.0, y - 9.0, 18.0, 18.0), 9.0, t.text.alpha(0.22));
    ui.d.fill(Rect::new(x - 5.5, y - 5.5, 11.0, 11.0), 5.5, t.text.alpha(1.0));
}
