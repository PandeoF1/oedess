use oedess_core::color::Color;
use oedess_core::config::{Island, Module};
use oedess_core::geom::Rect;
use oedess_core::style::BarShape;
use oedess_core::style::Optics;
use oedess_core::text::{S, percent};
use oedess_core::timer;

use crate::gfx::GlassSpec;
use crate::gfx::atlas::{TextStyle, Weight};
use crate::gfx::draw::{Align, IconDraw};
use crate::gfx::glyphs::Glyph;
use crate::gfx::icons::IconId;
use crate::model::{Action, Charge, Isle, Link, MenuKind, Model, PanelKind, Playing, Tick, Ticking, TrayIcon, WindowOp};
use crate::ui::{BODY, BODY_MEDIUM, Id, Node, Role, STRONG, Touch, Ui, id};

const PAD: f32 = 8.0;
const GLYPH: f32 = 18.0;
const SMALL: TextStyle = TextStyle::new(12.0, Weight::Medium);
const TINY: TextStyle = TextStyle::new(10.0, Weight::Semibold);

pub struct BarView<'a> {
    pub left: &'a [Module],
    pub center: &'a [Module],
    pub right: &'a [Module],
    pub height: f32,
    pub margin: f32,
    /// Left and right ends of the part of the screen the bar spreads over.
    pub zone: (f32, f32),
    /// Mean luminance of the wallpaper under the bar.
    pub backdrop: f32,
    /// 1 = a plain strip: a maximised window ends right below, and a ribbon of wallpaper would look like a gap.
    pub solid: f32,
    /// Popup currently open, kept highlighted.
    pub open: Option<Action>,
}

/// One clickable piece of the bar, measured before anything is drawn.
struct Piece {
    what: What,
    width: f32,
}

enum What {
    Module(Module),
    Menu(MenuKind, String),
    App(TrayIcon),
    /// A button of the window in front.
    Window(WindowOp, Glyph, S),
}

/// Those that a title bar has, in the same order.
const BUTTONS: [What; 3] = [
    What::Window(WindowOp::Minimize, Glyph::Minus, S::Minimize),
    What::Window(WindowOp::Maximize, Glyph::Squares, S::Maximize),
    What::Window(WindowOp::Close, Glyph::Close, S::Close),
];

/// Width of the notification icon of an application.
const APP: f32 = 26.0;

/// How many of these fit in a bar `width` wide without crowding out the rest.
pub fn app_room(width: f32) -> usize {
    ((width - 900.0) / APP).clamp(0.0, 12.0) as usize
}

pub fn module_id(k: Module) -> Id {
    id(("module", k.key()))
}

const MENUS: [(MenuKind, S); 4] =
    [(MenuKind::File, S::File), (MenuKind::Edit, S::Edit), (MenuKind::View, S::View), (MenuKind::Window, S::Window)];

