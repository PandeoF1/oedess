//! The page where the window is made one's own.

use oedess_core::color::Color;
use oedess_core::config::{Ambience, Deck, Knob, LOOKS, Row, Side};
use oedess_core::geom::Rect;
use oedess_core::text::S;

use super::{CAPTION_12, MusicView, Place, Put, Tune, act};
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, CAPTION_BOLD, Node, OnSlide, Range, Role, Ui, id};
use crate::views::settings::{ACCENTS, CLEAR, FROSTED, SMOKED, pct};

const LINE: f32 = 46.0;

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

/// The number is only written where the settings of oedess write it: for the glass.
fn slide(ui: &mut Ui, page: Rect, y: f32, name: S, (value, min, max): (f32, f32, f32), shown: Option<String>, on: OnSlide) {
    let r = line(ui, page, y, name, 240.0);
    if let Some(n) = shown {
        ui.d.text(&n, BODY, Rect::new(r.x - 48.0, r.y, 36.0, r.h), Align::Right, ui.t.text_dim);
    }
    let label = ui.tr(name);
    ui.slider(id(("look", name as usize)), r.inset_xy(0.0, 12.0), label, Range { value, min, max }, on);
}

pub fn draw(v: &MusicView, ui: &mut Ui, page: Rect) -> f32 {
    let (c, t) = (v.c, ui.t);
    let page = Rect::new(page.x + (page.w - page.w.min(760.0)) * 0.5, page.y, page.w.min(760.0), page.h);
    let mut y = v.title(ui, page, S::Appearance);

    // Not a matter of looks, but nobody would find it further down.
    let r = Rect::new(page.x, y, page.w, LINE);
    ui.d.fill(r, 14.0, t.text.alpha(0.06));
    ui.d.stroke(r, 14.0, 1.0, t.text.alpha(0.07));
    let r = line(ui, page, y, S::MusicBackground, 320.0);
    let flag = |on| act(Tune::Put("background", Put::Flag(on)));
    let options = [(ui.tr(S::MusicGoesOn), c.background, flag(true)), (ui.tr(S::MusicStops), !c.background, flag(false))];
    ui.segmented("music-closed", r.inset_xy(0.0, 8.0), &options, &mut v.m.thumbs.borrow_mut());
    y += LINE + 20.0;

    // The themes: each a little window, in its colours.
    let name = ui.tr(S::MusicStyles);
    ui.d.text(name, CAPTION_BOLD, Rect::new(page.x + 4.0, y, page.w, 18.0), Align::Left, t.text_dim);
    y += 24.0;
    let n = ((page.w / 165.0).floor() as usize).clamp(2, 4);
    let w = (page.w - 12.0 * (n - 1) as f32) / n as f32;
    for (i, l) in LOOKS.iter().enumerate() {
        // The first has a line for itself: it is not one more set of colours.
        let r = match i.checked_sub(1) {
            None => Rect::new(page.x, y, page.w, 92.0),
            Some(i) => Rect::new(page.x + (i % n) as f32 * (w + 12.0), y + (i / n + 1) as f32 * 104.0, w, 92.0),
        };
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
        // That of oedess looks like what oedess looks like today.
        let [a, b] = if i == 0 { [v.own.accent, v.own.window.tint.alpha(1.0)] } else { l.ends.map(Color::hex) };
        ui.d.gradient(r, 14.0, a, b);
        let glass = Color::WHITE.alpha(0.22);
        ui.d.fill(Rect::new(r.x + 9.0, r.y + 9.0, 22.0, r.h - 42.0), 6.0, glass);
        ui.d.fill(Rect::new(r.x + 37.0, r.bottom() - 47.0, r.w - 46.0, 14.0), 7.0, glass);
        for k in 0..3 {
            ui.d.fill(Rect::new(r.x + 39.0 + k as f32 * 22.0, r.y + 13.0, 17.0, 17.0), 4.0, glass);
        }
        ui.d.fill(Rect::new(r.x + 5.0, r.bottom() - 27.0, r.w - 10.0, 22.0), 10.0, Color::BLACK.alpha(0.42));
        ui.d.text(l.name, BODY_MEDIUM, Rect::new(r.x + 14.0, r.bottom() - 27.0, r.w - 40.0, 22.0), Align::Left, Color::WHITE);
        if i == 0 {
            let hint = ui.tr(S::MusicLinked);
            ui.d.text(hint, CAPTION, Rect::new(r.x + 74.0, r.bottom() - 27.0, r.w - 110.0, 22.0), Align::Left, Color::WHITE.alpha(0.8));
        }
        if on {
            ui.d.stroke(r.inset(-3.0), 17.0, 2.0, t.accent);
            ui.d.glyph(Glyph::Check, Rect::new(r.right() - 26.0, r.bottom() - 22.0, 13.0, 13.0), Color::WHITE);
        }
        ui.focus_ring(nid, r, 14.0);
    }
    y += ((LOOKS.len() - 1).div_ceil(n) + 1) as f32 * 104.0 + 14.0;

    y = group(ui, page, y, S::MusicLight, 3);
    let r = line(ui, page, y, S::MusicLight, 300.0);
    let options = [
        (ui.tr(S::IslandCover), c.ambience == Ambience::Cover, put("ambience", "cover")),
        (ui.tr(S::MusicFromAccent), c.ambience == Ambience::Accent, put("ambience", "accent")),
        (ui.tr(S::MusicNone), c.ambience == Ambience::None, put("ambience", "none")),
    ];
    ui.segmented("music-ambience", r.inset_xy(0.0, 8.0), &options, &mut v.m.thumbs.borrow_mut());
    slide(ui, page, y + LINE, S::MusicStrength, (c.strength, 0.0, 1.0), None, |v| act(Tune::Put("strength", Put::Number(v))));
    let r = line(ui, page, y + 2.0 * LINE, S::Accent, 340.0);
    colors(v, ui, r, "accent", &["cover", "auto"], &c.accent);
    y += 3.0 * LINE + 20.0;

    // The same lines as in the settings of oedess, with the same words and in the same order.
    y = group(ui, page, y, S::Glass, 9);
    let (g, below) = (&t.window, v.glass.windows.over(&v.glass.all));
    let numbers = || Knob::ALL.iter().filter(|k| **k != Knob::TintColor).map(|k| c.glass.number(*k));
    let like = |r: &[f32; 7]| numbers().eq(r.iter().map(|v| Some(*v)));
    let r = line(ui, page, y, S::GlassLook, 372.0);
    let options = [
        (ui.tr(S::Follows), numbers().all(|n| n.is_none()), act(Tune::Kind(None))),
        (ui.tr(S::Clear), like(&CLEAR), act(Tune::Kind(Some(&CLEAR)))),
        (ui.tr(S::Frosted), like(&FROSTED), act(Tune::Kind(Some(&FROSTED)))),
        (ui.tr(S::Smoked), like(&SMOKED), act(Tune::Kind(Some(&SMOKED)))),
    ];
    ui.segmented("music-glass", r.inset_xy(0.0, 8.0), &options, &mut v.m.thumbs.borrow_mut());
    // What is not set follows the other windows: the slider starts from where one is.
    let half = |k: Knob| c.glass.number(k).or(below.number(k)).unwrap_or(0.5);
    let rows: [(S, f32, OnSlide); 7] = [
        (S::Refraction, g.refraction * 0.5, |v| act(Tune::Put("glass.refraction", Put::Number(v)))),
        (S::Frost, g.frost, |v| act(Tune::Put("glass.blur", Put::Number(v)))),
        (S::EdgeWidth, half(Knob::Edge), |v| act(Tune::Put("glass.edge", Put::Number(v)))),
        (S::Shine, half(Knob::Shine), |v| act(Tune::Put("glass.shine", Put::Number(v)))),
        (S::Dispersion, g.dispersion, |v| act(Tune::Put("glass.dispersion", Put::Number(v)))),
        (S::Vivid, half(Knob::Vivid), |v| act(Tune::Put("glass.vivid", Put::Number(v)))),
        (S::Tint, g.tint.a, |v| act(Tune::Put("glass.tint", Put::Number(v)))),
    ];
    for (i, (name, now, on)) in rows.into_iter().enumerate() {
        slide(ui, page, y + (i + 1) as f32 * LINE, name, (now.clamp(0.0, 1.0), 0.0, 1.0), Some(pct(now)), on);
    }
    let r = line(ui, page, y + 8.0 * LINE, S::TintColor, 340.0);
    let hue = c.glass.tint_color.as_deref().or(below.tint_color.as_deref()).unwrap_or("auto");
    colors(v, ui, r, "glass.tint_color", &["auto"], hue);
    y += 9.0 * LINE + 6.0;
    let hint = ui.tr(S::MusicFollowsHint);
    y += ui.d.paragraph(hint, CAPTION_12, page.x + 4.0, y, page.w - 8.0, t.text_dim) + 10.0;
    v.pill(ui, (page.x, y), Some(Glyph::Gear), S::MusicSettings, false, Tune::Settings);
    y += 56.0;

    y = group(ui, page, y, S::MusicLayout, 4);
    let r = line(ui, page, y, S::MusicLibrary, 300.0);
    let options = [
        (ui.tr(S::MusicWide), c.side == Side::Wide, put("side", "wide")),
        (ui.tr(S::MusicSlim), c.side == Side::Slim, put("side", "slim")),
        (ui.tr(S::MusicNone), c.side == Side::Off, put("side", "off")),
    ];
    ui.segmented("music-side", r.inset_xy(0.0, 8.0), &options, &mut v.m.thumbs.borrow_mut());
    let r = line(ui, page, y + LINE, S::MusicDeck, 200.0);
    let options = [
        (ui.tr(S::EdgeBottom), c.player == Deck::Bottom, put("player", "bottom")),
        (ui.tr(S::MusicAbove), c.player == Deck::Top, put("player", "top")),
    ];
    ui.segmented("music-deck", r.inset_xy(0.0, 8.0), &options, &mut v.m.thumbs.borrow_mut());
    slide(ui, page, y + 2.0 * LINE, S::MusicCovers, (c.covers, 110.0, 230.0), None, |v| act(Tune::Put("covers", Put::Number(v.round()))));
    let r = line(ui, page, y + 3.0 * LINE, S::MusicCompact, 42.0);
    let (nid, label) = (id(("look", S::MusicCompact as usize)), ui.tr(S::MusicCompact));
    ui.toggle(nid, Rect::new(r.right() - 42.0, r.y + 11.0, 42.0, 24.0), label, c.compact, act(Tune::Put("compact", Put::Flag(!c.compact))));
    y += 4.0 * LINE + 20.0;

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

/// The colours of the settings of oedess, after those that come from elsewhere, and the one a style has brought.
fn colors(v: &MusicView, ui: &mut Ui, r: Rect, path: &'static str, first: &[&'static str], now: &str) {
    let t = ui.t;
    let known = |k: &str| first.contains(&k) || ACCENTS.iter().any(|a| a.0.eq_ignore_ascii_case(k));
    let brought = Some(now).filter(|k| !known(k) && Color::parse(k).is_some());
    let all: Vec<(&'static str, &str)> =
        first.iter().copied().chain(ACCENTS.map(|a| a.0)).map(|k| (k, k)).chain(brought.map(|k| ("", k))).collect();
    let step = (r.w / all.len() as f32).min(30.0);
    let side = 22.0f32.min(step - 4.0);
    for (i, (fixed, key)) in all.iter().copied().enumerate() {
        let d = Rect::new(r.right() - (all.len() - i) as f32 * step + step - side, r.y + (r.h - side) * 0.5, side, side);
        let on = now.eq_ignore_ascii_case(key);
        let name = match key {
            "cover" => ui.tr(S::IslandCover),
            "auto" => ui.tr(S::Auto),
            k => k,
        };
        let nid = id((path, i));
        let touch = ui.node(Node {
            id: nid,
            rect: d,
            role: Role::Choice,
            label: name.into(),
            // The one that was brought is already there: nothing to do.
            action: (!fixed.is_empty()).then(|| put(path, fixed)),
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
                ui.d.glyph(Glyph::Music, c.inset(5.0), Color::WHITE);
            }
            // Drawn as in the settings of oedess.
            "auto" => {
                ui.d.stroke(c, radius, 2.0, if path == "accent" { v.own.accent } else { t.window.tint.alpha(1.0) });
                ui.d.text("A", CAPTION_BOLD, c, Align::Center, t.text);
            }
            k => ui.d.fill(c, radius, Color::parse(k).unwrap_or(t.accent)),
        }
        if on {
            ui.d.stroke(c.inset(-3.0), radius + 3.0, 2.0, t.text);
        }
        ui.focus_ring(nid, c, radius);
    }
}
