//! Cards that live on the desktop, under every window. They come in two sizes that fit together: a square, and two of them.

use std::f32::consts::TAU;

use oedess_core::color::Color;
use oedess_core::config::Widget;
use oedess_core::geom::Rect;
use oedess_core::style::Optics;
use oedess_core::text::{Lang, S, bytes, gigabytes, rate};

use super::calendar::capital;
use super::panel::gauge;
use super::player;
use crate::gfx::GlassSpec;
use crate::gfx::atlas::{TextStyle, Weight};
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Model, PanelKind};
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, STRONG, Ui, id};

pub const UNIT: f32 = 170.0;
pub const GAP: f32 = 20.0;
const PAD: f32 = 16.0;
const RED: Color = Color::hex(0xff453a);
const ORANGE: Color = Color::hex(0xff9f0a);
const SUNNY: Color = Color::hex(0xffd23f);
const NIGHT: Color = Color::hex(0x16181d);

const TIME: TextStyle = TextStyle::new(54.0, Weight::Medium);
const DAY: TextStyle = TextStyle::new(74.0, Weight::Semibold);
const DEGREES: TextStyle = TextStyle::new(48.0, Weight::Regular);
const FIGURE: TextStyle = TextStyle::new(30.0, Weight::Medium);
const SHARE: TextStyle = TextStyle::new(19.0, Weight::Medium);
const TINY: TextStyle = TextStyle::new(9.5, Weight::Semibold);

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
        // They lie flat on the wallpaper. A panel that floats bends what is behind; so many lenses side by side only make smears.
        optics: Optics { bezel: t.panel.bezel * 0.6, refraction: t.panel.refraction * 0.45, dispersion: 0.0, ..t.panel },
        // Nothing but the wallpaper can be behind them.
        picture: 1.0,
        calm: 1.0,
        shadow: t.shadow * 0.8,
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
            dial(ui, (x, y), r.w * 0.5 - 15.0, m.clock.0 * 60 + m.clock.1, t.text.alpha(1.0));
            ui.label(id("widget-dial"), r, m.bar.time.clone());
        }
        Widget::World => world(ui, a, m),
        Widget::Calendar => month(ui, a, m),
        Widget::System => system(ui, a, m),
        Widget::Disks => disks(ui, a, m),
        Widget::Network => network(ui, r, m),
        Widget::Weather => weather(ui, r, radius, m),
        Widget::Sun => sun(ui, r, radius, m),
        Widget::Media => player::card(ui, r, radius, m),
        Widget::Memory => memory(ui, r, radius, m),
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
    let day = words(m).0;
    ui.d.text(&day, STRONG, Rect::new(a.x, a.y + 16.0, a.w, 20.0), Align::Center, RED.mix(t.text, 0.25));
    ui.d.text(&m.bar.time, TIME, Rect::new(a.x - 10.0, a.y + 34.0, a.w + 20.0, 64.0), Align::Center, t.text);
    let rest = m.calendar.long.split_once(' ').map_or("", |r| r.1);
    ui.d.text(rest, BODY_MEDIUM, Rect::new(a.x, a.y + 101.0, a.w, 20.0), Align::Center, t.text_dim);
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

