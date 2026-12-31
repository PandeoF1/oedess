use std::collections::HashMap;

use crate::model::Dress;
use crate::sys::discord::{self, Wait};
use crate::sys::steam;
use oedess_core::color::Color;
use oedess_core::config::{
    Appearance, City, Config, Confirm, DeskIcons, Edge, Engine, GlassMode, Ground, IconLook, Island, Knob, Mirror, Module, Motion, Place,
    Screens, Shape, Spot, Style, Upgrade, Visibility, Wide, Widget, WidgetLook,
};
use oedess_core::field::Field;
use oedess_core::firefox::State;
use oedess_core::geom::Rect;
use oedess_core::motion::Spring;
use oedess_core::outlook::Trouble;
use oedess_core::style::{BarShape, Theme};
use oedess_core::text::S;

use super::{MARGIN, Reveal};
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Model, Recipe, Setting, SystemOp, Tab, TrayIcon, Update};
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, CAPTION_BOLD, Id, Node, Range, Role, TITLE, Ui, id};

pub const WIDTH: f32 = 720.0;
pub const HEIGHT: f32 = 720.0;
const SIDE: f32 = 176.0;
const ROW: f32 = 46.0;
/// Height of the strip that moves the window.
pub const GRIP: f32 = 56.0;

#[derive(Default)]
pub struct SettingsView {
    pub reveal: Reveal,
    pub tab: Tab,
    /// The place whose glass is being set.
    pub spot: Spot,
    /// The one being set.
    pub widget: Widget,
    pub thumbs: HashMap<&'static str, Spring>,
    /// What is being written, and where.
    pub edit: Option<(Written, Field)>,
    /// How far down the page one is, how far one can go, and which page that is about.
    pub scroll: f32,
    pub depth: f32,
    pub seen: Option<Tab>,
}

impl SettingsView {
    /// Returns whether the page moves.
    pub fn wheel(&mut self, d: f32) -> bool {
        let to = (self.scroll - d * 60.0).clamp(0.0, self.depth);
        std::mem::replace(&mut self.scroll, to) != to
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Written {
    City,
    /// The private address of the calendar.
    Agenda,
}

pub fn size() -> (f32, f32) {
    (WIDTH + 2.0 * MARGIN, HEIGHT + 2.0 * MARGIN)
}

pub const TABS: [(Tab, Glyph, S); 13] = [
    (Tab::Appearance, Glyph::Palette, S::Appearance),
    (Tab::Glass, Glyph::Drop, S::Glass),
    (Tab::Dock, Glyph::DockShape, S::Dock),
    (Tab::Bar, Glyph::BarShape, S::MenuBar),
    (Tab::Music, Glyph::Play, S::Music),
    (Tab::Notices, Glyph::Bell, S::Notices),
    (Tab::Launcher, Glyph::Search, S::TabLauncher),
    (Tab::Desktop, Glyph::Picture, S::WidgetsLabel),
    (Tab::Widgets, Glyph::Grid, S::WidgetsTab),
    (Tab::Plugins, Glyph::Plug, S::Plugins),
    (Tab::Snow, Glyph::Snowman, S::TabSnow),
    (Tab::Updates, Glyph::Download, S::TabUpdates),
    (Tab::General, Glyph::Gear, S::General),
];

pub(crate) const ACCENTS: [(&str, u32); 8] = [
    ("#3d8bff", 0x3d8bff),
    ("#7a6cff", 0x7a6cff),
    ("#d65cc6", 0xd65cc6),
    ("#ff5a5f", 0xff5a5f),
    ("#ff8f3d", 0xff8f3d),
    ("#e8b931", 0xe8b931),
    ("#34b56a", 0x34b56a),
    ("#8a93a3", 0x8a93a3),
];

/// What else people call a page or what is on it, in both languages, ready to be searched.
pub fn words(t: Tab) -> &'static [&'static str] {
    match t {
        Tab::Appearance => &[
            "appearance",
            "theme",
            "colors",
            "accent",
            "dark",
            "light",
            "animations",
            "round corners",
            "lock screen",
            "apparence",
            "couleurs",
            "sombre",
            "clair",
            "coins arrondis",
            "ecran de verrouillage",
        ],
        Tab::Glass => &["liquid glass", "transparency", "blur", "refraction", "tint", "verre", "transparence", "flou", "teinte"],
        Tab::Dock => &["dock", "icon size", "magnification", "auto hide", "taille des icones", "grossissement", "masquer le dock"],
        Tab::Bar => &["menu bar", "taskbar", "top bar", "islands", "barre des menus", "barre des taches", "ilots"],
        Tab::Music => &["music", "spotify", "musique"],
        Tab::Notices => &["notifications", "bubbles", "alerts", "bulles", "alertes"],
        Tab::Launcher => &["launcher", "start menu", "windows key", "search", "lanceur", "menu demarrer", "touche windows", "recherche"],
        Tab::Desktop => &["desktop icons", "bureau", "icones du bureau"],
        Tab::Widgets => &["widgets", "weather", "clock", "meteo", "horloge"],
        Tab::Plugins => &[
            "extensions",
            "plugins",
            "integrations",
            "prism",
            "minecraft",
            "pterodactyl",
            "servers",
            "serveurs",
            "firefox",
            "discord",
            "steam",
            "steaminrust",
            "outlook",
            "teams",
            "google calendar",
            "agenda",
            "temperature",
        ],
        Tab::Snow => &["snow", "neige"],
        Tab::Updates => &["updates", "version", "mises a jour"],
        Tab::General => &["general", "language", "english", "startup", "alt tab", "langue", "francais", "demarrage", "ouvrir au demarrage"],
    }
}

fn text(path: &'static str, v: &str) -> Action {
    Action::Set(path, Setting::Text(v.into()))
}

impl SettingsView {
    pub fn draw(&mut self, ui: &mut Ui, c: &Config, m: &Model) {
        let pane = Rect::new(MARGIN, MARGIN, WIDTH, HEIGHT);
        self.reveal.window(ui, pane);
        let t = ui.t;

        // Sidebar
        ui.d.glyph(Glyph::Mark, Rect::new(pane.x + 20.0, pane.y + 18.0, 26.0, 26.0), t.text);
        ui.d.text("Œdess", TITLE, Rect::new(pane.x + 54.0, pane.y + 15.0, 110.0, 30.0), Align::Left, t.text);
        for (i, (tab, glyph, name)) in TABS.into_iter().enumerate() {
            let r = Rect::new(pane.x + 12.0, pane.y + 66.0 + i as f32 * 38.0, SIDE - 12.0, 34.0);
            let on = self.tab == tab;
            let label = ui.tr(name);
            let nid = id(("tab", i));
            let touch = ui.node(Node {
                id: nid,
                rect: r,
                role: Role::Choice,
                label: label.into(),
                action: Some(Action::Tab(tab)),
                alt: None,
                checked: Some(on),
                range: None,
            });
            if on {
                ui.d.fill(r, 11.0, t.press);
            } else {
                ui.wash(r, 11.0, touch, t.text);
            }
            let ink = if on { t.text } else { t.text_dim };
            ui.d.glyph(glyph, Rect::new(r.x + 10.0, r.y + 8.0, 18.0, 18.0), ink);
            ui.d.text(label, if on { BODY_MEDIUM } else { BODY }, Rect::new(r.x + 38.0, r.y, r.w - 44.0, r.h), Align::Left, ink);
            ui.focus_ring(nid, r, 11.0);
        }

        // Page
        let area = Rect::new(pane.x + SIDE + 18.0, pane.y, WIDTH - SIDE - 38.0, HEIGHT);
        let title = ui.tr(TABS.iter().find(|x| x.0 == self.tab).unwrap().2);
        ui.d.text(title, TITLE, Rect::new(area.x + 2.0, area.y + 15.0, 300.0, 30.0), Align::Left, t.text);
        let close = ui.tr(S::Close);
        ui.icon_button(
            id("close"),
            Rect::new(area.right() - 30.0, area.y + 15.0, 30.0, 30.0),
            Glyph::Close,
            16.0,
            close,
            Action::CloseSettings,
        );
        if self.seen.replace(self.tab) != Some(self.tab) {
            (self.scroll, self.depth) = (0.0, 0.0);
        }
        // Only a page that is longer than the window is cut.
        let body = Rect::new(area.x - 8.0, area.y + GRIP, area.w + 18.0, HEIGHT - GRIP - 2.0);
        let clip = ui.d.clip;
        if self.depth > 0.0 {
            ui.d.clip = Some(body);
        }
        let mut p = Page { a: area, y: area.y + GRIP + 10.0 - self.scroll, thumbs: &mut self.thumbs };
        match self.tab {
            Tab::Appearance => appearance(ui, &mut p, c, m),
            Tab::Glass => glass(ui, &mut p, c, self.spot),
            Tab::Music => music(ui, &mut p, c),
            Tab::Notices => notices(ui, &mut p, c, m.notices_denied),
            Tab::Dock => dock(ui, &mut p, c),
            Tab::Bar => bar(ui, &mut p, c, m),
            Tab::Desktop => desktop(ui, &mut p, c),
            Tab::Widgets => widgets(ui, &mut p, c, m, self.widget, self.edit.as_ref()),
            Tab::Plugins => plugins(ui, &mut p, c, m, self.edit.as_ref()),
            Tab::Launcher => launcher(ui, &mut p, c),
            Tab::Snow => snow(ui, &mut p, c),
            Tab::Updates => updates(ui, &mut p, c, m),
            Tab::General => general(ui, &mut p, c, m),
        }
        ui.d.clip = clip;
        let depth = (p.y + self.scroll - body.bottom()).max(0.0).ceil();
        if depth != self.depth {
            // Cut from the next frame on.
            (self.depth, self.scroll, ui.moving) = (depth, self.scroll.min(depth), true);
        }
        if depth > 0.0 {
            let high = body.h * body.h / (body.h + depth);
            let y = body.y + (body.h - high) * (self.scroll / depth);
            ui.d.fill(Rect::new(area.right() + 6.0, y + 4.0, 4.0, high - 8.0), 2.0, t.text.alpha(0.25));
        }
    }
}

struct Page<'a> {
    a: Rect,
    y: f32,
    thumbs: &'a mut HashMap<&'static str, Spring>,
}