impl BarView<'_> {
    /// Text is white or near-black, whichever reads better on what lies underneath.
    pub fn ink(&self, ui: &Ui) -> Color {
        match ui.t.bar_shape {
            BarShape::Islands => ui.t.text,
            BarShape::Clear if self.solid > 0.5 => ui.t.text,
            BarShape::Clear if self.backdrop > 0.36 => Color::hex(0x101216),
            BarShape::Clear => Color::WHITE,
        }
    }

    pub fn draw(&self, ui: &mut Ui, w: f32, m: &Model) {
        let ink = self.ink(ui);
        let solid = self.solid.clamp(0.0, 1.0);
        // In a plain strip, half way between the top of the screen and the window below.
        let y = self.margin * (1.0 - 0.5 * solid);
        let clear = ui.t.bar_shape == BarShape::Clear;
        if clear {
            if ui.t.high_contrast || ui.t.bar.tint.a >= 1.0 {
                ui.d.fill(Rect::new(0.0, 0.0, w, self.height), 0.0, ui.t.bar.tint.alpha(1.0));
            } else {
                // No glass here: just enough of a veil for the text to pass over a busy wallpaper.
                let veil = if ink.r > 0.5 { Color::BLACK.alpha(0.16 + self.backdrop * 0.55) } else { Color::WHITE.alpha(0.40) };
                ui.d.gradient(Rect::new(0.0, 0.0, w, self.height + 10.0), 0.0, veil, veil.alpha(0.0));
            }
        }
        if solid > 0.0 {
            ui.d.fill(Rect::new(0.0, 0.0, w, self.height + self.margin), 0.0, ui.t.bar.tint.alpha(solid));
        }
        let edge = if clear { 10.0 } else { self.margin };
        let (from, to) = self.zone;
        let width = |p: &[Piece]| p.iter().map(|p| p.width).sum::<f32>();
        let mut sides = [self.left, self.center, self.right]
            .map(|modules| modules.iter().flat_map(|&k| self.measure(ui, k, m)).collect::<Vec<Piece>>());
        // On a narrow screen the menus go first: they are shortcuts, not information.
        let mut room = to - from - width(&sides[2]) - 2.0 * edge - 36.0;
        // The middle one moves aside when the right one reaches that far, and goes when that is not enough.
        let middle = width(&sides[1]);
        let center = ((to - from - middle) * 0.5).min(room - middle + edge + 18.0);
        if center < width(&sides[0][..sides[0].len().min(2)]) + edge + 18.0 {
            sides[1].clear();
        }
        if !sides[1].is_empty() {
            room = room.min(center - edge - 18.0);
        }
        while width(&sides[0]) > room && sides[0].len() > 1 {
            sides[0].pop();
        }
        for (side, pieces) in sides.into_iter().enumerate() {
            let total = width(&pieces);
            if pieces.is_empty() {
                continue;
            }
            let inner = if clear { 0.0 } else { 5.0 };
            let total = total + 2.0 * inner;
            let x = match side {
                0 => from + edge,
                1 => from + center - inner,
                _ => to - edge - total,
            }
            .round();
            // What plays has a drop of its own: another one around it would only look like a thick outline.
            let alone = pieces.iter().all(|p| matches!(p.what, What::Module(Module::Media)));
            if !clear && !alone && solid < 1.0 {
                let r = Rect::new(x, y, total, self.height);
                let t = ui.t;
                ui.d.glass(GlassSpec {
                    rect: r,
                    second: None,
                    radius: self.height * 0.5,
                    reach: 0.0,
                    optics: t.bar,
                    picture: ui.picture,
                    calm: 1.0,
                    shadow: t.shadow * 0.55,
                    opacity: 1.0 - solid,
                });
                if t.high_contrast {
                    ui.d.stroke(r, self.height * 0.5, 2.0, t.text);
                }
            }
            let mut x = x + inner;
            for p in pieces {
                self.piece(ui, p.what, Rect::new(x, y, p.width, self.height), m, ink);
                x += p.width;
            }
        }
    }

    fn heat(&self, k: Module, m: &Model) -> Option<f32> {
        if k == Module::Cpu { m.stats.cpu_heat_shown() } else { m.stats.gpu_heat_shown() }
    }

    fn measure(&self, ui: &mut Ui, k: Module, m: &Model) -> Vec<Piece> {
        let one = |width: f32| vec![Piece { what: What::Module(k), width: width + 2.0 * PAD }];
        match k {
            Module::Logo => one(18.0),
            Module::App => {
                let mut all = one(ui.d.measure(&m.bar.app, STRONG, 220.0).ceil() + if m.bar.on_top { 19.0 } else { 0.0 });
                if m.bar.merged {
                    all.extend(BUTTONS.map(|what| Piece { what, width: 30.0 }));
                }
                all
            }
            Module::Menus if !m.bar.has_window => vec![],
            Module::Menus => {
                let own = m.bar.menus.iter().enumerate().filter(|(_, t)| !t.is_empty()).map(|(i, t)| (MenuKind::App(i), t.clone()));
                let mut all: Vec<_> = own.collect();
                if all.is_empty() {
                    all.extend(MENUS.map(|(kind, s)| (kind, s.get(ui.lang).to_owned())));
                }
                all.into_iter()
                    .map(|(kind, s)| Piece { width: ui.d.measure(&s, BODY, 200.0).ceil() + 2.0 * PAD, what: What::Menu(kind, s) })
                    .collect()
            }
            Module::Tray => {
                let (shown, rest) = m.bar.tray_split(app_room(self.zone.1 - self.zone.0));
                let mut all: Vec<_> = shown.into_iter().map(|t| Piece { what: What::App(t.clone()), width: app_width(t) }).collect();
                if !rest.is_empty() {
                    all.insert(0, one(GLYPH - 2.0).remove(0));
                }
                all
            }
            Module::Memory => one(GLYPH + 5.0 + LEVEL_W),
            Module::Gpu if m.stats.card.is_none() => vec![],
            Module::Cpu | Module::Gpu => one(GLYPH + 5.0 + LEVEL_W + self.heat(k, m).map_or(0.0, |h| 5.0 + heat_width(ui, h))),
            Module::Media if self.center.contains(&k) => {
                let music = m.playing.as_ref().map(|p| self.music(ui, p, m));
                let count = counting(m).map(|_| count_width(ui, m));
                let one = |width| vec![Piece { what: What::Module(k), width }];
                if music.is_none() && count.is_none() { vec![] } else { one(music.unwrap_or(0.0) + count.unwrap_or(0.0)) }
            }
            Module::Media => m.playing.as_ref().map_or(vec![], |p| one(18.0 + 7.0 + ui.d.measure(&p.track.title, BODY, 150.0).ceil())),
            Module::Pads if m.bar.pads.is_empty() => vec![],
            Module::Pads => one(GLYPH + 2.0 + if m.bar.pads.len() > 1 { 10.0 } else { 0.0 }),
            Module::Phone if m.bar.phones.is_empty() => vec![],
            Module::Phone => one(PHONE + if lowest(m).is_some() { 5.0 + LEVEL_W } else { 0.0 }),
            Module::Notices if m.notices.is_empty() => vec![],
            Module::Notices => one(GLYPH + 3.0 + ui.d.measure(&waiting(m), SMALL, 40.0).ceil()),
            Module::Volume if m.bar.sound.is_none() => vec![],
            Module::Volume | Module::Network | Module::Search | Module::Control => one(GLYPH),
            Module::Battery if m.bar.battery.is_none() => vec![],
            Module::Battery => one(26.0),
            Module::Input if m.bar.input.is_empty() => vec![],
            Module::Input => one(22.0),
            Module::Clock => {
                let d = ui.d.measure(&m.bar.date, BODY_MEDIUM, 300.0).ceil();
                let t = ui.d.measure(&m.bar.time, BODY_MEDIUM, 200.0).ceil();
                one(if d > 0.0 { d + 9.0 + t } else { t })
            }
        }
    }

    /// How wide the drop is for what plays, with the player next to it.
    fn music(&self, ui: &mut Ui, p: &Playing, m: &Model) -> f32 {
        let mut wide = |p: &Playing| ui.d.measure(&p.track.title, BODY_MEDIUM, 220.0);
        let title = wide(p);
        let old = m.others.iter().find(|o| m.swap.as_ref().is_some_and(|s| s.left == o.track.source)).map_or(title, &mut wide);
        let title = (old + (title - old) * super::player::swapped(ui, m)).ceil();
        around(m, title) + (self.height - 30.0).max(0.0) + if super::player::rest(m).is_empty() { 0.0 } else { DROP }
    }

    fn piece(&self, ui: &mut Ui, what: What, r: Rect, m: &Model, ink: Color) {
        let (key, label, action) = match &what {
            What::App(t) => return app(ui, t, r, ink),
            What::Menu(k, s) => (id(("menu", k)), s.clone(), Action::Menu(*k)),
            What::Window(op, _, s) => (id(("window", *s as usize)), s.get(ui.lang).to_owned(), Action::Window(*op)),
            &What::Module(k) => (module_id(k), describe(ui, k, m), act(k)),
        };
        let island_here = matches!(what, What::Module(Module::Media)) && self.center.contains(&Module::Media);
        if let (true, None, Some(c)) = (island_here, &m.playing, counting(m)) {
            // Nothing plays: the drop is all for the timer.
            let r = r.inset_xy(0.0, ui.t.island_inset());
            let ink = drop_of(ui, r, m.bar.island.unwrap_or_default().shut, None, self.solid);
            let touch = count_button(ui, r, c);
            return count(ui, r, c, ink, touch);
        }
        // Next to the pill, a drop for the player that is not on display.
        let (r, drop) = match super::player::rest(m).first() {
            Some(o) if island_here => {
                (Rect { w: r.w - DROP, ..r }, Some((Rect::new(r.right() - DROP + 4.0, r.y, r.h - 2.0 * ui.t.island_inset(), r.h), o)))
            }
            _ => (r, None),
        };
        // Before the one it lies on: the first of two is the one that is clicked.
        let timer = counting(m).filter(|_| island_here).map(|c| {
            let (r, wide) = (r.inset_xy(0.0, ui.t.island_inset()), count_width(ui, m));
            let r = Rect::new(r.right() - wide, r.y, wide, r.h);
            (r, c, count_button(ui, r, c))
        });
        let touch = ui.node(Node {
            id: key,
            rect: r,
            role: Role::Button,
            label,
            action: Some(action.clone()),
            alt: Some(Action::Menu(MenuKind::Quick)),
            checked: None,
            range: None,
        });
        if let (What::Module(Module::Media), Some(p)) = (&what, m.playing.as_ref().filter(|_| self.center.contains(&Module::Media))) {
            // An exchange: each cover goes to where the other one was.
            let k = super::player::swapped(ui, m);
            // Its panel has taken its place.
            if m.bar.island.is_some() && self.open.as_ref() == Some(&action) {
                return;
            }
            let isle = m.bar.island.unwrap_or_default();
            let look = isle.shut;
            let kept = timer.as_ref().map_or(0.0, |t| t.0.w);
            let (home, ink) = island(ui, r, p, m.pulse, touch, k, isle, self.solid, kept);
            if let Some((r, c, touch)) = timer {
                count(ui, r, c, ink, touch);
            }
            if let Some((d, other)) = drop {
                let there = other_player(ui, d, other, look, self.solid);
                let left = m.swap.as_ref().is_some_and(|s| s.left == other.track.source);
                token(
                    ui,
                    if left { home.toward(&there, k) } else { there },
                    if left { 5.0 + (there.w * 0.5 - 5.0) * k } else { there.w * 0.5 },
                    other,
                );
                let came = m.swap.as_ref().is_some_and(|s| s.from.is_some());
                token(
                    ui,
                    if came { there.toward(&home, k) } else { home },
                    if came { there.w * 0.5 + (5.0 - there.w * 0.5) * k } else { 5.0 },
                    p,
                );
            } else {
                token(ui, home, 5.0, p);
            }
            ui.focus_ring(key, r.inset_xy(0.0, 2.0), r.h * 0.5);
            return;
        }
        let pill = r.inset_xy(1.0, (r.h - 24.0).max(6.0) * 0.5);
        if self.open == Some(action) {
            ui.d.fill(pill, 7.0, ink.alpha(0.20));
        } else {
            ui.wash(pill, 7.0, touch, ink);
        }
        let inner = r.inset_xy(PAD, 0.0);
        let square = Rect::new(inner.x, r.y + (r.h - GLYPH) * 0.5, GLYPH, GLYPH);
        match what {
            What::App(_) => {}
            What::Window(_, g, _) => {
                let (cx, cy) = r.center();
                ui.d.glyph(g, Rect::new(cx - 7.0, cy - 7.0, 14.0, 14.0), ink);
            }
            What::Menu(_, s) => {
                ui.d.text(&s, BODY, inner, Align::Left, ink);
            }
            What::Module(k) => match k {
                Module::Logo => ui.d.glyph(Glyph::Mark, Rect::new(inner.x, r.y + (r.h - 18.0) * 0.5, 18.0, 18.0), ink),
                Module::App => {
                    let w = ui.d.text(&m.bar.app, STRONG, inner, Align::Left, ink);
                    if m.bar.on_top {
                        ui.d.glyph(Glyph::Pin, Rect::new(inner.x + w.ceil() + 5.0, square.y + 2.0, 14.0, 14.0), ink.fade(0.75));
                    }
                }
                Module::Menus => {}
                Module::Tray => ui.d.glyph(Glyph::Chevrons, square.inset(1.0).translate(-1.0, 0.0), ink),
                Module::Memory => gauge(ui, square, Glyph::Memory, m.stats.mem.last(), ink),
                Module::Cpu | Module::Gpu => {
                    let own = k == Module::Cpu;
                    let (glyph, load) = if own { (Glyph::Processor, &m.stats.cpu) } else { (Glyph::Graphics, &m.stats.gpu) };
                    gauge(ui, square, glyph, load.last(), ink);
                    if let Some(h) = self.heat(k, m) {
                        let hot = if h >= 83.0 { Color::hex(0xff6a4d) } else { ink };
                        // As far from the level as the level is from its glyph.
                        let at = Rect { w: heat_width(ui, h), x: square.right() + 10.0 + LEVEL_W, ..inner };
                        ui.d.text(&format!("{h:.0}°"), SMALL, at, Align::Left, hot);
                    }
                }
                Module::Media => {
                    if let Some(p) = &m.playing {
                        let ink = ink.fade(if p.track.playing { 1.0 } else { 0.6 });
                        let c = Rect::new(inner.x, r.y + (r.h - 18.0) * 0.5, 18.0, 18.0);
                        match p.cover {
                            Some(icon) => ui.d.icon(IconDraw { id: icon, rect: c, radius: 4.5, glyph: 0.0, ink, opacity: ink.a }),
                            None => ui.d.glyph(Glyph::Music, c, ink),
                        }
                        ui.d.text(&p.track.title, BODY, Rect::new(c.right() + 7.0, inner.y, inner.w - 25.0, inner.h), Align::Left, ink);
                    }
                }
                Module::Pads => {
                    ui.d.glyph(Glyph::Gamepad, Rect { w: GLYPH + 2.0, h: GLYPH + 2.0, y: square.y - 1.0, ..square }, ink);
                    let n = m.bar.pads.len();
                    if n > 1 {
                        ui.d.text(&n.to_string(), SMALL, inner, Align::Right, ink);
                    }
                    if m.bar.pads.iter().any(|p| matches!(p.charge, Charge::Level(0 | 1))) {
                        ui.d.fill(Rect::new(square.right() - 2.0, square.y - 1.0, 5.0, 5.0), 2.5, Color::hex(0xff6a4d));
                    }
                }
                Module::Phone => phone(ui, inner, m, ink),
                Module::Notices => {
                    ui.d.glyph(Glyph::Bell, square, ink);
                    ui.d.text(&waiting(m), SMALL, inner, Align::Right, ink);
                }
                Module::Volume => ui.d.glyph(speaker(m), square, ink),
                Module::Network => ui.d.glyph(link(m.bar.link), square, ink),
                Module::Battery => battery(ui, inner, m, ink),
                Module::Input => {
                    let b = Rect::new(inner.x, r.y + (r.h - 16.0) * 0.5, 22.0, 16.0);
                    ui.d.stroke(b, 4.5, 1.3, ink.alpha(0.75));
                    ui.d.text(&m.bar.input, TINY, b, Align::Center, ink);
                }
                Module::Search => ui.d.glyph(Glyph::Search, square, ink),
                Module::Control => ui.d.glyph(Glyph::Control, square, ink),
                Module::Clock => {
                    if !m.bar.date.is_empty() {
                        ui.d.text(&m.bar.date, BODY_MEDIUM, inner, Align::Left, ink);
                    }
                    ui.d.text(&m.bar.time, BODY_MEDIUM, inner, Align::Right, ink);
                }
            },
        }
        ui.focus_ring(key, pill, 7.0);
    }
}