/// Sixty marks and two hands: the numbers are in everybody's head.
fn dial(ui: &mut Ui, at: (f32, f32), radius: f32, minutes: u32, ink: Color) {
    let small = radius < 45.0;
    for i in (0..60).filter(|i| !small || i % 5 == 0) {
        let turn = i as f32 / 60.0;
        let (sin, cos) = (turn * TAU).sin_cos();
        let quarter = i % 15 == 0;
        if small {
            let (d, w) = (radius - 4.5, if quarter { 2.4 } else { 1.7 });
            let c = ink.fade(if quarter { 0.9 } else { 0.45 });
            ui.d.fill(Rect::new(at.0 + sin * d - w * 0.5, at.1 - cos * d - w * 0.5, w, w), w * 0.5, c);
        } else if i % 5 == 0 {
            hand(ui, at, turn, radius - if quarter { 13.0 } else { 9.0 }, radius - 2.0, 2.6, if quarter { ink } else { ink.fade(0.55) });
        } else {
            ui.d.fill(Rect::new(at.0 + sin * (radius - 2.0) - 0.8, at.1 - cos * (radius - 2.0) - 0.8, 1.6, 1.6), 0.8, ink.fade(0.35));
        }
    }
    let w = (radius * 0.07).clamp(2.6, 5.0);
    let (hour, minute) = (minutes as f32 / 720.0, (minutes % 60) as f32 / 60.0);
    // Thin where they are held, like those of a watch.
    for (turn, reach) in [(hour, 0.50), (minute, 0.76)] {
        hand(ui, at, turn, 0.0, radius * 0.18, w * 0.5, ink);
        hand(ui, at, turn, radius * 0.18, radius * reach, w, ink);
    }
    let d = w * 1.7;
    ui.d.fill(Rect::new(at.0 - d * 0.5, at.1 - d * 0.5, d, d), d * 0.5, ORANGE);
}

fn world(ui: &mut Ui, a: Rect, m: &Model) {
    let t = ui.t;
    let step = a.w / m.world.len().max(1) as f32;
    for (i, c) in m.world.iter().enumerate() {
        let x = a.x + i as f32 * step;
        // A white face where it is day, a black one where it is night.
        let (radius, day) = (35.0, (6 * 60..19 * 60).contains(&c.minutes));
        let at = (x + step * 0.5, a.y + 38.0);
        let face = if day { Color::WHITE.alpha(0.94) } else { NIGHT.alpha(0.72) };
        ui.d.fill(Rect::new(at.0 - radius, at.1 - radius, 2.0 * radius, 2.0 * radius), radius, face);
        dial(ui, at, radius, c.minutes, if day { NIGHT } else { Color::WHITE });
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
    let nid = id("widget-month");
    let touch = ui.button(nid, a.inset(-6.0), &c.long, Action::Panel(PanelKind::Calendar));
    ui.wash(a.inset(-6.0), 16.0, touch, t.text.fade(0.5));
    ui.d.text(&words(m).1, STRONG, Rect::new(a.x + 4.0, a.y - 4.0, a.w, 18.0), Align::Left, RED.mix(t.text, 0.12));
    let days: Vec<_> = c.today.page(c.first).collect();
    // A month takes four to six weeks: they share the height.
    let weeks = days.iter().rposition(|d| d.month == c.today.month).map_or(6, |i| i / 7 + 1);
    let (cw, top) = (a.w / 7.0, a.y + 32.0);
    let ch = (a.bottom() + 3.0 - top) / weeks as f32;
    for (i, d) in c.days.iter().enumerate() {
        let first: String = d.chars().take(1).flat_map(char::to_uppercase).collect();
        ui.d.text(&first, TINY, Rect::new(a.x + i as f32 * cw, a.y + 17.0, cw, 14.0), Align::Center, t.text_dim.fade(0.8));
    }
    let day = TextStyle::new(11.5, Weight::Medium);
    for (i, d) in days.iter().enumerate().filter(|(_, d)| d.month == c.today.month) {
        let r = Rect::new(a.x + (i % 7) as f32 * cw, top + (i / 7) as f32 * ch, cw, ch);
        if *d == c.today {
            let (x, y) = r.center();
            ui.d.fill(Rect::new(x - 9.5, y - 9.5, 19.0, 19.0), 9.5, RED);
        }
        let ink = if *d == c.today {
            Color::WHITE
        } else if d.weekday() >= 5 {
            t.text_dim.fade(0.8)
        } else {
            t.text
        };
        ui.d.text(&d.day.to_string(), day, r, Align::Center, ink);
    }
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
        (Glyph::Processor, ui.tr(S::ShortProcessor), m.stats.cpu.last(), "%", Some(PanelKind::Cpu)),
        (Glyph::Memory, "RAM", m.stats.mem.last(), "%", Some(PanelKind::Memory)),
    ];
    if let Some(c) = m.stats.card {
        rings.push((Glyph::Graphics, "GPU", c.load, "%", Some(PanelKind::Gpu)));
        rings.extend(m.stats.gpu_heat_shown().map(|h| (Glyph::Heat, "GPU °C", h / 100.0, "°", Some(PanelKind::Gpu))));
    }
    if rings.len() < 4 {
        rings.push((Glyph::Disk, ui.tr(S::Storage), disk, "%", None));
    }
    let step = a.w / rings.len() as f32;
    for (i, (glyph, name, v, unit, panel)) in rings.into_iter().enumerate() {
        let cell = Rect::new(a.x + i as f32 * step, a.y, step, a.h);
        let value = format!("{:.0}", v * 100.0);
        let label = format!("{name} {value}{unit}");
        let nid = id(("ring", i));
        if let Some(k) = panel {
            let touch = ui.button(nid, cell, &label, Action::Panel(k));
            ui.wash(cell.inset_xy(1.0, 0.0), 14.0, touch, t.text);
            ui.focus_ring(nid, cell.inset_xy(1.0, 0.0), 14.0);
        } else {
            ui.label(nid, cell, label);
        }
        let at = (cell.x + step * 0.5, a.y + 44.0);
        // The colour of the text as long as all is well.
        let worry = ((if unit == "°" { v - 0.1 } else { v } - 0.70) / 0.2).clamp(0.0, 1.0);
        ring(ui, at, 32.0, 5.0, v, t.text.alpha(0.95).mix(Color::hex(0xff6a4d), worry));
        ui.d.glyph(glyph, Rect::new(at.0 - 12.0, at.1 - 12.0, 24.0, 24.0), t.text);
        let w = ui.d.measure(&value, SHARE, 60.0);
        let uw = ui.d.measure(unit, CAPTION, 20.0);
        let x = at.0 - (w + uw + 1.0) * 0.5;
        ui.d.text(&value, SHARE, Rect::new(x, a.y + 87.0, w + 2.0, 24.0), Align::Left, t.text);
        ui.d.text(unit, CAPTION, Rect::new(x + w + 1.0, a.y + 90.0, uw + 2.0, 18.0), Align::Left, t.text_dim);
        ui.d.text(name, CAPTION, Rect::new(cell.x, a.y + 112.0, step, 16.0), Align::Center, t.text_dim);
    }
}

