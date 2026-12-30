use oedess_core::config::Shape;
use oedess_core::geom::Rect;
use oedess_core::text::{Lang, S};
use oedess_core::tiling::Tile;
use oedess_core::update::{self, Version};

use super::{MARGIN, Reveal};
use crate::gfx::draw::{Align, Draw};
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, MenuKind, PanelKind, Setting, SystemOp, WindowOp};
use crate::ui::{BODY, CAPTION, Node, Role, Ui, id};

const ROW: f32 = 28.0;
const RULE: f32 = 11.0;
const PAD: f32 = 7.0;

#[derive(Clone, Debug)]
pub struct Entry {
    pub label: String,
    pub hint: String,
    pub action: Option<Action>,
    pub checked: bool,
    /// Asks for a second click before doing it.
    pub confirm: bool,
    /// Greyed entries are shown, but do nothing.
    pub enabled: bool,
    /// Leads to another list.
    pub submenu: bool,
    /// Leads back to the list this one came from.
    pub back: bool,
}

/// What decides which window commands make sense.
#[derive(Clone, Copy, Default)]
pub struct Space {
    pub wide: bool,
    pub screens: usize,
    /// The window already stays above the others.
    pub on_top: bool,
    /// The bar is made of islands.
    pub islands: bool,
    /// Shutting down wants a second click there, rather than the whole screen.
    pub twice: bool,
    /// A newer version waits to be put in place.
    pub update: Option<Version>,
}

impl Entry {
    pub fn new(label: impl Into<String>, hint: impl Into<String>, action: Action) -> Self {
        Self { label: label.into(), hint: hint.into(), action: Some(action), enabled: true, ..Self::rule() }
    }

    pub fn rule() -> Self {
        Self {
            label: String::new(),
            hint: String::new(),
            action: None,
            checked: false,
            confirm: false,
            enabled: false,
            submenu: false,
            back: false,
        }
    }

    pub fn is_rule(&self) -> bool {
        self.action.is_none()
    }

    pub fn enabled(self, enabled: bool) -> Self {
        Self { enabled, ..self }
    }

    pub fn submenu(self, submenu: bool) -> Self {
        Self { submenu, ..self }
    }

    pub fn back(self) -> Self {
        Self { back: true, ..self }
    }

    pub fn checked(self, checked: bool) -> Self {
        Self { checked, ..self }
    }

    pub fn confirm(self) -> Self {
        Self { confirm: true, ..self }
    }

    fn height(&self) -> f32 {
        if self.is_rule() { RULE } else { ROW }
    }
}

// Virtual-key codes, spelled out here so that views stay free of Windows types.
const CTRL: u16 = 0x11;
const F11: u16 = 0x7a;
const PLUS: u16 = 0x6b;
const MINUS: u16 = 0x6d;

