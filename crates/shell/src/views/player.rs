//! What is playing: its cover, where it is, and the usual three buttons.

use oedess_core::geom::Rect;
use oedess_core::text::S;

use crate::gfx::draw::{Align, IconDraw};
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, MediaOp, Model};
use crate::ui::{BODY, CAPTION, Node, Range, Role, STRONG, Ui, id};

pub const HEIGHT: f32 = 124.0;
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

    // Radios and live streams have no end.
    if p.track.length < 1.0 {
        return;
    }
    let (now, share) = (p.now(), (p.now() / p.track.length).clamp(0.0, 1.0));
    let line = Rect::new(a.x, a.y + COVER + 14.0, a.w, 14.0);
    let touch = ui.node(Node {
        id: id("seek"),
        // The node of a slider is wider than its track, for the knob.
        rect: Rect::new(line.x - 13.0, line.y, line.w + 26.0, line.h),
        role: Role::Slider,
        label: ui.tr(S::Seek).into(),
        action: None,
        alt: None,
        checked: None,
        range: Some((Range { value: share, min: 0.0, max: 1.0 }, Action::Seek)),
    });
    let h = 4.0 + 2.0 * touch.hover;
    let track = Rect::new(line.x, line.y + (line.h - h) * 0.5, line.w, h);
    ui.d.fill(track, h * 0.5, t.track);
    ui.d.fill(Rect { w: (track.w * share).max(h), ..track }, h * 0.5, t.accent);
    let times = Rect::new(a.x, line.bottom() + 1.0, a.w, 15.0);
    ui.d.text(&clock(now), CAPTION, times, Align::Left, t.text_dim);
    ui.d.text(&clock(p.track.length), CAPTION, times, Align::Right, t.text_dim);
}

#[cfg(test)]
mod tests {
    #[test]
    fn times_read_like_on_a_player() {
        assert_eq!([7.9, 127.0, 3727.0].map(super::clock), ["0:07", "2:07", "1:02:07"]);
    }
}