/// As full as the memory is. The surface is still until the pointer comes by.
fn memory(ui: &mut Ui, r: Rect, radius: f32, m: &Model) {
    let (t, l, s) = (ui.t, ui.lang, &m.stats);
    let v = s.mem.last().clamp(0.0, 1.0);
    let title = S::Memory.get(l);
    let of = if l == Lang::Fr { "sur" } else { "of" };
    let used = format!("{} {of} {}", bytes(s.mem_used, l), bytes(s.mem_total, l));
    let nid = id("widget-memory");
    let touch = ui.button(nid, r, &format!("{title} {:.0} %, {used}", v * 100.0), Action::Panel(PanelKind::Memory));
    let worry = ((v - 0.80) / 0.12).clamp(0.0, 1.0);
    let c = t.accent.mix(Color::hex(0xff5a3c), worry);
    // Never so full that it could not move, nor so empty that it could not be seen.
    let level = r.h * (1.0 - v.clamp(0.07, 0.94));
    let (swell, phase) = (2.0 + 5.0 * touch.hover, 0.30 + 0.75 * touch.hover);
    let inside = r.inset(1.0);
    let deep = c.mix(Color::BLACK, 0.35);
    ui.d.liquid(inside, radius - 1.0, (level - 3.0, swell * 0.8, 0.45 - phase), c.mix(Color::WHITE, 0.35).alpha(0.55), c.alpha(0.0));
    ui.d.liquid(inside, radius - 1.0, (level, swell, phase), c.alpha(0.92), deep.alpha(0.92));
    let a = r.inset(PAD);
    // On the glass, or already on the liquid.
    let ink = |y: f32, on_glass: Color| if y > r.y + level { Color::WHITE } else { on_glass };
    ui.d.text(title, STRONG, Rect::new(a.x, a.y - 3.0, a.w, 20.0), Align::Left, ink(a.y + 7.0, t.text));
    let value = format!("{:.0}", v * 100.0);
    let w = ui.d.text(&value, DEGREES, Rect::new(a.x - 2.0, a.y + 13.0, a.w, 56.0), Align::Left, ink(a.y + 41.0, t.text));
    ui.d.text(
        "%",
        TextStyle::new(24.0, Weight::Regular),
        Rect::new(a.x + w, a.y + 24.0, 40.0, 40.0),
        Align::Left,
        ink(a.y + 41.0, t.text_dim),
    );
    // The surface never crosses this line: with next to nothing in the vessel, it is written above.
    let y = if r.y + level > a.bottom() - 24.0 { r.y + level - 28.0 } else { a.bottom() - 15.0 };
    ui.d.text(&used, BODY_MEDIUM, Rect::new(a.x, y, a.w, 18.0), Align::Left, ink(y + 9.0, t.text));
    ui.focus_ring(nid, r, radius);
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
        ui.d.glyph(Glyph::Disk, Rect::new(r.x, r.y + 1.0, 16.0, 16.0), t.text_dim);
        ui.d.text(&name, BODY_MEDIUM, Rect::new(r.x + 23.0, r.y, r.w * 0.5, 18.0), Align::Left, t.text);
        ui.d.text(&free, BODY, Rect { h: 18.0, ..r }, Align::Right, t.text_dim);
        let worry = ((used - 0.85) / 0.1).clamp(0.0, 1.0);
        gauge(ui, Rect::new(r.x, r.y + 23.0, r.w, 6.0), used, t.text.alpha(0.92).mix(Color::hex(0xff6a4d), worry));
    }
}

