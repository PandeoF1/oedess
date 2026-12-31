//! What is playing: its cover, where it is, and the usual three buttons.

use oedess_core::color::Color;
use oedess_core::config::Island;
use oedess_core::geom::Rect;
use oedess_core::style::Optics;
use oedess_core::text::S;
use oedess_core::timer;

use super::Reveal;
use super::bar::{count_width, counting};
use super::panel::gauge;
use crate::gfx::GlassSpec;
use crate::gfx::atlas::{TextStyle, Weight};
use crate::gfx::draw::{Align, IconDraw};
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Isle, MediaOp, Model, Playing, Swap, Tick, Ticking};
use crate::sys::suite;
use crate::ui::{BODY, CAPTION, Node, OnSlide, Range, Role, STRONG, Ui, id};

/// The room it takes in its panel.
pub fn height(m: &Model) -> f32 {
    let Some(p) = &m.playing else { return COVER };
    let (volume, others) = lines(p);
    match m.others.len().min(MOST) {
        // A row goes a little past its cover on every side, below as well.
        n if n > 0 => others + 8.0 + n as f32 * OTHER - 2.0,
        _ if p.volume.is_some() => volume + 18.0,
        _ if p.track.length >= 1.0 => volume - 10.0,
        _ => COVER,
    }
}

/// Where the volume is, then the others, from the top.
fn lines(p: &Playing) -> (f32, f32) {
    let volume = COVER + 14.0 + if p.track.length >= 1.0 { 40.0 } else { 0.0 };
    (volume, volume + if p.volume.is_some() { 20.0 } else { -6.0 })
}

/// How far the exchange of two players has come, 1 when there is none. Asks for the next frame.
pub fn swapped(ui: &mut Ui, m: &Model) -> f32 {
    let k = m.swap.as_ref().filter(|_| !ui.still).map_or(1.0, Swap::progress);
    ui.moving |= k < 1.0;
    k
}

/// The cover of one of the others in the panel.
fn small(a: Rect, i: usize) -> Rect {
    Rect::new(a.x, a.y + 20.0 + i as f32 * OTHER, 32.0, 32.0)
}

/// Another player, below the one on display.
const OTHER: f32 = 46.0;
const MOST: usize = 4;

/// The players that are not on display. A click brings one of them there.
fn others(ui: &mut Ui, a: Rect, main: Rect, m: &Model, k: f32) {
    let t = ui.t;
    let whole = ui.d.opacity;
    ui.d.hairline(Rect::new(a.x, a.y + 6.0, a.w, 0.0), t.hairline);
    for (i, p) in m.others.iter().take(MOST).enumerate() {
        let r = Rect::new(a.x - 6.0, a.y + 14.0 + i as f32 * OTHER, a.w + 12.0, OTHER - 2.0);
        let nid = id(("other", &p.track.source));
        let label = format!("{}, {}", p.track.title, p.track.artist);
        // Not under its own button, which would never be the one that is clicked.
        let touch = ui.button(nid, Rect { w: r.w - 44.0, ..r }, &label, Action::ShowPlayer(p.track.source.clone()));
        ui.wash(r, 11.0, touch, t.text);
        // The one that was on display comes down from there.
        let k = if m.swap.as_ref().is_some_and(|s| s.left == p.track.source) { k } else { 1.0 };
        cover(ui, main.toward(&small(a, i), k), 12.0 - 4.0 * k, p);
        ui.d.opacity = whole * k;
        let line = Rect::new(r.x + 48.0, r.y + 5.0, r.w - 96.0, 18.0);
        ui.d.text(&p.track.title, BODY, line, Align::Left, t.text);
        ui.d.text(&p.track.artist, CAPTION, line.translate(0.0, 17.0), Align::Left, t.text_dim);
        ui.d.opacity = whole;
        ui.focus_ring(nid, r, 11.0);
        let toggle = if p.track.playing { Glyph::Pause } else { Glyph::Play };
        let b = Rect::new(r.right() - 40.0, r.y + 5.0, 34.0, 34.0);
        let label = ui.tr(S::PlayPause);
        ui.icon_button(id(("other-toggle", &p.track.source)), b, toggle, 17.0, label, Action::OtherToggle(p.track.source.clone()));
    }
}