/// Room around the title of the island: the cover, the bars and the gaps. The cover grows with a bar taller than 30.
const ISLAND: f32 = 74.0;

/// How wide the island is around a title.
fn around(m: &Model, title: f32) -> f32 {
    let i = m.bar.island.unwrap_or(Isle { title: true, sound: true, ..Default::default() });
    // The bars and the gap before them, then the title and its own.
    ISLAND - if i.sound { 0.0 } else { 28.0 } + if i.title { title } else { -8.0 }
}

/// The timer, when it is in the island.
pub(super) fn counting(m: &Model) -> Option<&Ticking> {
    m.timer.as_ref().filter(|_| m.bar.counts)
}

/// As wide whatever the figures: it would tremble once a second.
pub(super) fn count_width(ui: &mut Ui, m: &Model) -> f32 {
    let left = m.timer.map_or(0, |c| c.left);
    let wide: String = timer::show(left).chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect();
    43.0 + ui.d.measure(&wide, BODY_MEDIUM, 100.0).ceil()
}

/// A click opens the timer, a right click pauses it.
fn count_button(ui: &mut Ui, r: Rect, c: &Ticking) -> Touch {
    let state = if c.runs { String::new() } else { format!(", {}", ui.tr(S::TimerRests)) };
    let label = format!("{} {}{state}", ui.tr(S::Timer), timer::show(c.left));
    ui.node(Node {
        id: id("count"),
        rect: r,
        role: Role::Button,
        label,
        action: Some(Action::Panel(PanelKind::Timer)),
        alt: Some(Action::Timer(Tick::Toggle)),
        checked: None,
        range: None,
    })
}