/// A curve through these heights, 0..=1, and the light that falls from it. As wide as the card: the past fades out on the left.
fn curve(ui: &mut Ui, g: Rect, heights: &[f32], c: Color) {
    let last = heights.len().saturating_sub(1).max(1) as f32;
    let at = |i: isize| heights.get(i.clamp(0, last as isize) as usize).copied().unwrap_or(0.0);
    let height = |x: f32| {
        let k = (x / g.w * last).max(0.0);
        let (i, f) = (k as isize, k.fract());
        // Smooth, and never past the points themselves.
        let f = f * f * (3.0 - 2.0 * f);
        2.0 + (g.h - 2.0) * (at(i) + (at(i + 1) - at(i)) * f)
    };
    for x in 0..g.w as u32 {
        let (h, before) = (height(x as f32), height(x as f32 - 1.0));
        let age = (x as f32 / g.w * 3.0).min(1.0);
        let column = Rect::new(g.x + x as f32, g.bottom() - h, 1.0, h);
        ui.d.gradient(column, 0.0, c.fade(0.42 * age), c.fade(0.0));
        // On a slope, down to where the last column stopped.
        ui.d.fill(Rect { y: column.y.min(g.bottom() - before), h: (h - before).abs().max(1.8), ..column }, 0.0, c.fade(age));
    }
}

