//! Notifications: the bubbles below the bar, and the list of those that wait.

use oedess_core::geom::Rect;
use oedess_core::motion::Spring;
use oedess_core::style::Optics;
use oedess_core::text::{S, ago};

use super::MARGIN;
use super::dock::draw_icon;
use super::panel::{HEAD, LINK, PAD, link, plate};
use crate::gfx::GlassSpec;
use crate::gfx::draw::{Align, Draw};
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Model, Notice, NoticeOp, SystemOp};
use crate::ui::{BODY, CAPTION, Node, Role, STRONG, Ui, id};

/// Width of a bubble.
pub const W: f32 = 344.0;
const ICON: f32 = 34.0;
const EDGE: f32 = 13.0;
const TEXT_X: f32 = EDGE + ICON + 12.0;
const TOP: f32 = 36.0;
const GAP: f32 = 8.0;
/// Bubbles at once, and notifications in the list.
pub const BUBBLES: usize = 3;
const LISTED: usize = 6;
/// Three lines of text, or about.
const ENOUGH: usize = 118;

/// One on display, on its way in or out.
pub struct Bubble {
    pub notice: Notice,
    height: f32,
    come: Spring,
    y: Option<Spring>,
}

impl Bubble {
    pub fn new(d: &mut Draw, notice: Notice) -> Self {
        let height = tall(d, &notice, W);
        let mut come = Spring::new(0.0, 0.34, 0.84);
        come.target = 1.0;
        Self { notice, height, come, y: None }
    }

    pub fn close(&mut self) {
        (self.come.target, self.come.response, self.come.damping) = (0.0, 0.16, 1.0);
    }

    pub fn leaving(&self) -> bool {
        self.come.target == 0.0
    }

    pub fn gone(&self) -> bool {
        self.leaving() && self.come.value < 0.02
    }

    /// Without the motion.
    pub fn there(mut self) -> Self {
        self.come.jump(1.0);
        self
    }
}

/// Of the surface that holds them all.
pub fn size(all: &[Bubble]) -> (f32, f32) {
    let h: f32 = all.iter().map(|b| b.height + GAP).sum();
    (W + 2.0 * MARGIN, (h - GAP).max(1.0) + 2.0 * MARGIN)
}

/// Where a click lands on one of them, and not on what is below.
pub fn solid(all: &[Bubble]) -> Rect {
    let (w, h) = size(all);
    Rect::new(0.0, 0.0, w, h).inset(MARGIN - 14.0)
}

pub fn draw(ui: &mut Ui, all: &mut [Bubble]) {
    let mut y = MARGIN;
    for b in all {
        let stays = !b.leaving();
        let at = b.y.get_or_insert(Spring::new(y, 0.32, 0.9));
        at.target = y;
        if stays {
            y += b.height + GAP;
        }
        if ui.still {
            at.jump(at.target);
            b.come.jump(b.come.target);
        }
        ui.moving |= at.step(ui.dt) | b.come.step(ui.dt);
        let k = b.come.value;
        let r = Rect::new(MARGIN, at.value, W, b.height);
        (ui.d.opacity, ui.d.offset) = ((k * 1.3).clamp(0.0, 1.0), ((1.0 - k) * MARGIN, 0.0));
        let (t, radius) = (ui.t, ui.t.panel_radius.min(b.height * 0.5));
        let bezel = t.panel.bezel.min(b.height * 0.14);
        ui.d.glass(GlassSpec {
            rect: r,
            second: None,
            radius,
            reach: 0.0,
            optics: Optics { sweep: k.clamp(0.0, 1.0), bezel, ..t.panel },
            picture: ui.picture,
            calm: 1.0,
            shadow: t.shadow * 0.8,
            opacity: 1.0,
        });
        if t.high_contrast {
            ui.d.stroke(r, radius, 2.0, t.text);
        }
        one(ui, r, radius, &b.notice, false);
        (ui.d.opacity, ui.d.offset) = (1.0, (0.0, 0.0));
    }
}

/// What there is to read, on as many lines as it takes, but not on ten.
fn brief(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match flat.char_indices().nth(ENOUGH) {
        Some((i, _)) => format!("{}…", flat[..i].trim_end()),
        None => flat,
    }
}

fn tall(d: &mut Draw, n: &Notice, w: f32) -> f32 {
    let text = brief(&n.text);
    let lines = if text.is_empty() { 0.0 } else { d.height_of(&text, BODY, w - TEXT_X - EDGE) + 2.0 };
    (TOP + 20.0 + lines + EDGE - 2.0).max(ICON + 2.0 * EDGE)
}