/// What the timer has left, in a small pill of its own that drains away.
fn count(ui: &mut Ui, r: Rect, c: &Ticking, ink: Color, touch: Touch) {
    let t = ui.t;
    let pill = r.inset(3.0);
    let radius = pill.h * 0.5;
    ui.d.fill(pill, radius, ink.alpha(ink.a * 0.12));
    let clip = ui.d.clip;
    ui.d.clip = Some(Rect { w: pill.w * (c.left as f32 / c.total.max(1) as f32).min(1.0), ..pill });
    ui.d.fill(pill, radius, t.accent.alpha(if c.runs { 0.62 } else { 0.28 }));
    ui.d.clip = clip;
    ui.wash(pill, radius, touch, ink);
    let ink = ink.alpha(if c.runs { 1.0 } else { 0.62 });
    let g = if c.runs { Glyph::Timer } else { Glyph::Pause };
    ui.d.glyph(g, Rect::new(pill.x + 7.0, r.y + (r.h - 14.0) * 0.5, 14.0, 14.0), ink);
    ui.d.text(&timer::show(c.left), BODY_MEDIUM, Rect::new(pill.x + 26.0, r.y, pill.w - 26.0, r.h), Align::Left, ink);
    ui.focus_ring(id("count"), pill, radius);
}

