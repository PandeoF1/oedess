//! The page where the window is made one's own.

use oedess_core::color::Color;
use oedess_core::config::{Ambience, Deck, LOOKS, Row, Side};
use oedess_core::geom::Rect;
use oedess_core::text::S;

use super::{CAPTION_12, MusicView, Place, Put, Tune, act};
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, CAPTION_BOLD, Node, OnSlide, Range, Role, Ui, id};

const LINE: f32 = 46.0;
/// Next to the colour of the cover and the one of oedess.
const COLORS: [&str; 8] = ["#ff4fa3", "#ff6b5c", "#ff9d3c", "#ffd84d", "#35e0a8", "#3db8ff", "#7c9cff", "#b98cff"];

fn put(key: &'static str, v: &str) -> crate::model::Action {
    act(Tune::Put(key, Put::Text(v.into())))
}

/// A sheet with lines, and a name above it. Returns where the first line goes.
fn group(ui: &mut Ui, page: Rect, y: f32, name: S, lines: usize) -> f32 {
    let name = ui.tr(name);
    ui.d.text(name, CAPTION_BOLD, Rect::new(page.x + 4.0, y, page.w, 18.0), Align::Left, ui.t.text_dim);
    let r = Rect::new(page.x, y + 24.0, page.w, lines as f32 * LINE);
    ui.d.fill(r, 14.0, ui.t.text.alpha(0.06));
    ui.d.stroke(r, 14.0, 1.0, ui.t.text.alpha(0.07));
    for i in 1..lines {
        ui.d.hairline(Rect::new(r.x + 16.0, r.y + i as f32 * LINE, r.w - 32.0, 0.0), ui.t.hairline.fade(0.6));
    }
    r.y
}

/// The words of a line, and the room that is left for what it sets.
fn line(ui: &mut Ui, page: Rect, y: f32, name: S, room: f32) -> Rect {
    let name = ui.tr(name);
    let room = room.min(page.w * 0.55);
    ui.d.text(name, BODY, Rect::new(page.x + 16.0, y, page.w - room - 44.0, LINE), Align::Left, ui.t.text);
    Rect::new(page.right() - 16.0 - room, y, room, LINE)
}

fn slide(ui: &mut Ui, page: Rect, y: f32, name: S, (value, min, max): (f32, f32, f32), on: OnSlide) {
    let r = line(ui, page, y, name, 240.0);
    let label = ui.tr(name);
    ui.slider(id(("look", name as usize)), r.inset_xy(0.0, 12.0), label, Range { value, min, max }, on);
}