fn network(ui: &mut Ui, r: Rect, m: &Model) {
    let (t, l) = (ui.t, ui.lang);
    let a = r.inset(PAD);
    let nid = id("widget-network");
    let touch = ui.button(nid, a.inset(-6.0), S::Download.get(l), Action::Panel(PanelKind::Network));
    ui.wash(a.inset(-6.0), 16.0, touch, t.text.fade(0.5));
    let down = rate(m.flow.down as f64, l);
    let (figure, unit) = down.split_once(' ').unwrap_or((&down, ""));
    ui.d.glyph(Glyph::Down, Rect::new(a.x - 1.0, a.y - 1.0, 15.0, 15.0), t.text_dim);
    ui.d.text(S::Download.get(l), CAPTION, Rect::new(a.x + 17.0, a.y - 3.0, a.w - 17.0, 18.0), Align::Left, t.text_dim);
    let w = ui.d.text(figure, FIGURE, Rect::new(a.x - 1.0, a.y + 14.0, 100.0, 38.0), Align::Left, t.text);
    ui.d.text(unit, BODY, Rect::new(a.x + w + 4.0, a.y + 21.0, 50.0, 30.0), Align::Left, t.text_dim);
    ui.label(id(("traffic", 0)), Rect::new(a.x, a.y, a.w, 50.0), format!("{} {down}", S::Download.get(l)));
    let up = rate(m.flow.up as f64, l);
    ui.d.glyph(Glyph::Up, Rect::new(a.x - 1.0, a.y + 54.0, 15.0, 15.0), t.text_dim);
    ui.d.text(&up, BODY_MEDIUM, Rect::new(a.x + 17.0, a.y + 52.0, a.w - 17.0, 18.0), Align::Left, t.text);
    ui.label(id(("traffic", 1)), Rect::new(a.x, a.y + 52.0, a.w, 18.0), format!("{} {up}", S::Upload.get(l)));
    // Against its own summit, but a trickle must not look like a flood.
    let top = m.flow.past.iter().fold(200e3, f32::max);
    let heights: Vec<f32> = m.flow.past.iter().map(|v| (v / top).sqrt()).collect();
    curve(ui, Rect::new(a.x, a.y + 80.0, a.w, a.h - 80.0), &heights, t.text);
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
        (true, 0..=2) => (0x2a7fdc, 0x86c0f2),
        (true, _) => (0x4a657f, 0x8a9fb2),
        (false, 0..=2) => (0x0a1636, 0x2c4380),
        (false, _) => (0x1a242f, 0x3f5060),
    };
    ui.d.gradient(r.inset(1.0), radius - 1.0, Color::hex(top).alpha(0.74), Color::hex(bottom).alpha(0.52));
    let (ink, dim) = (Color::WHITE, Color::WHITE.alpha(0.76));
    let a = r.inset(PAD);
    let (glyph, name) = sky(w.code, w.daylight);
    let name = name.get(l);
    let at = (a.right() - 16.0, a.y + 14.0);
    if glyph == Glyph::Sun {
        glow(ui, at, 30.0, SUNNY);
    }
    ui.d.glyph(glyph, Rect::new(at.0 - 18.0, at.1 - 18.0, 36.0, 36.0), colour(glyph));
    ui.d.text(&w.city, STRONG, Rect::new(a.x, a.y - 4.0, a.w * 0.6, 20.0), Align::Left, ink);
    ui.d.text(&format!("{:.0}°", w.now), DEGREES, Rect::new(a.x - 2.0, a.y + 11.0, 130.0, 56.0), Align::Left, ink);
    ui.d.text(name, BODY_MEDIUM, Rect::new(a.x + 120.0, a.y + 33.0, a.w - 120.0, 18.0), Align::Right, ink);
    let ends = format!("{} {:.0}°  {} {:.0}°", S::Highest.get(l), w.high, S::Lowest.get(l), w.low);
    ui.d.text(&ends, BODY, Rect::new(a.x + 120.0, a.y + 50.0, a.w - 120.0, 18.0), Align::Right, dim);
    ui.label(id("widget-weather"), Rect::new(a.x, a.y, a.w, 60.0), format!("{} {:.0}° {name}, {ends}", w.city, w.now));
    ui.d.hairline(Rect::new(a.x, a.y + 75.0, a.w, 0.0), Color::WHITE.alpha(0.18));
    let step = a.w / w.hours.len().max(1) as f32;
    for (i, h) in w.hours.iter().enumerate() {
        let c = Rect::new(a.x + i as f32 * step, a.y + 82.0, step, 60.0);
        let (g, sky) = sky(h.code, h.daylight);
        ui.d.text(&format!("{:02}", h.hour), CAPTION, Rect { h: 15.0, ..c }, Align::Center, dim);
        ui.d.glyph(g, Rect::new(c.x + (c.w - 21.0) * 0.5, c.y + 16.0, 21.0, 21.0), colour(g));
        ui.d.text(&format!("{:.0}°", h.heat), BODY_MEDIUM, Rect::new(c.x, c.y + 39.0, c.w, 18.0), Align::Center, ink);
        ui.label(id(("hour", i)), c, format!("{} h {} {:.0}°", h.hour, sky.get(l), h.heat));
    }
}