/// Room for the player next to it.
const DROP: f32 = 34.0;

/// The cover of a player, dimmed while it is silent.
fn token(ui: &mut Ui, r: Rect, radius: f32, p: &Playing) {
    let ink = Color::WHITE.alpha(if p.track.playing { 1.0 } else { 0.62 });
    match p.cover {
        Some(icon) => ui.d.icon(IconDraw { id: icon, rect: r, radius, glyph: 0.0, ink, opacity: ink.a }),
        None => ui.d.glyph(Glyph::Music, r, ink),
    }
}

/// Another player, in a drop of its own: a click exchanges them. Returns the place of its cover.
fn other_player(ui: &mut Ui, r: Rect, p: &Playing, look: Island, solid: f32) -> Rect {
    let d = r.w.min(r.h - 2.0 * ui.t.island_inset());
    let (cx, cy) = r.center();
    let disc = Rect::new(cx - d * 0.5, cy - d * 0.5, d, d);
    let nid = id("other-player");
    let label = format!("{}, {}", p.track.title, p.track.artist);
    let touch = ui.button(nid, r, &label, Action::ShowPlayer(p.track.source.clone()));
    let ink = drop_of(ui, disc, look, p.cover, solid);
    ui.wash(disc, d * 0.5, touch, ink);
    ui.focus_ring(nid, disc, d * 0.5);
    disc.inset(if p.cover.is_some() { 4.0 } else { 6.0 })
}

/// The drop itself. Returns the colour of what is written on it.
fn drop_of(ui: &mut Ui, r: Rect, look: Island, cover: Option<IconId>, solid: f32) -> Color {
    let t = ui.t;
    match (look, cover) {
        (Island::Glass, _) => {
            ui.d.glass(GlassSpec {
                rect: r,
                second: None,
                radius: r.h * 0.5,
                reach: 0.0,
                optics: Optics { bezel: t.music.bezel.min(r.h * 0.5), ..t.music },
                picture: ui.picture,
                calm: 1.0,
                shadow: t.shadow * 0.4,
                opacity: 1.0 - solid.clamp(0.0, 1.0),
            });
            if solid > 0.0 {
                // The wallpaper is no longer behind it, but the plain colour of the bar: there is nothing to bend.
                let k = solid.min(1.0);
                ui.d.fill(r, r.h * 0.5, t.text.alpha(0.10 * k));
                ui.d.stroke(r, r.h * 0.5, 1.0, t.text.alpha(0.16 * k));
            }
            return t.text.alpha(1.0);
        }
        (Island::Cover, Some(id)) => ui.d.ground(id, r, r.h * 0.5, true),
        _ => ui.d.fill(r, r.h * 0.5, Color::BLACK),
    }
    Color::WHITE
}