/// The cover of a track, or a note in its place.
pub fn cover(ui: &mut Ui, r: Rect, radius: f32, p: &Playing) {
    match p.cover {
        Some(icon) => ui.d.icon(IconDraw { id: icon, rect: r, radius, glyph: 0.0, ink: ui.t.text, opacity: 1.0 }),
        None => {
            ui.d.fill(r, radius, ui.t.track);
            ui.d.glyph(Glyph::Music, r.inset(r.w * 0.25), ui.t.text);
        }
    }
}

/// What is written about a track is written on its cover, out of focus; or on its colour at large.
pub fn ground(ui: &mut Ui, r: Rect, radius: f32, p: &Playing) {
    let t = ui.t;
    if t.high_contrast {
        return;
    }
    if let Some(id) = p.cover {
        ui.d.ground(id, r, radius, t.dark);
        // The edge still catches the light.
        ui.d.stroke(r, radius, 1.0, Color::WHITE.alpha(if t.dark { 0.16 } else { 0.5 }));
    } else if let Some(c) = p.tone {
        let ground = Color::hex(if t.dark { 0x14161b } else { 0xffffff });
        ui.d.gradient(r.inset(1.0), radius - 1.0, c.mix(ground, 0.30).alpha(0.62), c.mix(ground, 0.62).alpha(0.62));
    }
}

const COVER: f32 = 72.0;