pub fn entries(kind: MenuKind, l: Lang, space: Space) -> Vec<Entry> {
    let keys = |s: S, hint, k: &'static [u16]| Entry::new(s.get(l), hint, Action::Keys(k));
    let win = |s: S, op| Entry::new(s.get(l), "", Action::Window(op));
    let sys = |s: S, op| Entry::new(s.get(l), "", Action::System(op));
    let out = |s: S, op| if space.twice { sys(s, op).confirm() } else { Entry::new(s.get(l), "", Action::Power(op)) };
    match kind {
        MenuKind::System if space.update.is_some() => {
            let v = update::name(space.update.unwrap_or_default());
            let first = Entry::new(S::UpdateTo.get(l).replace("{}", &v), "", Action::InstallUpdate);
            let rest = entries(kind, l, Space { update: None, ..space });
            [first, Entry::rule()].into_iter().chain(rest).collect()
        }
        MenuKind::System => vec![
            Entry::new(S::ThisPc.get(l), "", Action::Panel(PanelKind::About)),
            Entry::rule(),
            Entry::new(S::SettingsMenu.get(l), "", Action::OpenSettings),
            sys(S::WindowsSettings, SystemOp::Settings),
            sys(S::TaskManager, SystemOp::TaskManager),
            Entry::new(S::TurnScreens.get(l), "Ctrl Alt F10", Action::Panel(PanelKind::Displays)),
            Entry::new(S::ProbeMenu.get(l), "", Action::OpenProbe),
            Entry::rule(),
            sys(S::Lock, SystemOp::Lock),
            Entry::new(S::Sleep.get(l), "", Action::Power(SystemOp::Sleep)),
            out(S::Restart, SystemOp::Restart),
            out(S::ShutDown, SystemOp::ShutDown),
            Entry::rule(),
            Entry::new(S::Quit.get(l), "", Action::Quit),
        ],
        MenuKind::Quick => vec![
            sys(S::TaskManager, SystemOp::TaskManager),
            Entry::rule(),
            Entry::new(S::BarIslands.get(l), "", {
                let other = if space.islands { Shape::Line } else { Shape::Islands };
                Action::Set("bar.shape", Setting::Text(other.key().into()))
            })
            .checked(space.islands),
            Entry::rule(),
            sys(S::WindowsSettings, SystemOp::Settings),
            Entry::new(S::SettingsMenu.get(l), "", Action::OpenSettings),
            Entry::rule(),
            Entry::new(S::ThisPc.get(l), "", Action::Panel(PanelKind::About)),
        ],
        MenuKind::File => vec![
            keys(S::New, "Ctrl N", &[CTRL, b'N' as u16]),
            keys(S::Open, "Ctrl O", &[CTRL, b'O' as u16]),
            Entry::rule(),
            keys(S::Save, "Ctrl S", &[CTRL, b'S' as u16]),
            keys(S::Print, "Ctrl P", &[CTRL, b'P' as u16]),
            Entry::rule(),
            win(S::CloseWindow, WindowOp::Close),
        ],
        MenuKind::Edit => vec![
            keys(S::Undo, "Ctrl Z", &[CTRL, b'Z' as u16]),
            keys(S::Redo, "Ctrl Y", &[CTRL, b'Y' as u16]),
            Entry::rule(),
            keys(S::Cut, "Ctrl X", &[CTRL, b'X' as u16]),
            keys(S::Copy, "Ctrl C", &[CTRL, b'C' as u16]),
            keys(S::Paste, "Ctrl V", &[CTRL, b'V' as u16]),
            keys(S::SelectAll, "Ctrl A", &[CTRL, b'A' as u16]),
            Entry::rule(),
            keys(S::Find, "Ctrl F", &[CTRL, b'F' as u16]),
        ],
        MenuKind::View => vec![
            keys(S::ZoomIn, "Ctrl +", &[CTRL, PLUS]),
            keys(S::ZoomOut, "Ctrl −", &[CTRL, MINUS]),
            keys(S::ZoomReset, "Ctrl 0", &[CTRL, b'0' as u16]),
            Entry::rule(),
            keys(S::FullScreen, "F11", &[F11]),
        ],
        MenuKind::Window | MenuKind::Title => {
            let title = kind == MenuKind::Title;
            let on_top = Entry { hint: "Ctrl Alt T".into(), ..win(S::OnTop, WindowOp::OnTop).checked(space.on_top) };
            let tile = |s, t| win(s, WindowOp::Tile(t));
            let mut v = vec![
                win(S::Minimize, WindowOp::Minimize),
                win(S::Maximize, WindowOp::Maximize),
                Entry::rule(),
                tile(S::SnapLeft, Tile::Left),
                tile(S::SnapRight, Tile::Right),
            ];
            if space.wide {
                v.extend([
                    tile(S::FirstThird, Tile::FirstThird),
                    tile(S::MiddleThird, Tile::MiddleThird),
                    tile(S::LastThird, Tile::LastThird),
                    tile(S::Centered, Tile::Center),
                ]);
            }
            if space.screens > 1 {
                v.extend([Entry::rule(), win(S::NextScreen, WindowOp::NextScreen)]);
            }
            if title {
                // What one came for.
                v.splice(0..0, [on_top, Entry::rule()]);
            } else {
                v.extend([Entry::rule(), on_top, win(S::ShowDesktop, WindowOp::ShowDesktop)]);
            }
            v.extend([Entry::rule(), win(S::CloseWindow, WindowOp::Close)]);
            v
        }
        // Their entries come from Windows, or from the application itself.
        MenuKind::Card(w) => {
            vec![
                Entry::new(S::TuneWidget.get(l), "", Action::TuneWidget(w)),
                Entry::new(S::RemoveWidget.get(l), "", Action::Widget(w)),
                Entry::rule(),
                Entry::new(S::ChooseWidgets.get(l), "", Action::ChooseWidgets),
            ]
        }
        MenuKind::Snow => vec![
            Entry::new(S::SweepSnow.get(l), "", Action::Sweep),
            Entry::new(S::SnowSettings.get(l), "", Action::SnowSettings),
            Entry::rule(),
            Entry::new(S::StopSnow.get(l), "", Action::Set("snow.enabled", Setting::Flag(false))),
        ],
        MenuKind::Front | MenuKind::Input | MenuKind::App(_) | MenuKind::Desk => Vec::new(),
    }
}

