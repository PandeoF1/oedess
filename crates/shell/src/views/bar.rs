use oedess_core::color::Color;
use oedess_core::config::Module;
use oedess_core::geom::Rect;
use oedess_core::style::BarShape;
use oedess_core::text::{S, percent};

use crate::gfx::GlassSpec;
use crate::gfx::atlas::{TextStyle, Weight};
use crate::gfx::draw::{Align, IconDraw};
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Charge, Link, MenuKind, Model, PanelKind, Playing, TrayIcon};
use crate::ui::{BODY, BODY_MEDIUM, Id, Node, Role, STRONG, Touch, Ui, id};

const PAD: f32 = 8.0;
const GLYPH: f32 = 17.0;
const SMALL: TextStyle = TextStyle::new(12.0, Weight::Medium);
/// Room for a temperature.
const HEAT_W: f32 = 27.0;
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
    /// Show the temperature of the graphics card.
    pub heat: bool,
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
}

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
        let y = self.margin;
        let clear = ui.t.bar_shape == BarShape::Clear;
        if clear {
            if ui.t.high_contrast || ui.t.bar.tint.a >= 1.0 {
                ui.d.fill(Rect::new(0.0, 0.0, w, self.height), 0.0, ui.t.bar.tint.alpha(1.0));
            } else {
                // No glass here: just enough of a veil for the text to pass over a busy wallpaper.
                let veil = if ink.r > 0.5 { Color::BLACK.alpha(0.16 + self.backdrop * 0.55) } else { Color::WHITE.alpha(0.40) };
                ui.d.gradient(Rect::new(0.0, 0.0, w, self.height + 10.0), 0.0, veil, veil.alpha(0.0));
                if self.solid > 0.0 {
                    ui.d.fill(Rect::new(0.0, 0.0, w, self.height), 0.0, ui.t.bar.tint.alpha(self.solid.min(1.0)));
                }
            }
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
            if !clear {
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
                    clear: false,
                    shadow: t.shadow * 0.55,
                    opacity: 1.0,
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

    fn heat(&self, m: &Model) -> Option<f32> {
        m.stats.card.and_then(|c| c.heat).filter(|_| self.heat)
    }

    fn measure(&self, ui: &mut Ui, k: Module, m: &Model) -> Vec<Piece> {
        let one = |width: f32| vec![Piece { what: What::Module(k), width: width + 2.0 * PAD }];
        match k {
            Module::Logo => one(18.0),
            Module::App => one(ui.d.measure(&m.bar.app, STRONG, 220.0).ceil()),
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
                let mut all: Vec<_> = shown.into_iter().map(|t| Piece { what: What::App(t.clone()), width: APP }).collect();
                if !rest.is_empty() {
                    all.insert(0, one(GLYPH - 2.0).remove(0));
                }
                all
            }
            Module::Cpu | Module::Memory => one(GLYPH + 5.0 + SPARK_W),
            Module::Gpu if m.stats.card.is_none() => vec![],
            Module::Gpu => one(GLYPH + 5.0 + SPARK_W + if self.heat(m).is_some() { HEAT_W } else { 0.0 }),
            Module::Media if self.center.contains(&k) => m.playing.as_ref().map_or(vec![], |p| {
                let title = ui.d.measure(&p.track.title, BODY_MEDIUM, 220.0).ceil();
                vec![Piece { what: What::Module(k), width: title + ISLAND }]
            }),
            Module::Media => m.playing.as_ref().map_or(vec![], |p| one(18.0 + 7.0 + ui.d.measure(&p.track.title, BODY, 150.0).ceil())),
            Module::Pads if m.bar.pads.is_empty() => vec![],
            Module::Pads => one(GLYPH + 2.0 + if m.bar.pads.len() > 1 { 10.0 } else { 0.0 }),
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

    fn piece(&self, ui: &mut Ui, what: What, r: Rect, m: &Model, ink: Color) {
        let (key, label, action) = match &what {
            What::App(t) => return app(ui, t, r, ink),
            What::Menu(k, s) => (id(("menu", k)), s.clone(), Action::Menu(*k)),
            &What::Module(k) => (module_id(k), describe(ui, k, m), act(k)),
        };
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
            island(ui, r, p, m.pulse, touch);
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
            What::Menu(_, s) => {
                ui.d.text(&s, BODY, inner, Align::Left, ink);
            }
            What::Module(k) => match k {
                Module::Logo => ui.d.glyph(Glyph::Mark, Rect::new(inner.x, r.y + (r.h - 18.0) * 0.5, 18.0, 18.0), ink),
                Module::App => {
                    ui.d.text(&m.bar.app, STRONG, inner, Align::Left, ink);
                }
                Module::Menus => {}
                Module::Tray => ui.d.glyph(Glyph::Chevrons, square.inset(1.0).translate(-1.0, 0.0), ink),
                Module::Cpu => gauge(ui, square, Glyph::Processor, m.stats.cpu.iter(), ink),
                Module::Memory => gauge(ui, square, Glyph::Memory, m.stats.mem.iter(), ink),
                Module::Gpu => {
                    gauge(ui, square, Glyph::Graphics, m.stats.gpu.iter(), ink);
                    if let Some(h) = self.heat(m) {
                        let hot = if h >= 83.0 { Color::hex(0xff6a4d) } else { ink };
                        ui.d.text(&format!("{h:.0}°"), SMALL, inner, Align::Right, hot);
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

/// Room around the title of the island: the cover, the bars and the gaps.
const ISLAND: f32 = 74.0;

/// What is playing, in the middle of the bar: a black drop, whatever the wallpaper.
fn island(ui: &mut Ui, r: Rect, p: &Playing, pulse: Option<[f32; 3]>, touch: Touch) {
    let r = r.inset_xy(0.0, 2.0);
    ui.d.fill(r, r.h * 0.5, Color::hex(0x050507));
    ui.wash(r, r.h * 0.5, touch, Color::WHITE);
    let ink = Color::WHITE.alpha(if p.track.playing { 1.0 } else { 0.62 });
    let s = r.h - 8.0;
    let c = Rect::new(r.x + 8.0, r.y + 4.0, s, s);
    match p.cover {
        Some(icon) => ui.d.icon(IconDraw { id: icon, rect: c, radius: 5.0, glyph: 0.0, ink, opacity: ink.a }),
        None => ui.d.glyph(Glyph::Music, c, ink),
    }
    let bars = Rect::new(r.right() - 31.0, r.y, 20.0, r.h);
    let line = Rect::new(c.right() + 8.0, r.y, bars.x - c.right() - 16.0, r.h);
    ui.d.text(&p.track.title, BODY_MEDIUM, line, Align::Center, ink);
    // The latest sound in the middle, on its way to the sides.
    let accent = ui.t.accent.mix(Color::WHITE, 0.25);
    let heights = pulse.map_or([0.45, 0.8, 1.0, 0.6, 0.85], |[a, b, c]| [c * 0.8, b * 0.9, a, b * 0.9, c * 0.8]);
    for (i, h) in heights.into_iter().enumerate() {
        let h = if p.track.playing { 3.0 + 11.0 * h.clamp(0.0, 1.0) } else { 3.0 };
        ui.d.fill(Rect::new(bars.x + i as f32 * 4.35, r.y + (r.h - h) * 0.5, 2.6, h), 1.3, accent.alpha(ink.a));
    }
}

/// The notification icon of an application: a click goes to the application, and so does a right click.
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
    super::tray_icon(ui, t, Rect::new(r.x + (r.w - 16.0) * 0.5, r.y + (r.h - 16.0) * 0.5, 16.0, 16.0), ink, 1.0);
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
        Module::Media => Action::Panel(PanelKind::Media),
        Module::Volume => Action::Panel(PanelKind::Volume),
        Module::Network => Action::Panel(PanelKind::Network),
        Module::Battery => Action::Panel(PanelKind::Battery),
        Module::Input => Action::Menu(MenuKind::Input),
        Module::Search => Action::Panel(PanelKind::Launcher),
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
        Module::Cpu => format!("{} {}", S::Processor.get(l), percent(m.stats.cpu.last(), l)),
        Module::Memory => format!("{} {}", S::Memory.get(l), percent(m.stats.mem.last(), l)),
        Module::Gpu => {
            let heat = m.stats.card.and_then(|c| c.heat).map_or(String::new(), |h| format!(", {}", super::panel::degrees(h, l)));
            format!("{} {}{heat}", S::Graphics.get(l), percent(m.stats.gpu.last(), l))
        }
        Module::Media => m.playing.as_ref().map_or(String::new(), |p| format!("{}, {}", p.track.title, p.track.artist)),
        Module::Pads => format!("{} {}", S::Gamepads.get(l), m.bar.pads.len()),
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

const BARS: usize = 7;
const SPARK_W: f32 = BARS as f32 * 3.0 - 1.0;

/// A glyph followed by the last few samples: the trend says more than a bare percentage.
fn gauge(ui: &mut Ui, r: Rect, g: Glyph, samples: impl Iterator<Item = f32>, ink: Color) {
    ui.d.glyph(g, r, ink);
    let all: Vec<f32> = samples.collect();
    let (top, h) = (r.y + 2.0, r.h - 4.0);
    for (i, v) in all[all.len() - BARS..].iter().enumerate() {
        let x = r.right() + 5.0 + i as f32 * 3.0;
        // The bars grow from a dotted baseline, brightest on the right: the last one is the present.
        let bh = (h * v.clamp(0.0, 1.0)).max(2.0);
        let c = ink.alpha(0.40 + 0.60 * i as f32 / (BARS - 1) as f32);
        ui.d.fill(Rect::new(x, top + h - bh, 2.0, bh), 1.0, c);
    }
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