impl Page<'_> {
    /// Opens a card of `rows` rows and returns its rectangle.
    fn group(&mut self, ui: &mut Ui, rows: usize) -> Rect {
        let r = Rect::new(self.a.x, self.y, self.a.w, rows as f32 * ROW);
        ui.d.fill(r, 14.0, ui.t.card);
        for i in 1..rows {
            let y = r.y + i as f32 * ROW;
            ui.d.hairline(Rect::new(r.x + 14.0, y, r.w - 28.0, 0.0), ui.t.hairline);
        }
        self.y += r.h + 12.0;
        r
    }

    /// Label on the left; returns the space left for the control.
    fn row(&self, ui: &mut Ui, g: Rect, i: usize, label: S, control: f32) -> (Rect, &'static str) {
        let r = Rect::new(g.x + 14.0, g.y + i as f32 * ROW, g.w - 28.0, ROW);
        let s = ui.tr(label);
        ui.d.text(s, BODY, Rect::new(r.x, r.y, r.w - control - 12.0, r.h), Align::Left, ui.t.text);
        (Rect::new(r.right() - control, r.y, control, r.h), s)
    }

    fn choice(&mut self, ui: &mut Ui, g: Rect, i: usize, label: S, key: &'static str, w: f32, options: Vec<(S, bool, Action)>) {
        let (r, _) = self.row(ui, g, i, label, w);
        let o: Vec<(&str, bool, Action)> = options.into_iter().map(|(s, on, a)| (s.get(ui.lang), on, a)).collect();
        ui.segmented(key, r.inset_xy(0.0, 8.0), &o, self.thumbs);
    }

    fn switch(&self, ui: &mut Ui, g: Rect, i: usize, label: S, on: bool, action: Action) {
        let (r, s) = self.row(ui, g, i, label, 42.0);
        ui.toggle(id(("switch", s)), Rect::new(r.x, r.y + (ROW - 24.0) * 0.5, 42.0, 24.0), s, on, action);
    }

    fn slide(&self, ui: &mut Ui, g: Rect, i: usize, label: S, range: Range, shown: String, on: crate::ui::OnSlide) {
        let (r, s) = self.row(ui, g, i, label, 300.0);
        ui.d.text(&shown, BODY, Rect::new(r.x, r.y, 52.0, r.h), Align::Right, ui.t.text_dim);
        ui.slider(id(("slide", s)), Rect::new(r.x + 66.0, r.y, r.w - 70.0, r.h), s, range, on);
    }

    /// A row of colours, the first of which is chosen by itself.
    fn colors(&self, ui: &mut Ui, g: Rect, i: usize, label: S, now: &str, auto: Color, act: fn(&'static str) -> Action) {
        let (r, _) = self.row(ui, g, i, label, 9.0 * 28.0);
        for (n, (key, color)) in std::iter::once(("auto", None)).chain(ACCENTS.map(|(k, v)| (k, Some(Color::hex(v))))).enumerate() {
            let b = Rect::new(r.x + n as f32 * 28.0 + 4.0, r.y + (ROW - 20.0) * 0.5, 20.0, 20.0);
            let on = now.eq_ignore_ascii_case(key);
            let nid = id((label, n));
            let label = if key == "auto" { ui.tr(S::Auto) } else { key };
            ui.node(Node {
                id: nid,
                rect: b.inset(-4.0),
                role: Role::Choice,
                label: label.into(),
                action: Some(act(key)),
                alt: None,
                checked: Some(on),
                range: None,
            });
            match color {
                Some(c) => ui.d.fill(b, 10.0, c),
                None => {
                    ui.d.stroke(b, 10.0, 2.0, auto);
                    ui.d.text("A", crate::ui::CAPTION_BOLD, b, Align::Center, ui.t.text);
                }
            }
            if on {
                ui.d.stroke(b.inset(-3.5), 13.5, 2.0, ui.t.text);
            }
            ui.focus_ring(nid, b.inset(-1.5), 11.5);
        }
    }

    /// A card of names to switch on and off, as many per line as fit.
    fn pills(&mut self, ui: &mut Ui, title: &str, items: Vec<(&'static str, bool, Action)>) {
        const H: f32 = 28.0;
        let (left, right) = (self.a.x + 14.0, self.a.right() - 14.0);
        let (mut x, mut y) = (left, self.y + 34.0);
        let mut cells = Vec::new();
        for (s, on, action) in items {
            let w = ui.d.measure(s, BODY, 300.0).ceil() + 24.0;
            if x + w > right {
                (x, y) = (left, y + H + 7.0);
            }
            cells.push((Rect::new(x, y, w, H), s, on, action));
            x += w + 7.0;
        }
        let card = Rect::new(self.a.x, self.y, self.a.w, y + H + 13.0 - self.y);
        ui.d.fill(card, 14.0, ui.t.card);
        ui.d.text(title, CAPTION_BOLD, Rect::new(left, self.y + 9.0, right - left, 18.0), Align::Left, ui.t.text_dim);
        for (r, s, on, action) in cells {
            let nid = id(("pill", s));
            let touch = ui.node(Node {
                id: nid,
                rect: r,
                role: Role::Toggle,
                label: s.into(),
                action: Some(action),
                alt: None,
                checked: Some(on),
                range: None,
            });
            ui.d.fill(r, H * 0.5, if on { ui.t.accent } else { ui.t.track.fade(0.75) });
            ui.wash(r, H * 0.5, touch, ui.t.text);
            ui.d.text(s, BODY, r, Align::Center, if on { ui.t.on_accent } else { ui.t.text });
            ui.focus_ring(nid, r, H * 0.5);
        }
        self.y = card.bottom() + 12.0;
    }

    /// A line to write in. `shown`: what it says when nobody is writing.
    fn field(&self, ui: &mut Ui, (g, i): (Rect, usize), label: S, shown: &str, none: S, edit: Option<&Field>, action: Action) {
        let (r, label) = self.row(ui, g, i, label, 270.0);
        let f = r.inset_xy(0.0, 7.0);
        let nid = id(("field", label));
        let said = edit.map_or(shown, |e| e.text.as_str());
        let touch = ui.node(Node {
            id: nid,
            rect: f,
            role: Role::Field,
            label: format!("{label}: {said}"),
            action: Some(action),
            alt: None,
            checked: None,
            range: None,
        });
        ui.d.fill(f, 9.0, ui.t.track.fade(0.75));
        ui.wash(f, 9.0, touch, ui.t.text);
        let line = f.inset_xy(12.0, 0.0);
        match edit {
            Some(e) => {
                ui.d.stroke(f, 9.0, 1.5, ui.t.accent);
                ui.writing(e, BODY, line, ui.t.text);
            }
            None if shown.is_empty() => drop(ui.d.text(none.get(ui.lang), BODY, line, Align::Left, ui.t.text_dim)),
            None => drop(ui.d.text(shown, BODY, line, Align::Left, ui.t.text)),
        }
        ui.focus_ring(nid, f, 9.0);
    }

    /// Something to do, at the end of a row.
    fn button(&self, ui: &mut Ui, (g, i): (Rect, usize), label: S, does: S, action: Action) {
        let w = ui.d.measure(ui.tr(does), BODY_MEDIUM, 300.0).ceil() + 28.0;
        let (r, _) = self.row(ui, g, i, label, w);
        self.does(ui, r, does, action);
    }

    /// The button itself, at the right end of `r`.
    fn does(&self, ui: &mut Ui, r: Rect, does: S, action: Action) {
        let s = ui.tr(does);
        let w = ui.d.measure(s, BODY_MEDIUM, 300.0).ceil() + 28.0;
        let r = Rect::new(r.right() - w, r.y, w, r.h).inset_xy(0.0, 8.0);
        let nid = id(("does", s));
        let touch = ui.button(nid, r, s, action);
        ui.d.fill(r, r.h * 0.5, ui.t.track.fade(0.75));
        ui.wash(r, r.h * 0.5, touch, ui.t.text);
        ui.d.text(s, BODY_MEDIUM, r, Align::Center, ui.t.text);
        ui.focus_ring(nid, r, r.h * 0.5);
    }

    fn hint(&mut self, ui: &mut Ui, s: S) {
        let s = ui.tr(s);
        let h = ui.d.paragraph(s, CAPTION, self.a.x + 14.0, self.y - 4.0, self.a.w - 28.0, ui.t.text_dim);
        ui.label(id(("hint", s)), Rect::new(self.a.x, self.y, self.a.w, h), s.into());
        self.y += h + 8.0;
    }

    fn link(&mut self, ui: &mut Ui, label: S, action: Action) {
        let s = ui.tr(label);
        let w = ui.d.measure(s, BODY_MEDIUM, 400.0) + 28.0;
        let r = Rect::new(self.a.x, self.y, w, 32.0);
        let nid = id(("link", s));
        let touch = ui.button(nid, r, s, action);
        ui.d.fill(r, 16.0, ui.t.card);
        ui.wash(r, 16.0, touch, ui.t.text);
        ui.d.text(s, BODY_MEDIUM, r, Align::Center, ui.t.text);
        ui.focus_ring(nid, r, 16.0);
        self.y += 42.0;
    }
}

fn appearance(ui: &mut Ui, p: &mut Page, c: &Config, m: &Model) {
    // Style cards: a miniature of each desktop, drawn with the real tokens of that style.
    const CARDS: [&[Style]; 2] = [&[Style::Cristal, Style::Aurore], &[Style::Onde, Style::Cupertino, Style::Ilots]];
    let cards = CARDS.iter().enumerate().flat_map(|(y, row)| row.iter().enumerate().map(move |(x, s)| (x, y, row.len() as f32, *s)));
    for (i, (x, y, of, style)) in cards.enumerate() {
        let w = (p.a.w - 12.0 * (of - 1.0)) / of;
        let r = Rect::new(p.a.x + x as f32 * (w + 12.0), p.y + y as f32 * 140.0, w, 128.0);
        let on = c.style == style;
        let name = match style {
            Style::Onde => "Onde",
            Style::Cupertino => "Cupertino",
            Style::Ilots => "Îlots",
            Style::Cristal => "Cristal",
            Style::Aurore => "Aurore",
        };
        let nid = id(("style", i));
        let touch = ui.node(Node {
            id: nid,
            rect: r,
            role: Role::Choice,
            label: name.into(),
            action: Some(text("style", style.key())),
            alt: None,
            checked: Some(on),
            range: None,
        });
        ui.d.fill(r, 14.0, ui.t.card);
        ui.wash(r, 14.0, touch, ui.t.text);
        miniature(ui, Rect::new(r.x + 10.0, r.y + 10.0, r.w - 20.0, 82.0), style, c);
        ui.d.text(name, BODY_MEDIUM, Rect::new(r.x, r.y + 97.0, r.w, 26.0), Align::Center, if on { ui.t.text } else { ui.t.text_dim });
        if on {
            ui.d.stroke(r, 14.0, 2.0, ui.t.accent);
        }
        ui.focus_ring(nid, r, 14.0);
    }
    p.y += 280.0;
    // What one takes from another style more than anything else, without looking for it in the other pages.
    let g = p.group(ui, 2);
    bar_shape(ui, p, g, 0, S::MenuBar, c);
    icon_look(ui, p, g, 1);
    let g = p.group(ui, 4);
    let round = c.roundness.unwrap_or(0.5);
    p.slide(ui, g, 3, S::Roundness, unit(round), pct(round), |v| Action::Set("roundness", Setting::Number((v * 100.0).round() / 100.0)));
    let theme = |s, v: Appearance| (s, c.appearance == v, text("appearance", v.key()));
    p.choice(
        ui,
        g,
        0,
        S::Theme,
        "theme",
        270.0,
        vec![theme(S::Auto, Appearance::Auto), theme(S::Light, Appearance::Light), theme(S::Dark, Appearance::Dark)],
    );
    let auto = ui.t.accent;
    p.colors(ui, g, 1, S::Accent, &c.accent, auto, |v| text("accent", v));
    let motion = |s, v: Motion| (s, c.motion.mode == v, text("motion.mode", v.key()));
    p.choice(
        ui,
        g,
        2,
        S::Animations,
        "motion",
        270.0,
        vec![motion(S::Auto, Motion::Auto), motion(S::Full, Motion::Full), motion(S::Reduced, Motion::Reduced)],
    );
    if m.motionless && c.motion.mode == Motion::Auto {
        let hint = ui.tr(S::MotionHint);
        let h = ui.d.paragraph(hint, CAPTION, p.a.x + 14.0, p.y - 4.0, p.a.w - 28.0, ui.t.text_dim);
        ui.label(id("motion-hint"), Rect::new(p.a.x, p.y, p.a.w, h), hint.into());
        p.y += h + 10.0;
    }
    p.link(ui, S::LockPicture, Action::System(SystemOp::LockPicture));
}

fn bar_shape(ui: &mut Ui, p: &mut Page, g: Rect, i: usize, label: S, c: &Config) {
    let shape = |s, v: Shape| (s, c.bar.shape == v, text("bar.shape", v.key()));
    let all = vec![shape(S::AsStyle, Shape::Auto), shape(S::ShapeLine, Shape::Line), shape(S::ShapeIslands, Shape::Islands)];
    p.choice(ui, g, i, label, "bar-shape", 350.0, all);
}

fn icon_look(ui: &mut Ui, p: &mut Page, g: Rect, i: usize) {
    let now = ui.t.icon_look;
    let look = |s, v: IconLook| (s, now == v, text("dock.icons", v.key()));
    let all = vec![
        look(S::IconTile, IconLook::Tile),
        look(S::IconNatural, IconLook::Natural),
        look(S::IconMono, IconLook::Mono),
        look(S::IconTinted, IconLook::Tinted),
        look(S::IconLens, IconLook::Lens),
    ];
    p.choice(ui, g, i, S::Icons, "icons", 390.0, all);
}

fn miniature(ui: &mut Ui, r: Rect, style: Style, c: &Config) {
    let mine = Theme::resolve(&Config { style, ..c.clone() }, &Default::default());
    let aurora = style == Style::Aurore;
    let (top, bottom) = if aurora { (0x5b3fa8, 0x07282f) } else { (0x2d6f94, 0x0c2433) };
    ui.d.gradient(r, 8.0, Color::hex(top), Color::hex(bottom));
    let glass = Color::WHITE.alpha(0.26);
    // The rims of the two that shine.
    let rim = match style {
        Style::Cristal => Some(Color::WHITE.alpha(0.75)),
        Style::Aurore => Some(Color::hex(0x5cf0c8).alpha(0.85)),
        _ => None,
    };
    let ink = Color::WHITE.alpha(0.85);
    let islands = mine.bar_shape == BarShape::Islands;
    if islands {
        for (x, w) in [(5.0, 30.0), (r.w * 0.5 - 10.0, 20.0), (r.w - 41.0, 36.0)] {
            ui.d.fill(Rect::new(r.x + x, r.y + 5.0, w, 8.0), 4.0, glass);
        }
    } else {
        for (x, w) in [(6.0, 4.0), (13.0, 14.0), (30.0, 9.0), (r.w - 38.0, 5.0), (r.w - 30.0, 5.0), (r.w - 22.0, 16.0)] {
            ui.d.fill(Rect::new(r.x + x, r.y + 5.0, w, 3.0), 1.5, ink);
        }
    }
    let icon = if style == Style::Ilots { 9.0 } else { 12.0 };
    let (n, gap) = (5, 3.0);
    let dw = n as f32 * (icon + gap) - gap + 6.0;
    let y = r.bottom() - icon - 11.0;
    let drop = icon + 6.0;
    let x = r.x + (r.w - dw - if mine.split_dock { drop + 3.0 } else { 0.0 }) * 0.5;
    ui.d.fill(Rect::new(x, y, dw, icon + 6.0), icon * mine.icon_radius + 3.0, glass);
    if let Some(c) = rim {
        ui.d.stroke(Rect::new(x, y, dw, icon + 6.0), icon * mine.icon_radius + 3.0, 1.0, c);
    }
    if mine.split_dock {
        ui.d.fill(Rect::new(x + dw + 3.0, y, drop, drop), icon * mine.icon_radius + 3.0, glass);
        ui.d.fill(Rect::new(x + dw + 6.0, y + 3.0, icon, icon), icon * mine.icon_radius, ink.alpha(0.5));
    }
    for i in 0..n {
        let tone = if style == Style::Ilots { ink.alpha(0.55) } else { [ink, mine.accent, ink.alpha(0.7), Color::hex(0x34b56a), ink][i] };
        ui.d.fill(Rect::new(x + 3.0 + i as f32 * (icon + gap), y + 3.0, icon, icon), icon * mine.icon_radius, tone);
    }
}

pub(super) fn pct(v: f32) -> String {
    format!("{:.0}", v * 100.0)
}

fn unit(v: f32) -> Range {
    Range { value: v, min: 0.0, max: 1.0 }
}

/// Whole recipes, besides the one of the style.
pub(crate) const CLEAR: Recipe = [0.55, 0.10, 0.03, 0.30, 0.60, 0.65, 0.60];
pub(crate) const FROSTED: Recipe = [0.35, 0.80, 0.14, 0.05, 0.45, 0.45, 0.50];
pub(crate) const SMOKED: Recipe = [0.55, 0.40, 0.55, 0.20, 0.55, 0.60, 0.45];

fn glass(ui: &mut Ui, p: &mut Page, c: &Config, spot: Spot) {
    let name = |s: &Spot| match s {
        Spot::All => S::Everywhere,
        Spot::Dock => S::Dock,
        Spot::Bar => S::Bar,
        Spot::Panels => S::Panels,
        Spot::Windows => S::Windows,
        Spot::Music => S::Music,
        Spot::Desktop => S::WidgetsLabel,
    };
    let spots: Vec<(&str, bool, Action)> = Spot::ALL.iter().map(|s| (name(s).get(ui.lang), *s == spot, Action::GlassAt(*s))).collect();
    ui.segmented("glass-spot", Rect::new(p.a.x, p.y, p.a.w, 34.0), &spots, p.thumbs);
    p.y += 46.0;

    let own = c.glass.at(spot);
    let numbers = || Knob::ALL.iter().filter(|k| **k != Knob::TintColor).map(|k| own.number(*k));
    let like = |r: &'static Recipe| numbers().eq(r.iter().map(|v| Some(*v)));
    let plain = numbers().all(|n| n.is_none());
    let looks = vec![
        (if spot == Spot::All { S::Liquid } else { S::Follows }, plain, Action::GlassLike(None)),
        (S::Clear, like(&CLEAR), Action::GlassLike(Some(&CLEAR))),
        (S::Frosted, like(&FROSTED), Action::GlassLike(Some(&FROSTED))),
        (S::Smoked, like(&SMOKED), Action::GlassLike(Some(&SMOKED))),
    ];
    let g = p.group(ui, 1);
    p.choice(ui, g, 0, S::GlassLook, "glass-look", 372.0, looks);

    let o = *ui.t.optics(spot);
    let all = &c.glass.all;
    let half = |k: Knob| own.number(k).or(all.number(k)).unwrap_or(0.5);
    let g = p.group(ui, 8);
    let rows: [(S, f32, crate::ui::OnSlide); 7] = [
        (S::Refraction, o.refraction * 0.5, |v| Action::GlassKnob(Knob::Refraction, v)),
        (S::Frost, o.frost, |v| Action::GlassKnob(Knob::Blur, v)),
        (S::EdgeWidth, half(Knob::Edge), |v| Action::GlassKnob(Knob::Edge, v)),
        (S::Shine, half(Knob::Shine), |v| Action::GlassKnob(Knob::Shine, v)),
        (S::Dispersion, o.dispersion, |v| Action::GlassKnob(Knob::Dispersion, v)),
        (S::Vivid, half(Knob::Vivid), |v| Action::GlassKnob(Knob::Vivid, v)),
        (S::Tint, o.tint.a, |v| Action::GlassKnob(Knob::Tint, v)),
    ];
    for (i, (label, v, on)) in rows.into_iter().enumerate() {
        p.slide(ui, g, i, label, unit(v.clamp(0.0, 1.0)), pct(v), on);
    }
    let hue = own.tint_color.as_deref().or(all.tint_color.as_deref()).unwrap_or("auto");
    let grey = o.tint.alpha(1.0);
    p.colors(ui, g, 7, S::TintColor, hue, grey, Action::GlassTint);

    match spot {
        Spot::All => {
            let g = p.group(ui, 1);
            let mode = |s, v: GlassMode| (s, c.glass.mode == v, text("glass.mode", v.key()));
            let modes = vec![mode(S::Hybrid, GlassMode::Hybrid), mode(S::Live, GlassMode::Live), mode(S::Solid, GlassMode::Solid)];
            p.choice(ui, g, 0, S::Background, "glass", 300.0, modes);
            p.hint(
                ui,
                match c.glass.mode {
                    GlassMode::Hybrid => S::HybridHint,
                    GlassMode::Live => S::LiveHint,
                    GlassMode::Solid => S::SolidHint,
                },
            );
            let g = p.group(ui, 2);
            let on = |v: f32| Action::Set("glass.hollow", Setting::Number(v));
            p.slide(ui, g, 1, S::Hollow, unit(c.glass.hollow), pct(c.glass.hollow), on);
            let who = [(S::Off, Mirror::Off), (S::ControlCenter, Mirror::Control), (S::Everywhere, Mirror::All)];
            let who = who.map(|(s, v)| (s, c.glass.mirror == v, text("glass.mirror", v.key()))).to_vec();
            p.choice(ui, g, 0, S::PointerMirror, "mirror", 372.0, who);
            p.hint(ui, S::PointerMirrorHint);
        }
        Spot::Windows => p.hint(ui, S::WindowsHint),
        Spot::Bar if ui.t.bar_shape == BarShape::Clear => p.hint(ui, S::BarGlassHint),
        _ => p.hint(ui, S::FollowsHint),
    }
}

fn music(ui: &mut Ui, p: &mut Page, c: &Config) {
    let b = &c.bar;
    let g = p.group(ui, 2);
    for (i, label, key, path, now) in
        [(0, S::IslandShut, "island", "bar.island", b.island), (1, S::IslandOpen, "island-open", "bar.island_open", b.island_open)]
    {
        let look = |s, v: Island| (s, now == v, text(path, v.key()));
        let looks = vec![look(S::Black, Island::Black), look(S::Glass, Island::Glass), look(S::IslandCover, Island::Cover)];
        p.choice(ui, g, i, label, key, 270.0, looks);
    }
    let g = p.group(ui, 4);
    let rows = [
        (S::IslandHover, "bar.island_hover", b.island_hover),
        (S::IslandTitle, "bar.island_title", b.island_title),
        (S::IslandSound, "bar.island_sound", b.island_sound),
        (S::IslandOthers, "bar.island_others", b.island_others),
    ];
    for (i, (label, path, on)) in rows.into_iter().enumerate() {
        p.switch(ui, g, i, label, on, Action::Set(path, Setting::Flag(!on)));
    }
    p.hint(ui, if b.center.contains(&Module::Media) { S::MusicHint } else { S::MusicAway });
    p.link(ui, S::MusicGlass, Action::GlassAt(Spot::Music));
}

fn dock(ui: &mut Ui, p: &mut Page, c: &Config) {
    let t = ui.t;
    let (size, mag) = (t.icon_size, t.magnification);
    let zoom = mag > 1.0;
    let g = p.group(ui, if zoom { 3 } else { 2 });
    p.slide(ui, g, 0, S::IconSize, Range { value: size, min: 24.0, max: 96.0 }, format!("{size:.0}"), |v| {
        Action::Set("dock.icon_size", Setting::Number(v.round()))
    });
    p.switch(ui, g, 1, S::ZoomOnHover, zoom, Action::Set("dock.magnification", Setting::Number(if zoom { 1.0 } else { 1.5 })));
    if zoom {
        p.slide(ui, g, 2, S::Magnification, Range { value: mag, min: 1.0, max: 2.2 }, format!("{:.0} %", mag * 100.0), |v| {
            Action::Set("dock.magnification", Setting::Number((v * 20.0).round() / 20.0))
        });
    }
    let g = p.group(ui, 2);
    icon_look(ui, p, g, 0);
    let vis = |s, v: Visibility| (s, c.dock.visibility == v, text("dock.visibility", v.key()));
    p.choice(
        ui,
        g,
        1,
        S::Visibility,
        "visibility",
        350.0,
        vec![
            vis(S::Smart, Visibility::Smart),
            vis(S::Always, Visibility::Always),
            vis(S::Overlay, Visibility::Overlay),
            vis(S::AutoHide, Visibility::AutoHide),
        ],
    );
    let g = p.group(ui, 2);
    let edge = |s, v: Edge| (s, c.dock.position == v, text("dock.position", v.key()));
    let edges = vec![edge(S::EdgeBottom, Edge::Bottom), edge(S::EdgeLeft, Edge::Left), edge(S::EdgeRight, Edge::Right)];
    p.choice(ui, g, 0, S::Position, "position", 270.0, edges);
    p.choice(ui, g, 1, S::ScreensLabel, "dock-screens", 200.0, screens("dock.screens", c.dock.screens));
    let g = p.group(ui, 4);
    p.switch(ui, g, 3, S::ShowLauncher, c.dock.launcher, Action::Set("dock.launcher", Setting::Flag(!c.dock.launcher)));
    p.switch(ui, g, 0, S::ShowDock, c.dock.enabled, Action::Set("dock.enabled", Setting::Flag(!c.dock.enabled)));
    p.switch(ui, g, 1, S::Labels, c.dock.labels, Action::Set("dock.labels", Setting::Flag(!c.dock.labels)));
    p.switch(ui, g, 2, S::ShowTrash, c.dock.trash, Action::Set("dock.trash", Setting::Flag(!c.dock.trash)));
}

fn screens(path: &'static str, now: Screens) -> Vec<(S, bool, Action)> {
    [(S::ScreenAll, Screens::All), (S::ScreenPrimary, Screens::Primary)].map(|(s, v)| (s, now == v, text(path, v.key()))).to_vec()
}

fn desktop(ui: &mut Ui, p: &mut Page, c: &Config) {
    let g = p.group(ui, 2);
    let icons = |s, v: DeskIcons| (s, c.desktop.icons == v, text("desktop.icons", v.key()));
    let all = vec![icons(S::DeskWindows, DeskIcons::Windows), icons(S::DeskOwn, DeskIcons::Own), icons(S::DeskNone, DeskIcons::None)];
    p.choice(ui, g, 1, S::DeskIcons, "desk-icons", 300.0, all);
    show_widgets(ui, p, g, c);
    p.hint(ui, S::DeskHint);
    p.link(ui, S::ResetPlaces, Action::TidyDesk);
    p.link(ui, S::ChooseWidgets, Action::Tab(Tab::Widgets));
}

fn show_widgets(ui: &mut Ui, p: &Page, g: Rect, c: &Config) {
    p.switch(ui, g, 0, S::ShowWidgets, c.widgets.enabled, Action::Set("widgets.enabled", Setting::Flag(!c.widgets.enabled)));
}

fn widget(w: Widget) -> (Glyph, S) {
    match w {
        Widget::Clock => (Glyph::Digits, S::WidgetClock),
        Widget::Calendar => (Glyph::Calendar, S::WidgetCalendar),
        Widget::System => (Glyph::Processor, S::WidgetSystem),
        Widget::Dial => (Glyph::Clock, S::WidgetDial),
        Widget::Weather => (Glyph::SunCloud, S::WidgetWeather),
        Widget::Media => (Glyph::Music, S::WidgetMedia),
        Widget::World => (Glyph::Globe, S::WidgetWorld),
        Widget::Sun => (Glyph::Sun, S::WidgetSun),
        Widget::Network => (Glyph::Wifi3, S::WidgetNetwork),
        Widget::Disks => (Glyph::Disk, S::WidgetDisks),
        Widget::Date => (Glyph::Note, S::WidgetDate),
        Widget::Memory => (Glyph::Memory, S::Memory),
    }
}

/// One widget at a time: all of them to choose from, the one that was chosen as it is on the desktop, and what can be set about it.
fn widgets(ui: &mut Ui, p: &mut Page, c: &Config, m: &Model, now: Widget, edit: Option<&(Written, Field)>) {
    const ACROSS: usize = 6;
    const TALL: f32 = 50.0;
    let t = ui.t;
    if !c.widgets.enabled {
        let g = p.group(ui, 1);
        show_widgets(ui, p, g, c);
    }
    let step = p.a.w / ACROSS as f32;
    for (i, w) in Widget::ALL.iter().enumerate() {
        let r = Rect::new(p.a.x + (i % ACROSS) as f32 * step, p.y + (i / ACROSS) as f32 * (TALL + 4.0), step - 4.0, TALL);
        let ((glyph, name), on) = (widget(*w), *w == now);
        let (nid, label) = (id(("widget", i)), ui.tr(name));
        let touch = ui.node(Node {
            id: nid,
            rect: r,
            role: Role::Choice,
            label: label.into(),
            action: Some(Action::TuneWidget(*w)),
            alt: None,
            checked: Some(on),
            range: None,
        });
        if on {
            ui.d.fill(r, 12.0, t.press);
        }
        ui.wash(r, 12.0, touch, t.text);
        let there = c.widgets.items.contains(w);
        let ink = if on || there { t.text } else { t.text_dim.fade(0.75) };
        ui.d.glyph(glyph, Rect::new(r.x + (r.w - 19.0) * 0.5, r.y + 8.0, 19.0, 19.0), ink);
        ui.d.text(label, CAPTION, Rect::new(r.x + 3.0, r.y + 30.0, r.w - 6.0, 15.0), Align::Center, ink);
        if there {
            // It is on the desktop.
            ui.d.fill(Rect::new(r.right() - 13.0, r.y + 8.0, 5.0, 5.0), 2.5, t.accent);
        }
        ui.focus_ring(nid, r, 12.0);
    }
    p.y += Widget::ALL.len().div_ceil(ACROSS) as f32 * (TALL + 4.0) + 8.0;

    // As it is on the desktop, on the same glass. Nothing in it answers, but for what asks for a city.
    let (w, h) = super::widgets::size(now);
    let beside = Rect::new(p.a.right() - 128.0, p.y, 128.0, h);
    let own = ui.nodes.len();
    super::widgets::draw(ui, Rect::new(p.a.x + (beside.x - 14.0 - p.a.x - w) * 0.5, p.y, w, h), now, m);
    let mut shown = ui.nodes.split_off(own);
    shown.retain(|n| n.action == Some(Action::EditCity));
    ui.nodes.extend(shown);
    let (label, on) = (ui.tr(S::OnDesktop), c.widgets.items.contains(&now));
    ui.d.text(label, BODY_MEDIUM, Rect::new(beside.x, beside.y + 50.0, beside.w, 20.0), Align::Center, t.text);
    ui.toggle(id("on-desktop"), Rect::new(beside.x + (beside.w - 42.0) * 0.5, beside.y + 78.0, 42.0, 24.0), label, on, Action::Widget(now));
    p.y += h + 14.0;

    let usual = WidgetLook::default();
    let look = c.widgets.looks.get(&now).unwrap_or(&usual);
    let ground = look.ground(now);
    let coloured = ground == Ground::Color;
    // What has something that stands out.
    let marked = !matches!(now, Widget::Weather | Widget::Sun | Widget::World | Widget::Media);
    let sky = matches!(now, Widget::Weather | Widget::Sun);
    let own = Color::parse(&look.color).is_none();
    // How strong a cover is, is its own business.
    let strong = coloured && !(now == Widget::Media && own);
    let g = p.group(ui, 1 + coloured as usize + strong as usize + marked as usize + sky as usize);
    let name = match now {
        _ if sky => S::GroundSky,
        Widget::Media => S::IslandCover,
        _ => S::GroundColor,
    };
    let of = |s, v: Ground| (s, ground == v, Action::Dress("ground", Setting::Text(v.key().into())));
    let grounds = vec![
        of(S::GroundGlass, Ground::Glass),
        of(if own { name } else { S::GroundColor }, Ground::Color),
        of(S::GroundNone, Ground::None),
    ];
    p.choice(ui, g, 0, S::WidgetGround, "widget-ground", 300.0, grounds);
    let mut row = 1;
    let auto = t.accent;
    if coloured {
        p.colors(ui, g, row, S::WidgetColor, &look.color, auto, |v| Action::Dress("color", Setting::Text(v.into())));
        row += 1;
    }
    if strong {
        let k = look.strength;
        p.slide(ui, g, row, S::MusicStrength, Range { value: k, min: 0.1, max: 1.0 }, pct(k), |v| {
            Action::Dress("strength", Setting::Number(v))
        });
        row += 1;
    }
    if marked {
        p.colors(ui, g, row, S::Accent, &look.accent, auto, |v| Action::Dress("accent", Setting::Text(v.into())));
        row += 1;
    }
    if sky {
        let writing = edit.filter(|e| e.0 == Written::City).map(|e| &e.1);
        p.field(ui, (g, row), S::City, &c.weather.city, S::CityNone, writing, Action::EditCity);
    }
    // There is no room for them and for the switch above.
    if now == Widget::World && c.widgets.enabled {
        let l = ui.lang;
        let shown = &c.widgets.cities[..c.widgets.cities.len().min(4)];
        let cities = City::ALL.iter().map(|k| (k.name(l), shown.contains(k), Action::City(*k))).collect();
        let title = ui.tr(S::Cities);
        p.pills(ui, title, cities);
    }
}

fn bar(ui: &mut Ui, p: &mut Page, c: &Config, m: &Model) {
    let g = p.group(ui, 6);
    let (cpu, gpu) = (c.monitor.cpu_temperature, c.monitor.gpu_temperature);
    // Nobody reads it yet: this switch is where one looks for it, so it asks.
    let unread = m.stats.cpu_heat.is_none() && m.stats.cpu_own == Some(false);
    let turn = if unread { Action::OwnHeat(true) } else { Action::Set("monitor.cpu_temperature", Setting::Flag(!cpu)) };
    p.switch(ui, g, 4, S::ShowCpuHeat, cpu && !unread, turn);
    p.switch(ui, g, 5, S::ShowGpuHeat, gpu, Action::Set("monitor.gpu_temperature", Setting::Flag(!gpu)));
    p.switch(ui, g, 3, S::BarSolid, c.bar.solid, Action::Set("bar.solid", Setting::Flag(!c.bar.solid)));
    p.switch(ui, g, 0, S::ShowBar, c.bar.enabled, Action::Set("bar.enabled", Setting::Flag(!c.bar.enabled)));
    p.switch(ui, g, 1, S::HideTaskbar, c.bar.hide_taskbar, Action::Set("bar.hide_taskbar", Setting::Flag(!c.bar.hide_taskbar)));
    let h = ui.t.bar_height;
    p.slide(ui, g, 2, S::BarHeight, Range { value: h, min: 22.0, max: 48.0 }, format!("{h:.0}"), |v| {
        Action::Set("bar.height", Setting::Number(v.round()))
    });
    let g = p.group(ui, 3);
    bar_shape(ui, p, g, 0, S::Shape, c);
    p.choice(ui, g, 1, S::ScreensLabel, "bar-screens", 200.0, screens("bar.screens", c.bar.screens));
    let wide = |s, v: Wide| (s, c.bar.ultrawide == v, text("bar.ultrawide", v.key()));
    p.choice(ui, g, 2, S::Ultrawide, "ultrawide", 230.0, vec![wide(S::WideEdges, Wide::Edges), wide(S::WideCenter, Wide::Center)]);
    let pieces: Vec<Module> = Module::ALL.iter().copied().filter(|m| !matches!(m, Module::Logo | Module::App | Module::Menus)).collect();
    let shown = |k: &Module| [&c.bar.left, &c.bar.center, &c.bar.right].iter().any(|l| l.contains(k));
    let g = p.group(ui, pieces.len().div_ceil(PER_ROW));
    let (r, _) = p.row(ui, g, 0, S::BarPieces, PER_ROW as f32 * (TILE + 4.0));
    for (i, k) in pieces.iter().enumerate() {
        let cell = cell(r, i);
        let (glyph, name) = piece(*k);
        let on = shown(k);
        let label = ui.tr(name);
        chip(ui, id(("piece", k.key())), cell, label, on, Action::Piece(*k), |ui, r, ink| ui.d.glyph(glyph, r, ink));
    }
    // Two icons of the same program go together.
    let mut icons: Vec<&TrayIcon> = Vec::new();
    for t in &m.bar.tray {
        if icons.iter().all(|o| o.program != t.program) {
            icons.push(t);
        }
    }
    if !icons.is_empty() {
        let g = p.group(ui, icons.len().div_ceil(PER_ROW));
        let (r, _) = p.row(ui, g, 0, S::AppIcons, PER_ROW as f32 * (TILE + 4.0));
        for (i, t) in icons.into_iter().enumerate() {
            let action = Action::TrayShow(t.program.clone(), !t.shown);
            let opacity = if t.shown { 1.0 } else { 0.5 };
            chip(ui, id(("app-icon", &t.program)), cell(r, i), t.label(), t.shown, action, |ui, r, _| {
                let ink = ui.t.text;
                super::tray_icon(ui, t, r.inset(1.0), ink, opacity)
            });
        }
    }
    let hint = ui.tr(S::DragHint);
    let h = ui.d.paragraph(hint, CAPTION, p.a.x + 14.0, p.y - 4.0, p.a.w - 28.0, ui.t.text_dim);
    ui.label(id("drag-hint"), Rect::new(p.a.x, p.y, p.a.w, h), hint.into());
    p.y += h + 8.0;
}

fn notices(ui: &mut Ui, p: &mut Page, c: &Config, denied: bool) {
    let n = &c.notifications;
    let g = p.group(ui, 2 + n.bubbles as usize);
    p.switch(ui, g, 1 + n.bubbles as usize, S::CallCard, n.calls, Action::Set("notifications.calls", Setting::Flag(!n.calls)));
    p.switch(ui, g, 0, S::GlassNotices, n.bubbles, Action::Set("notifications.bubbles", Setting::Flag(!n.bubbles)));
    if n.bubbles {
        p.switch(ui, g, 1, S::NoticesInGames, n.games, Action::Set("notifications.games", Setting::Flag(!n.games)));
    }
    let hint = match (denied, n.bubbles) {
        (true, _) => S::NoticesDenied,
        (_, true) => S::GlassNoticesHint,
        _ => S::PlainNoticesHint,
    };
    p.hint(ui, hint);
    p.link(ui, S::Notifications, Action::System(SystemOp::Notifications));
}

const PER_ROW: usize = 9;
const TILE: f32 = 30.0;

fn cell(r: Rect, i: usize) -> Rect {
    let x = r.x + (i % PER_ROW) as f32 * (TILE + 4.0) + 4.0;
    Rect::new(x, r.y + (i / PER_ROW) as f32 * ROW + (ROW - TILE) * 0.5, TILE, TILE)
}

/// A small tile that is lit when what it shows is in the bar.
fn chip(ui: &mut Ui, nid: Id, r: Rect, label: &str, on: bool, action: Action, picture: impl FnOnce(&mut Ui, Rect, Color)) {
    let touch = ui.node(Node {
        id: nid,
        rect: r,
        role: Role::Toggle,
        label: label.into(),
        action: Some(action),
        alt: None,
        checked: Some(on),
        range: None,
    });
    if on {
        ui.d.fill(r, 9.0, ui.t.accent.alpha(0.30));
        ui.d.stroke(r, 9.0, 1.2, ui.t.accent.alpha(0.85));
    }
    ui.wash(r, 9.0, touch, ui.t.text);
    let ink = if on { ui.t.text } else { ui.t.text_dim };
    picture(ui, r.inset(6.0), ink);
    ui.focus_ring(nid, r, 9.0);
}

fn piece(k: Module) -> (Glyph, S) {
    match k {
        Module::Logo | Module::App | Module::Menus => (Glyph::Mark, S::MenuBar),
        Module::Tray => (Glyph::Chevrons, S::HiddenIcons),
        Module::Cpu => (Glyph::Processor, S::Processor),
        Module::Memory => (Glyph::Memory, S::Memory),
        Module::Gpu => (Glyph::Graphics, S::Graphics),
        Module::Pads => (Glyph::Gamepad, S::Gamepads),
        Module::Phone => (Glyph::Phone, S::Phone),
        Module::Media => (Glyph::Music, S::NowPlaying),
        Module::Volume => (Glyph::Speaker3, S::Volume),
        Module::Network => (Glyph::Wifi3, S::Network),
        Module::Battery => (Glyph::Bolt, S::Battery),
        Module::Input => (Glyph::Note, S::InputLanguage),
        Module::Search => (Glyph::Search, S::Search),
        Module::Notices => (Glyph::Bell, S::Notices),
        Module::Control => (Glyph::Control, S::ControlCenter),
        Module::Clock => (Glyph::BarShape, S::Clock),
    }
}

/// What other programs and services bring.
fn plugins(ui: &mut Ui, p: &mut Page, c: &Config, m: &Model, edit: Option<&(Written, Field)>) {
    let on = c.plugins.prism;
    let g = p.group(ui, 1);
    p.switch(ui, g, 0, S::Prism, on, Action::Set("plugins.prism", Setting::Flag(!on)));
    p.hint(ui, if m.prism { S::PrismHint } else { S::PrismMissing });
    let on = c.plugins.pterodactyl;
    let g = p.group(ui, 1);
    p.switch(ui, g, 0, S::Pterodactyl, on, Action::Set("plugins.pterodactyl", Setting::Flag(!on)));
    p.hint(ui, S::PteroHint);
    if let Some(state) = m.firefox {
        let on = state == State::On;
        let g = p.group(ui, 1);
        p.button(ui, (g, 0), S::Firefox, if on { S::TakeOff } else { S::Apply }, Action::Firefox(!on));
        p.hint(
            ui,
            match state {
                _ if m.firefox_failed => S::FirefoxFailed,
                State::On => S::FirefoxOn,
                State::Leaving => S::FirefoxLeaving,
                State::Off => S::FirefoxHint,
            },
        );
    }
    if let Some(state) = m.discord {
        let on = state == discord::State::On;
        let (does, what) = match (on, m.discord_waits) {
            (true, _) => (S::TakeOff, Dress::Off),
            (_, None) => (S::Apply, Dress::Warn),
            (_, Some(Wait::Warned)) => (S::ApplyAnyway, Dress::On),
            // Already warned.
            _ => (S::Apply, Dress::On),
        };
        let g = p.group(ui, 1);
        p.button(ui, (g, 0), S::Discord, does, Action::Discord(what));
        p.hint(
            ui,
            match m.discord_waits {
                Some(Wait::Warned) => S::DiscordWarning,
                Some(Wait::Vencord) => S::DiscordVencord,
                Some(Wait::Running) => S::DiscordRunning,
                Some(Wait::Failed) => S::DiscordFailed,
                None if on => S::DiscordOn,
                None => S::DiscordHint,
            },
        );
    }
    if let Some(state) = m.steam {
        let on = state == steam::State::On;
        let (does, what) = match (on, m.steam_waits) {
            (true, _) => (S::TakeOff, Dress::Off),
            (_, None) => (S::Apply, Dress::Warn),
            (_, Some(steam::Wait::Warned)) => (S::ApplyAnyway, Dress::On),
            // Already warned.
            _ => (S::Apply, Dress::On),
        };
        let g = p.group(ui, 1);
        p.button(ui, (g, 0), S::Steam, does, Action::Steam(what));
        p.hint(
            ui,
            match m.steam_waits {
                Some(steam::Wait::Warned) => S::SteamWarning,
                Some(steam::Wait::Missing) => S::SteamMissing,
                Some(steam::Wait::Choose) => S::SteamChoose,
                Some(steam::Wait::Running) => S::SteamRunning,
                Some(steam::Wait::Failed) => S::SteamFailed,
                None if on => S::SteamOn,
                None => S::SteamHint,
            },
        );
    }
    if let Some(on) = m.stats.cpu_own {
        let g = p.group(ui, 1);
        p.switch(ui, g, 0, S::OwnHeat, on, Action::OwnHeat(!on));
        p.hint(ui, S::OwnHeatHint);
    }
    let o = &m.outlook;
    if o.offered {
        let g = p.group(ui, 1);
        let does = match (o.asking, o.on) {
            (true, _) => S::Cancel,
            (_, true) => S::SignOut,
            _ => S::SignIn,
        };
        p.button(ui, (g, 0), S::Outlook, does, Action::Outlook(!o.asking && !o.on));
        p.hint(
            ui,
            match o.trouble {
                _ if o.asking => S::OutlookAsking,
                Some(Trouble::Approval) => S::OutlookApproval,
                Some(Trouble::Again) => S::OutlookAgain,
                Some(Trouble::Offline) if o.on => S::OutlookOffline,
                Some(Trouble::Refused | Trouble::Offline) => S::OutlookRefused,
                Some(Trouble::Failed) => S::AgendaFailed,
                None if o.on => S::OutlookOn,
                None => S::OutlookHint,
            },
        );
    }
    let g = p.group(ui, 1);
    let writing = edit.filter(|e| e.0 == Written::Agenda).map(|e| &e.1);
    // Whoever reads it over a shoulder could read the calendar: only where it comes from.
    let from = c.calendar.address.split('/').nth(2).unwrap_or(&c.calendar.address);
    let shown = if from.is_empty() { String::new() } else { format!("{from}/…") };
    p.field(ui, (g, 0), S::Agenda, &shown, S::AgendaNone, writing, Action::EditAgenda);
    p.hint(ui, S::AgendaHint);
    if m.agenda.failed {
        p.hint(ui, S::AgendaFailed);
    }
    p.link(ui, S::OpenAgenda, Action::Open("https://calendar.google.com/calendar/r".into()));
}

fn updates(ui: &mut Ui, p: &mut Page, c: &Config, m: &Model) {
    let g = p.group(ui, 3);
    let (r, _) = p.row(ui, g, 0, S::VersionLabel, 200.0);
    ui.d.text(env!("CARGO_PKG_VERSION"), BODY_MEDIUM, r, Align::Right, ui.t.text);
    ui.label(id("version"), r, env!("CARGO_PKG_VERSION").into());
    let mode = c.updates.mode;
    let o = [(S::NewAuto, Upgrade::Auto), (S::NewNotify, Upgrade::Notify), (S::NewOff, Upgrade::Off)];
    let o = o.map(|(s, v)| (s, mode == v, text("updates.mode", v.key()))).to_vec();
    p.choice(ui, g, 1, S::WhenNew, "updates", 300.0, o);
    let (s, v) = match &m.update {
        Update::Unknown => (S::UpNever, ""),
        Update::Built => (S::UpBuilt, ""),
        Update::Looking => (S::UpLooking, ""),
        Update::Latest => (S::UpLatest, ""),
        Update::Silent => (S::UpSilent, ""),
        Update::Ready(v) => (S::UpReady, &v[..]),
        Update::Broken(v) => (S::UpBroken, &v[..]),
        Update::Missed(v) => (S::UpMissed, &v[..]),
    };
    let ready = matches!(m.update, Update::Ready(_) | Update::Missed(_));
    let said = ui.tr(s).replace("{}", v);
    let r = Rect::new(g.x + 14.0, g.y + 2.0 * ROW, g.w - 28.0, ROW);
    let usable = !matches!(m.update, Update::Built | Update::Looking);
    if usable {
        let does = if ready { S::InstallNow } else { S::LookNow };
        p.does(ui, r, does, if ready { Action::InstallUpdate } else { Action::LookForUpdate });
    }
    ui.d.text(&said, BODY, Rect { w: r.w - if usable { 130.0 } else { 0.0 }, ..r }, Align::Left, ui.t.text);
    ui.label(id("update"), r, said);
    let hint = match mode {
        Upgrade::Auto => S::UpAutoHint,
        Upgrade::Notify => S::UpNotifyHint,
        Upgrade::Off => S::UpOffHint,
    };
    p.hint(ui, hint);
    p.link(ui, S::WhatIsNew, Action::Open(crate::sys::update::PAGE.into()));
}

fn snow(ui: &mut Ui, p: &mut Page, c: &Config) {
    let s = &c.snow;
    let g = p.group(ui, 1);
    p.switch(ui, g, 0, S::LetItSnow, s.enabled, Action::Set("snow.enabled", Setting::Flag(!s.enabled)));
    let g = p.group(ui, 4);
    p.slide(ui, g, 0, S::SnowAmount, Range { value: s.amount, min: 0.1, max: 2.0 }, pct(s.amount), |v| near("snow.amount", v));
    p.slide(ui, g, 1, S::SnowSize, Range { value: s.size, min: 0.5, max: 2.0 }, pct(s.size), |v| near("snow.size", v));
    p.slide(ui, g, 2, S::SnowWind, Range { value: s.wind, min: -1.0, max: 1.0 }, pct(s.wind), |v| near("snow.wind", v));
    p.slide(ui, g, 3, S::SnowDepth, unit(s.depth), pct(s.depth), |v| near("snow.depth", v));
    let g = p.group(ui, 2);
    p.switch(ui, g, 0, S::SnowPlay, s.play, Action::Set("snow.play", Setting::Flag(!s.play)));
    p.choice(ui, g, 1, S::ScreensLabel, "snow-screens", 200.0, screens("snow.screens", s.screens));
    p.hint(ui, S::SnowHint);
    if s.enabled {
        p.link(ui, S::SweepSnow, Action::Sweep);
    }
}

/// In steps of a twentieth: nobody can tell less apart.
fn near(path: &'static str, v: f32) -> Action {
    Action::Set(path, Setting::Number((v * 20.0).round() / 20.0))
}

fn launcher(ui: &mut Ui, p: &mut Page, c: &Config) {
    let l = &c.launcher;
    let rows = [
        (S::WindowsKey, l.windows_key, "launcher.windows_key"),
        (S::RecentApps, l.recent, "launcher.recent"),
        (S::PowerButtons, l.buttons, "launcher.buttons"),
        (S::FindActions, l.commands, "launcher.commands"),
        (S::FindSums, l.sums, "launcher.sums"),
        (S::FindFiles, l.files, "launcher.files"),
    ];
    let g = p.group(ui, rows.len());
    for (i, (s, on, path)) in rows.into_iter().enumerate() {
        p.switch(ui, g, i, s, on, Action::Set(path, Setting::Flag(!on)));
    }
    let title = ui.tr(S::WebEngine);
    let none = ui.tr(S::NoEngine);
    let engines =
        Engine::ALL.iter().map(|e| (if *e == Engine::None { none } else { e.name() }, l.web == *e, text("launcher.web", e.key())));
    p.pills(ui, title, engines.collect());
    // How one leaves, from there or from the menu.
    let w = &c.power;
    let asks = w.confirm != Confirm::Never;
    let g = p.group(ui, if asks { 3 } else { 1 });
    let o = [(S::AskScreen, Confirm::Screen), (S::AskClick, Confirm::Click), (S::AskNever, Confirm::Never)];
    let o = o.map(|(s, v)| (s, w.confirm == v, text("power.confirm", v.key()))).to_vec();
    p.choice(ui, g, 0, S::AskBefore, "confirm", 330.0, o);
    if asks {
        let (r, _) = p.row(ui, g, 1, S::GoesBy, 330.0);
        let never = ui.tr(S::GoesNever);
        let o = [(0, never), (10, "10 s"), (30, "30 s"), (60, "60 s")];
        let o = o.map(|(n, s)| (s, w.countdown == n, Action::Set("power.countdown", Setting::Whole(n))));
        ui.segmented("countdown", r.inset_xy(0.0, 8.0), &o, p.thumbs);
        p.switch(ui, g, 2, S::AskForSleep, w.sleep, Action::Set("power.sleep", Setting::Flag(!w.sleep)));
        p.hint(ui, S::AskHint);
    }
}

fn general(ui: &mut Ui, p: &mut Page, c: &Config, m: &Model) {
    let switcher = c.apps.switcher;
    // One more row while Alt+Tab is ours.
    let n = usize::from(switcher);
    let g = p.group(ui, 8 + n);
    p.switch(ui, g, 7 + n, S::AppMenus, c.bar.app_menus, Action::Set("bar.app_menus", Setting::Flag(!c.bar.app_menus)));
    p.switch(ui, g, 6 + n, S::MergeTitles, c.bar.merge_titles, Action::Set("bar.merge_titles", Setting::Flag(!c.bar.merge_titles)));
    let folders = c.apps.files;
    p.switch(ui, g, 5 + n, S::FoldersInOwn, folders, Action::Set("apps.files", Setting::Flag(!folders)));
    let menu = c.apps.title_menu;
    p.switch(ui, g, 4 + n, S::TitleMenu, menu, Action::Set("apps.title_menu", Setting::Flag(!menu)));
    p.switch(ui, g, 3, S::OwnSwitcher, switcher, Action::Set("apps.switcher", Setting::Flag(!switcher)));
    if switcher {
        let o = [(S::PlacePrimary, Place::Primary), (S::PlacePointer, Place::Pointer)];
        let o = o.map(|(s, v)| (s, c.apps.switcher_screen == v, text("apps.switcher_screen", v.key()))).to_vec();
        p.choice(ui, g, 4, S::SwitcherScreen, "switcher-screen", 300.0, o);
    }
    let own = c.apps.task_manager;
    p.switch(ui, g, 2, S::OwnTaskManager, own, Action::Set("apps.task_manager", Setting::Flag(!own)));
    p.switch(ui, g, 0, S::StartWithWindows, m.autostart, Action::Autostart(!m.autostart));
    let (r, _) = p.row(ui, g, 1, S::Language, 270.0);
    let o = [("auto", "Auto"), ("fr", "Français"), ("en", "English")].map(|(k, s)| (s, c.language == k, text("language", k)));
    ui.segmented("language", r.inset_xy(0.0, 8.0), &o, p.thumbs);
    if let Some(e) = &m.config_error {
        let title = ui.tr(S::ConfigError);
        ui.d.text(title, BODY_MEDIUM, Rect::new(p.a.x + 2.0, p.y, p.a.w, 22.0), Align::Left, Color::hex(0xff6a4d));
        let h = ui.d.paragraph(e, CAPTION, p.a.x + 2.0, p.y + 24.0, p.a.w - 4.0, ui.t.text_dim);
        ui.label(id("config-error"), Rect::new(p.a.x, p.y, p.a.w, 24.0 + h), format!("{title}: {e}"));
        p.y += 34.0 + h;
    }
    p.link(ui, S::OpenConfig, Action::OpenConfig);
    p.link(ui, S::ProbeMenu, Action::OpenProbe);
    p.link(ui, S::Quit, Action::Quit);
}

#[cfg(test)]
mod tests {
    use oedess_core::style::System;
    use oedess_core::text::Lang;

    use super::*;
    use crate::gfx::draw::Target;
    use crate::paint::{Env, Painter};
    use crate::ui::{Fades, Input};

    #[test]
    fn whatever_a_widget_is_made_of_its_page_holds_it() {
        let mut p = Painter::new("Segoe UI", 1.0).unwrap();
        let size = size();
        let tex = p.gfx.texture(size.0 as u32, size.1 as u32, None, true).unwrap();
        let rtv = tex.rtv.clone().unwrap();
        let m = Model::default();
        let page = Rect::new(MARGIN, MARGIN, WIDTH, HEIGHT);
        for (w, enabled) in Widget::ALL.iter().flat_map(|w| [(*w, true), (*w, false)]) {
            for (lang, ground) in [Lang::Fr, Lang::En].into_iter().flat_map(|l| Ground::ALL.iter().map(move |g| (l, *g))) {
                let mut c = Config::default();
                c.widgets.enabled = enabled;
                c.widgets.looks.insert(w, WidgetLook { ground: Some(ground), color: "#ff5a5f".into(), ..Default::default() });
                let theme = Theme::resolve(&c, &System::default());
                let mut v = SettingsView { reveal: Reveal::done(), tab: Tab::Widgets, widget: w, ..Default::default() };
                let (input, mut fades) = (Input::default(), Fades::default());
                let target = Target { rtv: &rtv, size, origin: (0.0, 0.0), scale: 1.0, clear: true, backdrop: [0.0; 4] };
                let env = Env {
                    backdrop: None,
                    theme: &theme,
                    lang,
                    input: &input,
                    fades: &mut fades,
                    dt: 1.0,
                    still: true,
                    lamp: false,
                    picture: 0.0,
                };
                let nodes = p.paint(&target, env, |ui| v.draw(ui, &c, &m)).unwrap().nodes;
                let mut seen = std::collections::HashSet::new();
                for n in &nodes {
                    let r = n.rect;
                    assert!(seen.insert(n.id), "{w:?}: two of {n:?}");
                    let inside = r.x >= page.x && r.right() <= page.right() && r.y >= page.y && r.bottom() <= page.bottom();
                    assert!(inside, "{w:?} {ground:?} {lang:?}: {n:?}");
                }
                assert!(nodes.iter().any(|n| n.action == Some(Action::Widget(w))));
                assert_eq!(nodes.iter().filter(|n| matches!(n.action, Some(Action::Dress("ground", _)))).count(), 3);
            }
        }
    }
}
