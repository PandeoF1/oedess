//! What is playing: its cover, where it is, and the usual three buttons.

use oedess_core::color::Color;
use oedess_core::geom::Rect;
use oedess_core::text::S;

use crate::gfx::atlas::{TextStyle, Weight};
use crate::gfx::draw::{Align, IconDraw};
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, MediaOp, Model, Playing, Swap};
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
        let touch = ui.button(nid, r, &label, Action::ShowPlayer(p.track.source.clone()));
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
    let touch = ui.button(nid, cover, label, Action::Open(format!("shell:AppsFolder\\{}", p.track.source)));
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
pub fn card(ui: &mut Ui, r: Rect, radius: f32, m: &Model) {
    let t = ui.t;
    if let Some(p) = &m.playing {
        ground(ui, r, radius, p);
    }
    let a = r.inset(16.0);
    let cover = Rect::new(a.x, a.y, a.h, a.h);
    let c = Rect::new(cover.right() + 16.0, a.y, a.right() - cover.right() - 16.0, a.h);
    let playing = m.playing.as_ref();
    let nid = id("cover");
    let label = ui.tr(S::OpenPlayer);
    let touch = playing.map(|p| ui.button(nid, cover, label, Action::Open(format!("shell:AppsFolder\\{}", p.track.source))));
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

#[cfg(test)]
mod tests {
    #[test]
    fn times_read_like_on_a_player() {
        assert_eq!([7.9, 127.0, 3727.0].map(super::clock), ["0:07", "2:07", "1:02:07"]);
    }
}