/// `short`: a single line of what it says.
fn one(ui: &mut Ui, r: Rect, radius: f32, n: &Notice, short: bool) {
    let (t, l) = (ui.t, ui.lang);
    let nid = id(("notice", n.id));
    let label = format!("{}, {}, {} {}", n.app, ago(n.age, l), n.title, n.text);
    let touch = ui.node(Node {
        id: nid,
        rect: r,
        role: Role::Button,
        label,
        action: Some(Action::Notice(NoticeOp::Open(n.id))),
        alt: None,
        checked: None,
        range: None,
    });
    ui.wash(r, radius, touch, t.text);
    draw_icon(ui, n.icon, Glyph::Bell, Rect::new(r.x + EDGE, r.y + EDGE, ICON, ICON));
    let (x, w) = (r.x + TEXT_X, r.w - TEXT_X - EDGE);
    let head = Rect::new(x, r.y + EDGE - 1.0, w, 16.0);
    ui.d.text(&n.app, CAPTION, Rect { w: w - 74.0, ..head }, Align::Left, t.text_dim);
    ui.d.text(&n.title, STRONG, Rect::new(x, r.y + TOP - 5.0, w, 20.0), Align::Left, t.text);
    let text = brief(&n.text);
    let (y, ink) = (r.y + TOP + 17.0, t.text.fade(0.86));
    if short {
        ui.d.text(&text, BODY, Rect::new(x, y - 1.0, w, 18.0), Align::Left, ink);
    } else if !text.is_empty() {
        ui.d.paragraph(&text, BODY, x, y, w, ink);
    }
    ui.focus_ring(nid, r, radius);

    let xid = id(("dismiss", n.id));
    let focus = ui.input.focus.filter(|_| ui.input.keyboard);
    if ui.hovered(r) || focus == Some(nid) || focus == Some(xid) {
        let label = format!("{}: {}", ui.tr(S::Dismiss), n.title);
        ui.icon_button(
            xid,
            Rect::new(r.right() - 34.0, r.y + 7.0, 26.0, 26.0),
            Glyph::Close,
            12.0,
            &label,
            Action::Notice(NoticeOp::Drop(n.id)),
        );
        // A click goes to the first that is there, and the cross lies on the rest.
        let last = ui.nodes.len() - 1;
        ui.nodes.swap(last - 1, last);
    } else {
        ui.d.text(&ago(n.age, l), CAPTION, head, Align::Right, t.text_dim);
    }
}

/// Every row of the list has the same height: one line of text is enough there.
const ROW: f32 = 84.0;

pub fn panel_size(m: &Model) -> (f32, f32) {
    let rows = if m.notices.is_empty() { 34.0 } else { m.notices.len().min(LISTED) as f32 * ROW };
    (W, HEAD + rows + 4.0 + LINK)
}

pub fn list(ui: &mut Ui, a: Rect, m: &Model) {
    let t = ui.t;
    let title = Rect::new(a.x + 2.0, a.y, a.w, 20.0);
    let w = ui.d.text(ui.tr(S::Notices), STRONG, title, Align::Left, t.text);
    let more = m.notices.len().saturating_sub(LISTED);
    if more > 0 {
        ui.d.text(&format!("+{more}"), CAPTION, Rect { x: title.x + w + 8.0, w: 60.0, ..title }, Align::Left, t.text_dim);
    }
    if m.notices.is_empty() {
        let s = ui.tr(S::NoNotices);
        let r = Rect::new(a.x + 2.0, a.y + HEAD, a.w, 22.0);
        ui.d.text(s, BODY, r, Align::Left, t.text_dim);
        ui.label(id("no-notice"), r, s.into());
    } else {
        let s = ui.tr(S::ClearAll);
        let w = ui.d.measure(s, CAPTION, 200.0).ceil() + 20.0;
        let r = Rect::new(a.right() - w, a.y - 2.0, w, 24.0);
        let nid = id("clear-notices");
        let touch = ui.button(nid, r, s, Action::Notice(NoticeOp::Clear));
        ui.d.fill(r, 12.0, t.track);
        ui.wash(r, 12.0, touch, t.text);
        ui.d.text(s, CAPTION, r, Align::Center, t.text);
        ui.focus_ring(nid, r, 12.0);
    }
    for (i, n) in m.notices.iter().take(LISTED).enumerate() {
        let r = Rect::new(a.x, a.y + HEAD + i as f32 * ROW, a.w, ROW - 6.0);
        plate(ui, r);
        one(ui, r, (t.panel_radius - PAD * 0.55).max(8.0), n, true);
    }
    link(ui, Rect::new(a.x - 6.0, a.bottom() - LINK, a.w + 12.0, LINK), S::Notifications, Action::System(SystemOp::Notifications));
}