/// What is playing, in the middle of the bar. `kept`: how much of its end is for the timer. Returns the place of its cover, and the
/// colour of what is written there.
#[allow(clippy::too_many_arguments)]
fn island(
    ui: &mut Ui,
    r: Rect,
    p: &Playing,
    pulse: Option<[f32; 3]>,
    touch: Touch,
    k: f32,
    isle: Isle,
    solid: f32,
    kept: f32,
) -> (Rect, Color) {
    // What is on it stays as large whatever its height.
    let inner = r.inset_xy(0.0, 2.0);
    let (r, look) = (r.inset_xy(0.0, ui.t.island_inset()), isle.shut);
    let ink = drop_of(ui, r, look, p.cover, solid);
    ui.wash(r, r.h * 0.5, touch, ink);
    let (r, full) = (Rect { w: r.w - kept, ..r }, ink);
    let ink = ink.alpha(if p.track.playing { 1.0 } else { 0.62 });
    let s = inner.h - 8.0;
    let c = Rect::new(r.x + 8.0, inner.y + 4.0, s, s);
    let bars = Rect::new(r.right() - 31.0, inner.y + 6.0, 20.0, inner.h - 12.0);
    let end = if isle.sound { bars.x - 8.0 } else { r.right() - 12.0 };
    if isle.title {
        let line = Rect::new(c.right() + 8.0, r.y, end - c.right() - 8.0, r.h);
        ui.d.text(&p.track.title, BODY_MEDIUM, line, Align::Center, ink.alpha(ink.a * k * k));
    }
    if !isle.sound {
        return (c, full);
    }
    let c1 = if look == Island::Glass { ink } else { super::player::vivid(p, ui.t.accent).alpha(ink.a) };
    super::player::waves(ui, bars, p, pulse, c1);
    (c, full)
}

/// The notification icon of an application: a click goes to the application, and so does a right click.
fn app_width(t: &TrayIcon) -> f32 {
    if t.level.is_some() { GLYPH + 5.0 + LEVEL_W + 2.0 * PAD } else { APP }
}

fn app(ui: &mut Ui, t: &TrayIcon, r: Rect, ink: Color) {
    let nid = id(("app", t.key));
    let touch = ui.node(Node {
        id: nid,
        rect: r,
        role: Role::Button,
        label: t.label().into(),
        action: Some(Action::TrayClick(t.key, false)),
        alt: Some(Action::TrayClick(t.key, true)),
        checked: None,
        range: None,
    });
    let pill = r.inset_xy(1.0, (r.h - 24.0).max(6.0) * 0.5);
    ui.wash(pill, 7.0, touch, ink);
    if let Some(v) = t.level {
        let square = Rect::new(r.x + PAD, r.y + (r.h - GLYPH) * 0.5, GLYPH, GLYPH);
        super::tray_icon(ui, t, square.inset(1.0), ink, 1.0);
        let low = if v <= 0.15 { Color::hex(0xff6a4d) } else { ink };
        tube(ui, square, v, ink, low);
    } else {
        super::tray_icon(ui, t, Rect::new(r.x + (r.w - 16.0) * 0.5, r.y + (r.h - 16.0) * 0.5, 16.0, 16.0), ink, 1.0);
    }
    ui.focus_ring(nid, pill, 7.0);
}

fn act(k: Module) -> Action {
    match k {
        Module::Logo => Action::Menu(MenuKind::System),
        Module::App | Module::Menus => Action::Menu(MenuKind::Front),
        Module::Tray => Action::Panel(PanelKind::Tray),
        Module::Cpu => Action::Panel(PanelKind::Cpu),
        Module::Memory => Action::Panel(PanelKind::Memory),
        Module::Gpu => Action::Panel(PanelKind::Gpu),
        Module::Pads => Action::Panel(PanelKind::Pads),
        Module::Phone => Action::Panel(PanelKind::Phone),
        Module::Media => Action::Panel(PanelKind::Media),
        Module::Volume => Action::Panel(PanelKind::Volume),
        Module::Network => Action::Panel(PanelKind::Network),
        Module::Battery => Action::Panel(PanelKind::Battery),
        Module::Input => Action::Menu(MenuKind::Input),
        Module::Search => Action::Panel(PanelKind::Launcher),
        Module::Notices => Action::Panel(PanelKind::Notices),
        Module::Control => Action::Panel(PanelKind::Control),
        Module::Clock => Action::Panel(PanelKind::Calendar),
    }
}