pub fn draw(v: &MusicView, ui: &mut Ui, page: Rect) -> f32 {
    let (c, t) = (v.c, ui.t);
    let page = Rect::new(page.x + (page.w - page.w.min(760.0)) * 0.5, page.y, page.w.min(760.0), page.h);
    let mut y = v.title(ui, page, S::MusicLook);

    // The themes: each a little window, in its colours.
    let name = ui.tr(S::MusicThemes);
    ui.d.text(name, CAPTION_BOLD, Rect::new(page.x + 4.0, y, page.w, 18.0), Align::Left, t.text_dim);
    y += 24.0;
    let n = ((page.w / 165.0).floor() as usize).clamp(2, 4);
    let w = (page.w - 12.0 * (n - 1) as f32) / n as f32;
    for (i, l) in LOOKS.iter().enumerate() {
        let r = Rect::new(page.x + (i % n) as f32 * (w + 12.0), y + (i / n) as f32 * 104.0, w, 92.0);
        let on = c.wears(l);
        let nid = id(("theme", i));
        let touch = ui.node(Node {
            id: nid,
            rect: r,
            role: Role::Choice,
            label: l.name.into(),
            action: Some(act(Tune::Theme(i))),
            alt: None,
            checked: Some(on),
            range: None,
        });
        let r = r.inset(-2.0 * touch.hover);
        let [a, b] = l.ends.map(Color::hex);
        ui.d.gradient(r, 14.0, a, b);
        let glass = Color::WHITE.alpha(0.22);
        ui.d.fill(Rect::new(r.x + 9.0, r.y + 9.0, 22.0, r.h - 42.0), 6.0, glass);
        ui.d.fill(Rect::new(r.x + 37.0, r.bottom() - 47.0, r.w - 46.0, 14.0), 7.0, glass);
        for k in 0..3 {
            ui.d.fill(Rect::new(r.x + 39.0 + k as f32 * 22.0, r.y + 13.0, 17.0, 17.0), 4.0, glass);
        }
        ui.d.fill(Rect::new(r.x + 5.0, r.bottom() - 27.0, r.w - 10.0, 22.0), 10.0, Color::BLACK.alpha(0.42));
        ui.d.text(l.name, BODY_MEDIUM, Rect::new(r.x + 14.0, r.bottom() - 27.0, r.w - 40.0, 22.0), Align::Left, Color::WHITE);
        if on {
            ui.d.stroke(r.inset(-3.0), 17.0, 2.0, t.accent);
            ui.d.glyph(Glyph::Check, Rect::new(r.right() - 26.0, r.bottom() - 22.0, 13.0, 13.0), Color::WHITE);
        }
        ui.focus_ring(nid, r, 14.0);
    }
    y += LOOKS.len().div_ceil(n) as f32 * 104.0 + 14.0;

    y = group(ui, page, y, S::MusicLight, 3);
    let r = line(ui, page, y, S::MusicLight, 300.0);
    let options = [
        (ui.tr(S::MusicFromCover), c.ambience == Ambience::Cover, put("ambience", "cover")),
        (ui.tr(S::MusicFromAccent), c.ambience == Ambience::Accent, put("ambience", "accent")),
        (ui.tr(S::MusicNone), c.ambience == Ambience::None, put("ambience", "none")),
    ];
    ui.segmented("music-ambience", r.inset_xy(0.0, 8.0), &options, &mut v.m.thumbs.borrow_mut());
    slide(ui, page, y + LINE, S::MusicStrength, (c.strength, 0.0, 1.0), |v| act(Tune::Put("strength", Put::Number(v))));
    let r = line(ui, page, y + 2.0 * LINE, S::Accent, 340.0);
    accents(v, ui, r);
    y += 3.0 * LINE + 20.0;

    y = group(ui, page, y, S::MusicOwnGlass, 4);
    let g = &t.window;
    // What is not set follows the other windows: the slider starts from where one is.
    slide(ui, page, y, S::Refraction, (c.glass.refraction.unwrap_or(g.refraction * 0.5), 0.0, 1.0), |v| {
        act(Tune::Put("glass.refraction", Put::Number(v)))
    });
    slide(ui, page, y + LINE, S::MusicBlur, (c.glass.blur.unwrap_or(g.frost), 0.0, 1.0), |v| act(Tune::Put("glass.blur", Put::Number(v))));
    slide(ui, page, y + 2.0 * LINE, S::Tint, (c.glass.tint.unwrap_or(g.tint.a), 0.0, 1.0), |v| {
        act(Tune::Put("glass.tint", Put::Number(v)))
    });
    slide(ui, page, y + 3.0 * LINE, S::Shine, (c.glass.shine.unwrap_or(g.rim * 0.5), 0.0, 1.0), |v| {
        act(Tune::Put("glass.shine", Put::Number(v)))
    });
    y += 4.0 * LINE + 20.0;

    y = group(ui, page, y, S::MusicLayout, 5);
    let r = line(ui, page, y, S::MusicLibrary, 300.0);
    let options = [
        (ui.tr(S::MusicWide), c.side == Side::Wide, put("side", "wide")),
        (ui.tr(S::MusicSlim), c.side == Side::Slim, put("side", "slim")),
        (ui.tr(S::MusicNone), c.side == Side::Off, put("side", "off")),
    ];
    ui.segmented("music-side", r.inset_xy(0.0, 8.0), &options, &mut v.m.thumbs.borrow_mut());
    let r = line(ui, page, y + LINE, S::MusicDeck, 200.0);
    let options = [
        (ui.tr(S::MusicBottom), c.player == Deck::Bottom, put("player", "bottom")),
        (ui.tr(S::MusicAbove), c.player == Deck::Top, put("player", "top")),
    ];
    ui.segmented("music-deck", r.inset_xy(0.0, 8.0), &options, &mut v.m.thumbs.borrow_mut());
    slide(ui, page, y + 2.0 * LINE, S::MusicCovers, (c.covers, 110.0, 230.0), |v| act(Tune::Put("covers", Put::Number(v.round()))));
    for (i, (name, key, on)) in
        [(S::MusicCompact, "compact", c.compact), (S::MusicBackground, "background", c.background)].into_iter().enumerate()
    {
        let r = line(ui, page, y + (3 + i) as f32 * LINE, name, 42.0);
        let label = ui.tr(name);
        ui.toggle(
            id(("look", name as usize)),
            Rect::new(r.right() - 42.0, r.y + 11.0, 42.0, 24.0),
            label,
            on,
            act(Tune::Put(key, Put::Flag(!on))),
        );
    }
    y += 5.0 * LINE + 20.0;

    y = group(ui, page, y, S::MusicRows, 1) + 6.0;
    let w = (page.w - 32.0) / Row::ALL.len() as f32;
    for (i, row) in Row::ALL.iter().enumerate() {
        let at = c.rows.iter().position(|r| r == row);
        let name = [S::MusicRecent, S::MusicPlaylists, S::MusicSongs, S::MusicArtists, S::MusicAlbums][i];
        let (nid, r, label) = (id(("rows", i)), Rect::new(page.x + 16.0 + i as f32 * w, y + 3.0, w - 6.0, 28.0), ui.tr(name));
        let touch = ui.node(Node {
            id: nid,
            rect: r,
            role: Role::Toggle,
            label: label.into(),
            action: Some(act(Tune::Row(*row))),
            alt: None,
            checked: Some(at.is_some()),
            range: None,
        });
        ui.d.fill(r, 14.0, if at.is_some() { t.accent.alpha(0.85) } else { t.text.alpha(0.08) });
        ui.wash(r, 14.0, touch, t.text);
        let text = at.map_or(label.to_owned(), |n| format!("{}  {label}", n + 1));
        ui.d.text(&text, CAPTION, r.inset_xy(8.0, 0.0), Align::Center, if at.is_some() { t.on_accent } else { t.text_dim });
        ui.focus_ring(nid, r, 14.0);
    }
    let hint = ui.tr(S::MusicRowsHint);
    ui.d.text(hint, CAPTION_12, Rect::new(page.x + 4.0, y + LINE, page.w, 18.0), Align::Left, t.text_dim);
    y += LINE + 38.0;
    v.pill(ui, (page.x, y), Some(Glyph::Gear), S::MusicAccount, false, Tune::Go(Place::Setup));
    y + 50.0
}

