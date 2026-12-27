//! What is playing: its cover, where it is, and the usual three buttons.

use oedess_core::color::Color;
use oedess_core::geom::Rect;
use oedess_core::text::S;

use crate::gfx::atlas::{TextStyle, Weight};
use crate::gfx::draw::{Align, IconDraw};
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, MediaOp, Model, Playing};
use crate::ui::{BODY, CAPTION, Node, OnSlide, Range, Role, STRONG, Ui, id};

/// The room it takes in its panel.
pub fn height(m: &Model) -> f32 {
    let others = if m.others.is_empty() { 0.0 } else { 18.0 + m.others.len().min(MOST) as f32 * OTHER };
    match &m.playing {
        Some(p) => COVER + if p.track.length >= 1.0 { 46.0 } else { 0.0 } + if p.volume.is_some() { 34.0 } else { 0.0 } + others,
        None => COVER,
    }
}

/// Another player, below the one on display.
const OTHER: f32 = 46.0;
const MOST: usize = 4;

/// The players that are not on display. A click brings one of them there.
fn others(ui: &mut Ui, a: Rect, m: &Model) {
    let t = ui.t;
    ui.d.hairline(Rect::new(a.x, a.y + 6.0, a.w, 0.0), t.hairline);
    for (i, p) in m.others.iter().take(MOST).enumerate() {
        let r = Rect::new(a.x - 6.0, a.y + 14.0 + i as f32 * OTHER, a.w + 12.0, OTHER - 2.0);
        let nid = id(("other", &p.track.source));
        let label = format!("{}, {}", p.track.title, p.track.artist);
        let touch = ui.button(nid, r, &label, Action::ShowPlayer(p.track.source.clone()));
        ui.wash(r, 11.0, touch, t.text);
        cover(ui, Rect::new(r.x + 6.0, r.y + 6.0, 32.0, 32.0), 8.0, p);
        let line = Rect::new(r.x + 48.0, r.y + 5.0, r.w - 96.0, 18.0);
        ui.d.text(&p.track.title, BODY, line, Align::Left, t.text);
        ui.d.text(&p.track.artist, CAPTION, line.translate(0.0, 17.0), Align::Left, t.text_dim);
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
    match p.cover {
        Some(icon) => ui.d.icon(IconDraw { id: icon, rect: cover, radius: 12.0, glyph: 0.0, ink: t.text, opacity: 1.0 }),
        None => {
            ui.d.fill(cover, 12.0, t.card);
            ui.d.glyph(Glyph::Music, cover.inset(22.0), t.text);
        }
    }
    ui.wash(cover, 12.0, touch, t.text);
    ui.focus_ring(nid, cover, 12.0);

    let x = cover.right() + 14.0;
    let w = a.right() - x;
    ui.d.text(&p.track.title, STRONG, Rect::new(x, a.y, w, 20.0), Align::Left, t.text);
    ui.d.text(&p.track.artist, BODY, Rect::new(x, a.y + 19.0, w, 18.0), Align::Left, t.text_dim);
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

    let mut y = a.y + COVER + 14.0;
    // Radios and live streams have no end.
    if p.track.length >= 1.0 {
        progress(ui, Rect::new(a.x, y, a.w, 14.0), p);
        let times = Rect::new(a.x, y + 15.0, a.w, 15.0);
        ui.d.text(&clock(p.now()), CAPTION, times, Align::Left, t.text_dim);
        ui.d.text(&clock(p.track.length), CAPTION, times, Align::Right, t.text_dim);
        y += 40.0;
    }
    volume(ui, Rect::new(a.x, y, a.w, 18.0), p);
    if !m.others.is_empty() {
        others(ui, Rect::new(a.x, y + if p.volume.is_some() { 20.0 } else { -6.0 }, a.w, 0.0), m);
    }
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
    if let Some(c) = m.playing.as_ref().and_then(|p| p.tone) {
        // Dark or light enough for what is written on it.
        let ground = Color::hex(if t.dark { 0x14161b } else { 0xffffff });
        ui.d.gradient(r.inset(1.0), radius - 1.0, c.mix(ground, 0.30).alpha(0.62), c.mix(ground, 0.62).alpha(0.62));
    }
    let a = r.inset(16.0);
    let cover = Rect::new(a.x, a.y, a.h, a.h);
    let c = Rect::new(cover.right() + 16.0, a.y, a.right() - cover.right() - 16.0, a.h);
    let playing = m.playing.as_ref();
    let nid = id("cover");
    let label = ui.tr(S::OpenPlayer);
    let touch = playing.map(|p| ui.button(nid, cover, label, Action::Open(format!("shell:AppsFolder\\{}", p.track.source))));
    match playing.and_then(|p| p.cover) {
        Some(icon) => ui.d.icon(IconDraw { id: icon, rect: cover, radius: 14.0, glyph: 0.0, ink: t.text, opacity: 1.0 }),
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
        let side = 34.0;
        let r = Rect::new(c.right() - side, c.y + 6.0, side, side);
        let nid = id("other-cover");
        let label = format!("{}, {}", o.track.title, o.track.artist);
        let touch = ui.button(nid, r, &label, Action::ShowPlayer(o.track.source.clone()));
        self::cover(ui, r, side * 0.5, o);
        ui.wash(r, side * 0.5, touch, t.text);
        ui.focus_ring(nid, r, side * 0.5);
        w -= side + 8.0;
    }
    ui.d.text(&p.track.title, TextStyle::new(15.0, Weight::Semibold), Rect::new(c.x, c.y + 4.0, w, 22.0), Align::Left, t.text);
    ui.d.text(&p.track.artist, BODY, Rect::new(c.x, c.y + 26.0, w, 18.0), Align::Left, t.text_dim);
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
fn line(ui: &mut Ui, line: Rect, label: S, share: f32, on: OnSlide) {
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