/// Only the sun has one.
fn colour(g: Glyph) -> Color {
    if g == Glyph::Sun { SUNNY } else { Color::WHITE }
}

/// The light around something bright.
fn glow(ui: &mut Ui, (x, y): (f32, f32), radius: f32, c: Color) {
    for i in 1..=6 {
        let r = radius * i as f32 / 6.0;
        ui.d.fill(Rect::new(x - r, y - r, 2.0 * r, 2.0 * r), r, c.alpha(0.055));
    }
}

/// `08:59`
fn hour(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60)
}

fn sun(ui: &mut Ui, r: Rect, radius: f32, m: &Model) {
    let l = ui.lang;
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
    let warm = SUNNY.mix(ORANGE, 0.45);
    // The sky keeps some of the light: more by day than by night.
    let up = now >= rise && now < set;
    let (sky, ground) = if up { (0x3d7fd0, 0xf0a35a) } else { (0x0b1230, 0x3b3466) };
    ui.d.gradient(r.inset(1.0), radius - 1.0, Color::hex(sky).alpha(0.60), Color::hex(ground).alpha(0.42));
    let (ink, dim) = (Color::WHITE, Color::WHITE.alpha(0.76));
    ui.d.text(first.get(l), CAPTION, Rect::new(a.x, a.y - 3.0, a.w, 17.0), Align::Left, dim);
    ui.d.text(&hour(at), FIGURE, Rect::new(a.x - 1.0, a.y + 10.0, a.w, 38.0), Align::Left, ink);
    let then = format!("{} {}", then.get(l), hour(last));
    ui.d.text(&then, CAPTION, Rect::new(a.x, a.bottom() - 12.0, a.w, 15.0), Align::Left, dim);
    ui.label(id("widget-sun"), r, format!("{} {}, {then}", first.get(l), hour(at)));

    // The height of the sun through the day; it crosses the horizon when it rises and when it sets.
    let noon = (rise + set) as f32 * 0.5;
    let height = |min: f32| ((min - noon) / 1440.0 * TAU).cos();
    let (middle, tall) = (a.y + 86.0, 21.0);
    let horizon = middle - height(rise as f32) * tall;
    let y = |min: f32| middle - height(min) * tall;
    ui.d.hairline(Rect::new(r.x + 1.0, horizon, r.w - 2.0, 0.0), Color::WHITE.alpha(0.34));
    let n = 150;
    for i in 0..=n {
        let k = i as f32 / n as f32;
        let min = k * 1440.0;
        let up = min >= rise as f32 && min <= set as f32;
        let (x, d) = (r.x + 3.0 + k * (r.w - 6.0), if up { 2.6 } else { 1.8 });
        // What is left of the day is still pale.
        let c = match up {
            true if min <= now as f32 => warm,
            true => Color::WHITE.alpha(0.85),
            false => Color::WHITE.alpha(0.30),
        };
        ui.d.fill(Rect::new(x - d * 0.5, y(min) - d * 0.5, d, d), d * 0.5, c);
    }
    let (x, y) = (r.x + 3.0 + now as f32 / 1440.0 * (r.w - 6.0), y(now as f32));
    let c = if up { SUNNY } else { Color::WHITE.alpha(0.55) };
    if up {
        glow(ui, (x, y), 17.0, SUNNY);
    }
    ui.d.fill(Rect::new(x - 5.5, y - 5.5, 11.0, 11.0), 5.5, c);
}