/// What a screen reader says.
fn describe(ui: &Ui, k: Module, m: &Model) -> String {
    let l = ui.lang;
    match k {
        Module::Logo => "Œdess".into(),
        Module::App | Module::Menus => m.bar.app.clone(),
        Module::Tray => S::HiddenIcons.get(l).into(),
        Module::Cpu => {
            let heat = m.stats.cpu_heat_shown().map_or(String::new(), |h| format!(", {}", super::panel::degrees(h, l)));
            format!("{} {}{heat}", S::Processor.get(l), percent(m.stats.cpu.last(), l))
        }
        Module::Memory => format!("{} {}", S::Memory.get(l), percent(m.stats.mem.last(), l)),
        Module::Gpu => {
            let heat = m.stats.gpu_heat_shown().map_or(String::new(), |h| format!(", {}", super::panel::degrees(h, l)));
            format!("{} {}{heat}", S::Graphics.get(l), percent(m.stats.gpu.last(), l))
        }
        Module::Media => m.playing.as_ref().map_or(String::new(), |p| format!("{}, {}", p.track.title, p.track.artist)),
        Module::Pads => format!("{} {}", S::Gamepads.get(l), m.bar.pads.len()),
        Module::Phone => m.bar.phones.iter().map(|p| super::panel::phone_said(p, l)).collect::<Vec<_>>().join(", "),
        Module::Volume => match m.bar.sound {
            Some(s) if s.muted => format!("{}, {}", S::Volume.get(l), S::Muted.get(l)),
            Some(s) => format!("{} {}", S::Volume.get(l), percent(s.level, l)),
            None => S::Volume.get(l).into(),
        },
        Module::Network => {
            let s = match m.bar.link {
                Link::Offline => S::Offline,
                Link::Ethernet => S::Ethernet,
                Link::Wifi(_) => S::Wifi,
            };
            format!("{}, {}", S::Network.get(l), s.get(l))
        }
        Module::Battery => m.bar.battery.map_or(String::new(), |b| {
            let state = if b.charging { format!(", {}", S::Charging.get(l)) } else { String::new() };
            format!("{} {}{state}", S::Battery.get(l), percent(b.level, l))
        }),
        Module::Input => format!("{}, {}", S::InputLanguage.get(l), m.bar.input),
        Module::Notices => format!("{} {}", S::Notices.get(l), m.notices.len()),
        Module::Search => S::Search.get(l).into(),
        Module::Control => S::ControlCenter.get(l).into(),
        Module::Clock => format!("{} {}", m.bar.date, m.bar.time),
    }
}

pub fn speaker(m: &Model) -> Glyph {
    match m.bar.sound {
        Some(s) if s.muted || s.level < 0.005 => Glyph::Muted,
        Some(s) if s.level < 0.5 => Glyph::Speaker1,
        _ => Glyph::Speaker3,
    }
}

pub fn link(l: Link) -> Glyph {
    match l {
        Link::Offline => Glyph::Offline,
        Link::Ethernet => Glyph::Ethernet,
        Link::Wifi(3..) => Glyph::Wifi3,
        Link::Wifi(2) => Glyph::Wifi2,
        Link::Wifi(_) => Glyph::Wifi1,
    }
}

/// How many notifications.
fn waiting(m: &Model) -> String {
    match m.notices.len() {
        n @ 0..=9 => n.to_string(),
        _ => "9+".into(),
    }
}

const LEVEL_W: f32 = 4.0;
const PHONE: f32 = 12.0;

/// The same for all that have as many digits: its neighbours stay where they are.
fn heat_width(ui: &mut Ui, h: f32) -> f32 {
    ui.d.measure(if h >= 99.5 { "100°" } else { "88°" }, SMALL, 60.0).ceil()
}

/// A glyph and how full it is, as a level in a tube: sharp at any value, and read at a glance.
fn gauge(ui: &mut Ui, r: Rect, g: Glyph, level: f32, ink: Color) {
    ui.d.glyph(g, r, ink);
    tube(ui, r, level, ink, if level >= 0.9 { Color::hex(0xff6a4d) } else { ink });
}

/// To the right of `r`.
fn tube(ui: &mut Ui, r: Rect, level: f32, ink: Color, full: Color) {
    let tube = ui.d.snap(Rect::new(r.right() + 5.0, r.y + 1.0, LEVEL_W, r.h - 2.0));
    ui.d.fill(tube, LEVEL_W * 0.5, ink.alpha(0.26));
    let h = (tube.h * level.clamp(0.0, 1.0)).max(LEVEL_W);
    ui.d.fill(ui.d.snap(Rect::new(tube.x, tube.bottom() - h, LEVEL_W, h)), LEVEL_W * 0.5, full);
}

/// A phone, and its battery beside it.
fn phone(ui: &mut Ui, r: Rect, m: &Model, ink: Color) {
    // Much narrower than its square.
    let c = Rect::new(r.x + (PHONE - GLYPH) * 0.5, r.y + (r.h - GLYPH) * 0.5, GLYPH, GLYPH);
    ui.d.glyph(Glyph::Phone, c, ink);
    let charging = m.bar.phones.iter().any(|p| p.charging);
    if charging {
        // On its screen.
        let (x, y) = c.center();
        ui.d.glyph(Glyph::Bolt, Rect::new(x - 6.0, y - 6.5, 12.0, 12.0), Color::hex(0x35c759));
    }
    if let Some(level) = lowest(m) {
        let full = match level <= super::panel::LOW {
            _ if charging => Color::hex(0x35c759),
            true => Color::hex(0xff5147),
            false => ink,
        };
        tube(ui, Rect { w: PHONE, x: r.x, ..c }, level as f32 / 100.0, ink, full);
    }
}