pub fn size(d: &mut Draw, entries: &[Entry], l: Lang) -> (f32, f32) {
    let mut w: f32 = 168.0;
    for e in entries {
        let hint = match (e.hint.is_empty(), e.submenu) {
            (true, false) => 0.0,
            (true, true) => 26.0,
            _ => d.measure(&e.hint, CAPTION, 200.0) + 30.0,
        };
        let mut label = d.measure(&e.label, BODY, 380.0);
        if e.confirm {
            label = label.max(d.measure(S::Confirm.get(l), BODY, 380.0));
        }
        w = w.max(label + hint + 40.0);
    }
    let h: f32 = entries.iter().map(Entry::height).sum::<f32>() + 2.0 * PAD;
    (w.ceil() + 2.0 * PAD + 2.0 * MARGIN, h + 2.0 * MARGIN)
}

/// `armed` is the entry waiting for its confirming click.
pub fn draw(ui: &mut Ui, reveal: &mut Reveal, size: (f32, f32), entries: &[Entry], armed: Option<usize>) {
    let pane = Rect::new(MARGIN, MARGIN, size.0 - 2.0 * MARGIN, size.1 - 2.0 * MARGIN);
    reveal.pane(ui, pane);
    let checks = entries.iter().any(|e| e.checked);
    let radius = (ui.t.panel_radius - PAD).max(6.0);
    let mut y = pane.y + PAD;
    for (i, e) in entries.iter().enumerate() {
        let r = Rect::new(pane.x + PAD, y, pane.w - 2.0 * PAD, e.height());
        y += r.h;
        let Some(action) = &e.action else {
            ui.d.hairline(Rect::new(r.x + 10.0, r.y + r.h * 0.5, r.w - 20.0, 0.0), ui.t.hairline);
            continue;
        };
        let nid = id(("entry", i));
        let waiting = armed == Some(i);
        let label = if waiting { ui.tr(S::Confirm).to_owned() } else { e.label.clone() };
        let touch = ui.node(Node {
            id: nid,
            rect: r,
            role: Role::MenuItem,
            label: label.clone(),
            action: e.enabled.then(|| action.clone()),
            alt: None,
            checked: e.checked.then_some(true),
            range: None,
        });
        // The keyboard and the mouse light the row the same way.
        let lit = touch.hover.max((ui.input.keyboard && ui.input.focus == Some(nid)) as u8 as f32);
        if lit > 0.003 {
            ui.d.fill(r, radius, ui.t.accent.alpha(lit * if touch.press { 0.82 } else { 1.0 }));
        }
        let ink = if e.enabled { ui.t.text.mix(ui.t.on_accent, lit) } else { ui.t.text.alpha(ui.t.text_dim.a * 0.62) };
        let mut inner = r.inset_xy(11.0, 0.0);
        if checks {
            if e.checked {
                ui.d.glyph(Glyph::Check, Rect::new(inner.x - 2.0, r.y + 7.0, 14.0, 14.0), ink);
            }
            inner = Rect::new(inner.x + 18.0, inner.y, inner.w - 18.0, inner.h);
        }
        if e.back {
            ui.d.glyph(Glyph::Left, Rect::new(inner.x - 4.0, r.y + 6.0, 16.0, 16.0), ink);
            inner = Rect::new(inner.x + 16.0, inner.y, inner.w - 16.0, inner.h);
        }
        if e.submenu {
            ui.d.glyph(Glyph::Right, Rect::new(inner.right() - 11.0, r.y + 7.0, 14.0, 14.0), ink);
        }
        ui.d.text(&e.hint, CAPTION, inner, Align::Right, ui.t.text_dim.mix(ui.t.on_accent, lit));
        ui.d.text(&label, BODY, inner, Align::Left, ink);
    }
}
