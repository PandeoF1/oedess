use oedess_core::geom::Rect;
use oedess_core::text::{Lang, S};

use super::{MARGIN, Reveal};
use crate::gfx::draw::{Align, Draw};
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, MenuKind, SystemOp, WindowOp};
use crate::ui::{BODY, CAPTION, Node, Role, Ui, id};

const ROW: f32 = 28.0;
const RULE: f32 = 11.0;
const PAD: f32 = 7.0;

#[derive(Clone, Debug)]
pub struct Entry {
    pub label: String,
    pub hint: &'static str,
    pub action: Option<Action>,
    pub checked: bool,
    /// Asks for a second click before doing it.
    pub confirm: bool,
}

impl Entry {
    pub fn new(label: impl Into<String>, hint: &'static str, action: Action) -> Self {
        Self { label: label.into(), hint, action: Some(action), checked: false, confirm: false }
    }

    pub fn rule() -> Self {
        Self { label: String::new(), hint: "", action: None, checked: false, confirm: false }
    }

    pub fn checked(self, checked: bool) -> Self {
        Self { checked, ..self }
    }

    pub fn confirm(self) -> Self {
        Self { confirm: true, ..self }
    }

    fn height(&self) -> f32 {
        if self.action.is_some() { ROW } else { RULE }
    }
}

// Virtual-key codes, spelled out here so that views stay free of Windows types.
const CTRL: u16 = 0x11;
const F11: u16 = 0x7a;
const PLUS: u16 = 0x6b;
const MINUS: u16 = 0x6d;

pub fn entries(kind: MenuKind, l: Lang) -> Vec<Entry> {
    let keys = |s: S, hint, k: &'static [u16]| Entry::new(s.get(l), hint, Action::Keys(k));
    let win = |s: S, op| Entry::new(s.get(l), "", Action::Window(op));
    let sys = |s: S, op| Entry::new(s.get(l), "", Action::System(op));
    match kind {
        MenuKind::System => vec![
            Entry::new(S::SettingsMenu.get(l), "", Action::OpenSettings),
            sys(S::WindowsSettings, SystemOp::Settings),
            sys(S::TaskManager, SystemOp::TaskManager),
            Entry::rule(),
            sys(S::Lock, SystemOp::Lock),
            sys(S::Sleep, SystemOp::Sleep),
            sys(S::Restart, SystemOp::Restart).confirm(),
            sys(S::ShutDown, SystemOp::ShutDown).confirm(),
            Entry::rule(),
            Entry::new(S::Quit.get(l), "", Action::Quit),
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
        MenuKind::Window => vec![
            win(S::Minimize, WindowOp::Minimize),
            win(S::Maximize, WindowOp::Maximize),
            Entry::rule(),
            win(S::SnapLeft, WindowOp::Left),
            win(S::SnapRight, WindowOp::Right),
            Entry::rule(),
            win(S::OnTop, WindowOp::OnTop),
            win(S::ShowDesktop, WindowOp::ShowDesktop),
            Entry::rule(),
            win(S::CloseWindow, WindowOp::Close),
        ],
    }
}

pub fn size(d: &mut Draw, entries: &[Entry], l: Lang) -> (f32, f32) {
    let mut w: f32 = 168.0;
    for e in entries {
        let hint = if e.hint.is_empty() { 0.0 } else { d.measure(e.hint, CAPTION, 200.0) + 30.0 };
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
            action: Some(action.clone()),
            alt: None,
            checked: e.checked.then_some(true),
            range: None,
        });
        // The keyboard and the mouse light the row the same way.
        let lit = touch.hover.max((ui.input.keyboard && ui.input.focus == Some(nid)) as u8 as f32);
        if lit > 0.003 {
            ui.d.fill(r, radius, ui.t.accent.alpha(lit * if touch.press { 0.82 } else { 1.0 }));
        }
        let ink = ui.t.text.mix(ui.t.on_accent, lit);
        let mut inner = r.inset_xy(11.0, 0.0);
        if checks {
            if e.checked {
                ui.d.glyph(Glyph::Check, Rect::new(inner.x - 2.0, r.y + 7.0, 14.0, 14.0), ink);
            }
            inner = Rect::new(inner.x + 18.0, inner.y, inner.w - 18.0, inner.h);
        }
        ui.d.text(e.hint, CAPTION, inner, Align::Right, ui.t.text_dim.mix(ui.t.on_accent, lit));
        ui.d.text(&label, BODY, inner, Align::Left, ink);
    }
}