/// Where the colour of the controls comes from.
fn accents(v: &MusicView, ui: &mut Ui, r: Rect) {
    let t = ui.t;
    let all = ["cover", "auto"].into_iter().chain(COLORS);
    let n = COLORS.len() + 2;
    let step = (r.w / n as f32).min(32.0);
    for (i, key) in all.enumerate() {
        let d = Rect::new(
            r.right() - (n - i) as f32 * step + (step - 24.0).max(0.0),
            r.y + 11.0,
            24.0f32.min(step - 3.0),
            24.0f32.min(step - 3.0),
        );
        let on = v.c.accent.eq_ignore_ascii_case(key);
        let name = match key {
            "cover" => ui.tr(S::MusicFromCover),
            "auto" => ui.tr(S::MusicAutoAccent),
            k => k,
        };
        let nid = id(("accent", i));
        let touch = ui.node(Node {
            id: nid,
            rect: d,
            role: Role::Choice,
            label: name.into(),
            action: Some(put("accent", key)),
            alt: None,
            checked: Some(on),
            range: None,
        });
        let c = d.inset(-1.5 * touch.hover);
        let radius = c.h * 0.5;
        match key {
            "cover" => {
                let [a, b] = v.m.light();
                ui.d.gradient(c, radius, a.mix(Color::WHITE, 0.2), b);
                ui.d.glyph(Glyph::Music, c.inset(5.5), Color::WHITE);
            }
            "auto" => {
                ui.d.fill(c, radius, t.text.alpha(0.16));
                ui.d.glyph(Glyph::Mark, c.inset(4.5), t.text);
            }
            k => ui.d.fill(c, radius, Color::parse(k).unwrap_or(t.accent)),
        }
        if on {
            ui.d.stroke(c.inset(-3.0), radius + 3.0, 2.0, t.text);
        }
        ui.focus_ring(nid, c, radius);
    }
}