/// `2:07`, `1:02:07`
fn clock(seconds: f32) -> String {
    let s = seconds.max(0.0) as u32;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

pub fn draw(ui: &mut Ui, a: Rect, m: &Model) {
    let t = ui.t;
    let cover = Rect::new(a.x, a.y, COVER, COVER);
    let Some(p) = &m.playing else {
        ui.d.fill(cover, 12.0, t.card);
        ui.d.glyph(Glyph::Music, cover.inset(22.0), t.text_dim);
        let s = ui.tr(S::NothingPlaying);
        let r = Rect::new(cover.right() + 14.0, a.y, a.w - COVER - 14.0, COVER);
        ui.d.text(s, BODY, r, Align::Left, t.text_dim);
        ui.label(id("nothing-playing"), r, s.into());
        return;
    };
    // The cover brings its player to the front.
    let nid = id("cover");
    let label = ui.tr(S::OpenPlayer);
    let touch = ui.button(nid, cover, label, to_front(&p.track.source));
    let k = swapped(ui, m);
    let (whole, below) = (ui.d.opacity, Rect::new(a.x, a.y + lines(p).1, a.w, 0.0));
    ui.d.opacity = whole * k;

    let x = cover.right() + 14.0;
    let w = a.right() - x;
    let slide = (1.0 - k) * 14.0;
    ui.d.text(&p.track.title, STRONG, Rect::new(x + slide, a.y, w - slide, 20.0), Align::Left, t.text);
    ui.d.text(&p.track.artist, BODY, Rect::new(x + slide, a.y + 19.0, w - slide, 18.0), Align::Left, t.text_dim);
    ui.label(id("track"), Rect::new(x, a.y, w, 38.0), format!("{}, {}", p.track.title, p.track.artist));
    let toggle = if p.track.playing { Glyph::Pause } else { Glyph::Play };
    let buttons = [
        (Glyph::SkipBack, S::Previous, MediaOp::Previous),
        (toggle, S::PlayPause, MediaOp::Toggle),
        (Glyph::SkipNext, S::Next, MediaOp::Next),
    ];
    for (i, (g, s, op)) in buttons.into_iter().enumerate() {
        let b = Rect::new(x - 8.0 + i as f32 * 38.0, a.y + 41.0, 34.0, 34.0);
        let label = ui.tr(s);
        ui.icon_button(id(("player", i)), b, g, 19.0, label, Action::Media(op));
    }

    let y = a.y + COVER + 14.0;
    // Radios and live streams have no end.
    if p.track.length >= 1.0 {
        progress(ui, Rect::new(a.x, y, a.w, 14.0), p);
        let times = Rect::new(a.x, y + 15.0, a.w, 15.0);
        ui.d.text(&clock(p.now()), CAPTION, times, Align::Left, t.text_dim);
        ui.d.text(&clock(p.track.length), CAPTION, times, Align::Right, t.text_dim);
    }
    volume(ui, Rect::new(a.x, a.y + lines(p).0, a.w, 18.0), p);
    ui.d.opacity = whole;
    if !m.others.is_empty() {
        others(ui, below, cover, m, k);
    }
    // Last, for it may be on its way up from among the others.
    let from = m.swap.as_ref().and_then(|s| s.from).map_or(cover, |i| small(below, i.min(MOST - 1)));
    self::cover(ui, from.toward(&cover, k), 8.0 + 4.0 * k, p);
    ui.wash(cover, 12.0, touch, t.text);
    ui.focus_ring(nid, cover, 12.0);
}

/// The volume of the player alone: the rest of the computer keeps its own.
fn volume(ui: &mut Ui, r: Rect, p: &Playing) {
    let Some(v) = p.volume else { return };
    let dim = ui.t.text_dim;
    let (low, high) = (if v < 0.005 { Glyph::Muted } else { Glyph::Speaker1 }, Glyph::Speaker3);
    let side = 15.0;
    let y = r.y + (r.h - side) * 0.5;
    ui.d.glyph(low, Rect::new(r.x, y, side, side), dim);
    ui.d.glyph(high, Rect::new(r.right() - side, y, side, side), dim);
    line(ui, Rect::new(r.x + side + 9.0, r.y, r.w - 2.0 * (side + 9.0), r.h), S::PlayerVolume, v, Action::PlayerVolume);
}

/// The same on the desktop, with a larger cover.
/// `on_cover`: it is written on the cover, rather than on what is there already.
pub fn card(ui: &mut Ui, r: Rect, radius: f32, m: &Model, on_cover: bool) {
    let t = ui.t;
    if let Some(p) = m.playing.as_ref().filter(|_| on_cover) {
        ground(ui, r, radius, p);
    }
    let a = r.inset(16.0);
    let cover = Rect::new(a.x, a.y, a.h, a.h);
    let c = Rect::new(cover.right() + 16.0, a.y, a.right() - cover.right() - 16.0, a.h);
    let playing = m.playing.as_ref();
    let nid = id("cover");
    let label = ui.tr(S::OpenPlayer);
    let touch = playing.map(|p| ui.button(nid, cover, label, to_front(&p.track.source)));
    let k = swapped(ui, m);
    let corner = Rect::new(c.right() - 34.0, c.y + 6.0, 34.0, 34.0);
    let from = m.swap.as_ref().and_then(|s| s.from).map_or(cover, |_| corner);
    match playing.and_then(|p| p.cover) {
        Some(icon) => {
            let radius = if from == cover { 14.0 } else { 17.0 - 3.0 * k };
            ui.d.icon(IconDraw { id: icon, rect: from.toward(&cover, k), radius, glyph: 0.0, ink: t.text, opacity: 1.0 })
        }
        None => {
            ui.d.fill(cover, 14.0, t.track);
            ui.d.glyph(Glyph::Music, cover.inset(cover.w * 0.3), t.text_dim);
        }
    }
    if let Some(touch) = touch {
        ui.wash(cover, 14.0, touch, t.text);
        ui.focus_ring(nid, cover, 14.0);
    }
    let Some(p) = playing else {
        let s = ui.tr(S::NothingPlaying);
        ui.d.text(s, STRONG, Rect::new(c.x, c.y + 20.0, c.w, 22.0), Align::Center, t.text);
        ui.label(id("nothing-playing"), c, s.into());
        for (i, g) in [Glyph::SkipBack, Glyph::Play, Glyph::SkipNext].into_iter().enumerate() {
            ui.d.glyph(g, Rect::new(c.x + c.w * 0.5 - 13.0 + (i as f32 - 1.0) * 52.0, c.y + 78.0, 26.0, 26.0), t.text_dim);
        }
        return;
    };
    // What plays elsewhere waits in the corner. A click swaps them.
    let mut w = c.w;
    if let Some(o) = m.others.first() {
        let (side, r) = (corner.w, corner);
        let nid = id("other-cover");
        let label = format!("{}, {}", o.track.title, o.track.artist);
        let touch = ui.button(nid, r, &label, Action::ShowPlayer(o.track.source.clone()));
        let left = m.swap.as_ref().is_some_and(|s| s.left == o.track.source);
        self::cover(ui, if left { cover.toward(&r, k) } else { r }, if left { 14.0 + 3.0 * k } else { side * 0.5 }, o);
        ui.wash(r, side * 0.5, touch, t.text);
        ui.focus_ring(nid, r, side * 0.5);
        w -= side + 8.0;
    }
    let whole = ui.d.opacity;
    ui.d.opacity *= k;
    ui.d.text(&p.track.title, TextStyle::new(15.0, Weight::Semibold), Rect::new(c.x, c.y + 4.0, w, 22.0), Align::Left, t.text);
    ui.d.text(&p.track.artist, BODY, Rect::new(c.x, c.y + 26.0, w, 18.0), Align::Left, t.text_dim);
    ui.d.opacity = whole;
    ui.label(id("track"), Rect::new(c.x, c.y, w, 46.0), format!("{}, {}", p.track.title, p.track.artist));
    if p.track.length >= 1.0 {
        progress(ui, Rect::new(c.x, c.y + 48.0, c.w, 14.0), p);
    }
    let toggle = if p.track.playing { Glyph::Pause } else { Glyph::Play };
    let buttons = [
        (Glyph::SkipBack, S::Previous, MediaOp::Previous, 22.0),
        (toggle, S::PlayPause, MediaOp::Toggle, 28.0),
        (Glyph::SkipNext, S::Next, MediaOp::Next, 22.0),
    ];
    for (i, (g, s, op, size)) in buttons.into_iter().enumerate() {
        let y = if p.volume.is_some() { c.y + 66.0 } else { c.bottom() - 48.0 };
        let b = Rect::new(c.x + c.w * 0.5 - 20.0 + (i as f32 - 1.0) * 52.0, y, 40.0, 40.0);
        let label = ui.tr(s);
        ui.icon_button(id(("player", i)), b, g, size, label, Action::Media(op));
    }
    volume(ui, Rect::new(c.x, c.bottom() - 20.0, c.w, 18.0), p);
}

/// The players that are not on display, if they are wanted.
pub(super) fn rest(m: &Model) -> &[Playing] {
    if m.bar.island.is_some_and(|i| !i.others) { &[] } else { &m.others }
}

/// How wide the island is once open.
pub const ISLAND: f32 = 380.0;
const EDGE: f32 = 18.0;
const FACE: f32 = 54.0;

/// Where the volume and the other players are, from the top of the island.
fn island_lines(p: &Playing) -> (f32, f32) {
    let volume = EDGE + FACE + 12.0 + if p.track.length >= 1.0 { 24.0 } else { 0.0 } + 42.0;
    (volume, volume + if p.volume.is_some() { 26.0 } else { 2.0 })
}

pub fn island_height(m: &Model) -> f32 {
    let Some(p) = &m.playing else { return 2.0 * EDGE + FACE };
    above_count(p, m) + if counting(m).is_some() { COUNT } else { 0.0 }
}

/// The timer, below all the rest.
const COUNT: f32 = 58.0;

fn above_count(p: &Playing, m: &Model) -> f32 {
    let n = rest(m).len().min(MOST) as f32;
    island_lines(p).1 + if n > 0.0 { 14.0 + n * OTHER + 10.0 } else { 8.0 }
}

/// How long is left, and the three buttons of the timer.
fn count(ui: &mut Ui, a: Rect, c: &Ticking) {
    let t = ui.t;
    ui.d.hairline(Rect::new(a.x, a.y, a.w, 0.0), t.hairline);
    let r = Rect::new(a.x, a.y + 10.0, a.w, 34.0);
    let ink = if c.runs { t.text } else { t.text_dim };
    ui.d.glyph(Glyph::Timer, Rect::new(r.x + 2.0, r.y + 8.0, 18.0, 18.0), ink);
    let left = timer::show(c.left);
    ui.d.text(&left, STRONG, Rect::new(r.x + 30.0, r.y, 62.0, r.h), Align::Left, ink);
    ui.label(id("left"), Rect { w: 92.0, ..r }, format!("{} {left}", ui.tr(S::Timer)));
    gauge(ui, Rect::new(r.x + 94.0, r.y + 15.0, r.w - 94.0 - 124.0, 4.0), c.left as f32 / c.total.max(1) as f32, t.accent);
    let (g, s) = if c.runs { (Glyph::Pause, S::TimerPause) } else { (Glyph::Play, S::TimerResume) };
    let buttons = [(g, s, Tick::Toggle), (Glyph::Plus, S::TimerMinute, Tick::Minute), (Glyph::Close, S::TimerStop, Tick::Stop)];
    for (i, (g, s, op)) in buttons.into_iter().enumerate() {
        let b = Rect::new(r.right() - 110.0 + i as f32 * 38.0, r.y, 34.0, 34.0);
        let label = ui.tr(s);
        ui.icon_button(id(("tick", i)), b, g, 17.0, label, Action::Timer(op));
    }
}

/// Bright enough to stand out on black, whatever the cover.
pub(super) fn vivid(p: &Playing, accent: Color) -> Color {
    let c = p.tone.unwrap_or(accent);
    let most = c.r.max(c.g).max(c.b).max(0.05);
    Color { r: c.r / most, g: c.g / most, b: c.b / most, a: 1.0 }.mix(Color::WHITE, 0.25)
}

/// The latest sound in the middle, on its way to the sides.
pub(super) fn waves(ui: &mut Ui, r: Rect, p: &Playing, pulse: Option<[f32; 3]>, c: Color) {
    let heights = pulse.map_or([0.45, 0.8, 1.0, 0.6, 0.85], |[a, b, c]| [c * 0.8, b * 0.9, a, b * 0.9, c * 0.8]);
    let (step, w) = (r.w / 4.6, r.w * 0.13);
    for (i, h) in heights.into_iter().enumerate() {
        let h = if p.track.playing { w + (r.h - w) * h.clamp(0.0, 1.0) } else { w };
        ui.d.fill(Rect::new(r.x + i as f32 * step, r.y + (r.h - h) * 0.5, w, h), w * 0.5, c);
    }
}

/// The drop in the middle of the bar, grown into a panel: `a` once it is open.
pub fn island(ui: &mut Ui, reveal: &mut Reveal, a: Rect, isle: Isle, p: &Playing, m: &Model) {
    let (from, r, k) = reveal.grow(ui, a);
    let t = ui.t;
    let open = k.clamp(0.0, 1.0);
    let radius = from.h * 0.5 + (30.0 - from.h * 0.5) * open;
    ui.d.glass(GlassSpec {
        rect: r,
        second: None,
        radius,
        reach: 0.0,
        optics: Optics { bezel: t.music.bezel.min(r.w.min(r.h) * (0.5 - 0.36 * open)), ..t.music },
        picture: ui.picture,
        calm: 1.0,
        shadow: t.shadow * open,
        opacity: 1.0,
    });
    let (plain, tall) = isle.plain;
    if isle.open == Island::Glass && plain > 0.0 {
        // The picture behind has the wallpaper where the bar is, which hides it.
        let c = t.bar.tint;
        let top = Rect { h: r.h.min(tall + 26.0), ..r };
        ui.d.gradient(top, radius.min(top.h * 0.5), c.alpha(plain), c.alpha(0.0));
        ui.d.gradient(top, radius.min(top.h * 0.5), c.alpha(plain), c.alpha(0.0));
    }
    match isle.open {
        Island::Glass => {}
        Island::Cover => ground(ui, r, radius, p),
        Island::Black => {
            // Twice the same: it stays black for longer, then clears up quickly.
            let foot = Color::BLACK.alpha(1.0 - 0.88 * open);
            ui.d.gradient(r, radius, Color::BLACK, foot);
            ui.d.gradient(r, radius, Color::BLACK, foot);
        }
    }
    // What the drop was made of clears up as it grows.
    let left = (1.0 - 1.5 * open).max(0.0);
    if isle.shut != isle.open && left > 0.0 {
        let before = std::mem::replace(&mut ui.d.opacity, left);
        match isle.shut {
            Island::Glass => {}
            Island::Cover => ground(ui, r, radius, p),
            Island::Black => ui.d.fill(r, radius, Color::BLACK),
        }
        ui.d.opacity = before;
    }
    // The cover and the sound were there before: they only move.
    let small = Rect::new(from.x + 8.0, from.y + 4.0, from.h - 8.0, from.h - 8.0);
    let big = Rect::new(a.x + EDGE, a.y + EDGE, FACE, FACE);
    let face = small.toward(&big, k);
    let kept = counting(m).map_or(0.0, |_| count_width(ui, m));
    let bars = Rect::new(from.right() - kept - 31.0, from.y + 6.0, 20.0, from.h - 12.0);
    let bars = bars.toward(&Rect::new(a.right() - EDGE - 32.0, a.y + EDGE + 13.0, 30.0, 26.0), k);
    if isle.sound {
        let ink = |look| if look == Island::Glass { t.text } else { vivid(p, t.accent) };
        waves(ui, bars, p, m.pulse, ink(isle.shut).mix(ink(isle.open), open));
    }

    // The rest keeps to what is there of the pane: each line comes in once there is room for it.
    let whole = ui.d.opacity;
    let come = whole * ((open - 0.45) / 0.45).clamp(0.0, 1.0);
    let line = |bottom: f32| come * ((r.bottom() - bottom) / 14.0).clamp(0.0, 1.0);
    let l = Rect { y: a.y, h: a.h, ..r };
    ui.d.opacity = line(big.bottom());
    let shown = swapped(ui, m);
    let nid = id("cover");
    let label = ui.tr(S::OpenPlayer);
    let touch = ui.button(nid, big, label, to_front(&p.track.source));
    let x = face.right() + 14.0;
    // Always as long, or it would be laid out again at every step.
    let w = a.w - 2.0 * EDGE - FACE - 58.0;
    let (title, artist) = (TextStyle::new(15.0, Weight::Semibold), Rect::new(x, big.y + 28.0, w, 18.0));
    let before = ui.d.opacity;
    ui.d.opacity *= shown;
    ui.d.text(&p.track.title, title, Rect::new(x, big.y + 7.0, w, 21.0), Align::Left, t.text);
    ui.d.text(&p.track.artist, BODY, artist, Align::Left, t.text_dim);
    ui.d.opacity = before;
    ui.label(id("track"), Rect::new(x, big.y, w, big.h), format!("{}, {}", p.track.title, p.track.artist));

    let mut y = big.bottom() + 12.0;
    // Radios and live streams have no end.
    if p.track.length >= 1.0 {
        let row = Rect::new(l.x + EDGE, y, l.w - 2.0 * EDGE, 16.0);
        ui.d.opacity = line(row.bottom());
        ui.d.text(&clock(p.now()), CAPTION, Rect { w: 60.0, ..row }, Align::Left, t.text_dim);
        let left = format!("-{}", clock(p.track.length - p.now()));
        ui.d.text(&left, CAPTION, Rect { x: row.right() - 60.0, w: 60.0, ..row }, Align::Right, t.text_dim);
        progress(ui, Rect::new(row.x + 46.0, row.y + 1.0, row.w - 92.0, 14.0), p);
        y += 24.0;
    }
    let toggle = if p.track.playing { Glyph::Pause } else { Glyph::Play };
    let buttons = [
        (Glyph::SkipBack, S::Previous, MediaOp::Previous, 23.0),
        (toggle, S::PlayPause, MediaOp::Toggle, 28.0),
        (Glyph::SkipNext, S::Next, MediaOp::Next, 23.0),
    ];
    ui.d.opacity = line(y + 36.0);
    for (i, (g, s, op, size)) in buttons.into_iter().enumerate() {
        let b = Rect::new(l.center().0 - 20.0 + (i as f32 - 1.0) * 66.0, y - 2.0, 40.0, 40.0);
        let label = ui.tr(s);
        ui.icon_button(id(("player", i)), b, g, size, label, Action::Media(op));
    }
    let (volume_at, end) = island_lines(p);
    ui.d.opacity = line(a.y + volume_at + 18.0);
    volume(ui, Rect::new(l.x + EDGE, a.y + volume_at, l.w - 2.0 * EDGE, 18.0), p);
    let below = Rect::new(a.x + EDGE, a.y + end, a.w - 2.0 * EDGE, 0.0);
    if !rest(m).is_empty() {
        ui.d.opacity = whole * ((open - 0.9) / 0.1).max(0.0);
        others(ui, below, big, m, shown);
    }
    if let Some(c) = counting(m) {
        let top = a.y + above_count(p, m);
        ui.d.opacity = line(top + 44.0);
        count(ui, Rect::new(a.x + EDGE, top, a.w - 2.0 * EDGE, COUNT), c);
    }
    ui.d.opacity = whole;
    let came = m.swap.as_ref().and_then(|s| s.from).map_or(face, |i| self::small(below, i.min(MOST - 1)));
    cover(ui, came.toward(&face, shown), 5.0 + 7.0 * open, p);
    ui.wash(face, 12.0, touch, t.text);
    ui.focus_ring(nid, big, 12.0);
}

/// How far the track is, and a way to go elsewhere in it.
fn progress(ui: &mut Ui, r: Rect, p: &Playing) {
    line(ui, r, S::Seek, (p.now() / p.track.length).clamp(0.0, 1.0), Action::Seek);
}

/// A thin slider, without a knob.
pub(super) fn line(ui: &mut Ui, line: Rect, label: S, share: f32, on: OnSlide) {
    let t = ui.t;
    let touch = ui.node(Node {
        id: id(("line", label)),
        // The node of a slider is wider than its track, for the knob.
        rect: Rect::new(line.x - 13.0, line.y, line.w + 26.0, line.h),
        role: Role::Slider,
        label: ui.tr(label).into(),
        action: None,
        alt: None,
        checked: None,
        range: Some((Range { value: share, min: 0.0, max: 1.0 }, on)),
    });
    let h = 4.0 + 2.0 * touch.hover;
    let track = Rect::new(line.x, line.y + (line.h - h) * 0.5, line.w, h);
    ui.d.fill(track, h * 0.5, t.track);
    ui.d.fill(Rect { w: (track.w * share).max(h), ..track }, h * 0.5, t.text.alpha(0.92));
}

/// Brings a player to the front. Ours is a window of this very program: starting that again would open its settings.
fn to_front(source: &str) -> Action {
    Action::Open(match source.to_lowercase().contains("oedess") {
        true => suite::Kind::Music.target(),
        false => format!("shell:AppsFolder\\{source}"),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn our_own_music_opens_its_window() {
        use super::{Action, suite, to_front};
        assert!(matches!(to_front("oedess.exe"), Action::Open(t) if suite::of(&t) == Some(suite::Kind::Music)));
        assert!(matches!(to_front("Spotify.exe"), Action::Open(t) if t == "shell:AppsFolder\\Spotify.exe"));
    }

    #[test]
    fn times_read_like_on_a_player() {
        assert_eq!([7.9, 127.0, 3727.0].map(super::clock), ["0:07", "2:07", "1:02:07"]);
    }
}