/// The battery that will be empty first.
fn lowest(m: &Model) -> Option<u8> {
    m.bar.phones.iter().filter_map(|p| p.battery).min()
}

fn battery(ui: &mut Ui, r: Rect, m: &Model, ink: Color) {
    let Some(b) = m.bar.battery else { return };
    let body = Rect::new(r.x, r.y + (r.h - 12.0) * 0.5, 23.0, 12.0);
    ui.d.stroke(body, 4.0, 1.2, ink.alpha(0.55));
    ui.d.fill(Rect::new(body.right() + 1.0, body.y + 4.0, 1.8, 4.0), 0.9, ink.alpha(0.55));
    let c = if b.charging {
        Color::hex(0x35c759)
    } else if b.level <= 0.2 {
        Color::hex(0xff5147)
    } else {
        ink
    };
    let inner = body.inset(2.2);
    ui.d.fill(Rect { w: (inner.w * b.level.clamp(0.0, 1.0)).max(2.5), ..inner }, 2.2, c);
    if b.charging {
        ui.d.glyph(Glyph::Bolt, Rect::new(body.x + 6.0, body.y + 0.5, 11.0, 11.0), Color::WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::draw::Target;
    use crate::paint::{Env, Painter};
    use crate::sys::player::Track;
    use crate::ui::{Fades, Input};
    use oedess_core::config::Config;
    use oedess_core::style::{System, Theme};
    use oedess_core::text::Lang;

    #[test]
    fn the_timer_and_the_music_share_the_drop() {
        let c = Config::default();
        let theme = Theme::resolve(&c, &System::default());
        let mut p = Painter::new("Segoe UI", 1.0).unwrap();
        let size = (1600.0, 60.0);
        let rtv = p.gfx.texture(1600, 60, None, true).unwrap().rtv.unwrap();
        let mut nodes = |m: &Model| {
            let bar = BarView {
                left: &c.bar.left,
                center: &c.bar.center,
                right: &c.bar.right,
                height: theme.bar_height,
                margin: theme.bar_margin,
                zone: (0.0, size.0),
                backdrop: 0.2,
                solid: 0.0,
                open: None,
            };
            let target = Target { rtv: &rtv, size, origin: (0.0, 0.0), scale: 1.0, clear: true, backdrop: [0.0; 4] };
            let env = Env {
                backdrop: None,
                theme: &theme,
                lang: Lang::En,
                input: &Input::default(),
                fades: &mut Fades::default(),
                dt: 1.0 / 60.0,
                still: true,
                lamp: false,
                picture: 0.0,
            };
            p.paint(&target, env, |ui| bar.draw(ui, size.0, m)).unwrap().nodes
        };
        // What a click there does, the way `App::pointer_down` finds out.
        let at =
            |all: &[Node], x: f32, y: f32| all.iter().find(|n| n.action.is_some() && n.rect.contains(x, y)).and_then(|n| n.action.clone());
        let place = |all: &[Node], k| all.iter().find(|n| n.action == Some(Action::Panel(k))).map(|n| n.rect);

        let mut m = Model::default();
        m.bar.island = Some(Isle { title: true, sound: true, ..Default::default() });
        m.bar.counts = true;
        assert!(place(&nodes(&m), PanelKind::Media).is_none());
        let track = Track { title: "A song".into(), playing: true, ..Default::default() };
        m.playing = Some(Playing { track, cover: None, tone: None, since: std::time::Instant::now(), volume: None });
        let alone = place(&nodes(&m), PanelKind::Media).unwrap();

        m.timer = Some(Ticking { left: 444, total: 600, runs: true });
        let all = nodes(&m);
        let (music, timer) = (place(&all, PanelKind::Media).unwrap(), place(&all, PanelKind::Timer).unwrap());
        assert!((music.w - alone.w - timer.w).abs() < 0.5 && (music.right() - timer.right()).abs() < 0.5);
        assert_eq!(at(&all, timer.center().0, timer.center().1), Some(Action::Panel(PanelKind::Timer)));
        assert_eq!(at(&all, music.x + 20.0, music.center().1), Some(Action::Panel(PanelKind::Media)));
        // The same width a second later, whatever the figures.
        m.timer = Some(Ticking { left: 431, total: 600, runs: true });
        assert_eq!(place(&nodes(&m), PanelKind::Timer).unwrap().w, timer.w);

        // Without music it has the drop to itself; beside the dock, it is not here.
        m.playing = None;
        let all = nodes(&m);
        assert!(place(&all, PanelKind::Media).is_none() && (place(&all, PanelKind::Timer).unwrap().center().0 - 800.0).abs() < 1.0);
        m.bar.counts = false;
        assert!(place(&nodes(&m), PanelKind::Timer).is_none());
    }
}
