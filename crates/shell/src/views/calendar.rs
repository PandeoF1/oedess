use oedess_core::calendar::WEEKS;
use oedess_core::geom::Rect;
use oedess_core::text::S;

use super::panel::{LINK, PAD, link};
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Model, SystemOp};
use crate::ui::{BODY, BODY_MEDIUM, CAPTION_BOLD, STRONG, Ui, id};

const CELL: f32 = 38.0;
const ROW: f32 = 32.0;
const TOP: f32 = 32.0;
const DAYS: f32 = 24.0;

/// Width and height of a month page.
pub const PAGE: (f32, f32) = (7.0 * CELL, TOP + DAYS + WEEKS as f32 * ROW);

pub fn size() -> (f32, f32) {
    (PAGE.0 + 2.0 * PAD, 26.0 + PAGE.1 + 6.0 + LINK)
}

pub fn draw(ui: &mut Ui, a: Rect, m: &Model) {
    let c = &m.calendar;
    // Back to today is one click on today's date away.
    let r = Rect::new(a.x - 2.0, a.y - 4.0, a.w + 4.0, 26.0);
    let nid = id("today");
    let touch = ui.button(nid, r, &c.long, Action::Month(0));
    ui.wash(r, 9.0, touch, ui.t.text);
    ui.d.text(&capital(&c.long), STRONG, r.inset_xy(8.0, 0.0), Align::Left, ui.t.text);
    ui.focus_ring(nid, r, 9.0);
    page(ui, Rect::new(a.x, a.y + 26.0, PAGE.0, PAGE.1), m, true);
    let r = Rect::new(a.x - 6.0, a.y + 26.0 + PAGE.1 + 6.0, a.w + 12.0, LINK);
    link(ui, r, S::Notifications, Action::System(SystemOp::Notifications));
}

/// One month. `turn`: with arrows to leaf through the others.
pub fn page(ui: &mut Ui, a: Rect, m: &Model, turn: bool) {
    let (c, t) = (&m.calendar, ui.t);
    ui.d.text(&capital(&c.title), BODY_MEDIUM, Rect::new(a.x + 6.0, a.y, a.w - 70.0, TOP), Align::Left, t.text);
    ui.label(id("month"), Rect::new(a.x, a.y, a.w - 70.0, TOP), c.title.clone());
    if turn {
        for (i, (glyph, by, s)) in [(Glyph::Left, -1, S::PreviousMonth), (Glyph::Right, 1, S::NextMonth)].into_iter().enumerate() {
            let r = Rect::new(a.right() - 60.0 + i as f32 * 30.0, a.y + 2.0, 28.0, 28.0);
            let label = ui.tr(s);
            ui.icon_button(id(("turn", by)), r, glyph, 15.0, label, Action::Month(by));
        }
    }
    for (i, d) in c.days.iter().enumerate() {
        let r = Rect::new(a.x + i as f32 * CELL, a.y + TOP, CELL, DAYS);
        ui.d.text(d, CAPTION_BOLD, r, Align::Center, t.text_dim);
    }
    for (i, d) in c.shown.page(c.first).enumerate() {
        let r = Rect::new(a.x + (i % 7) as f32 * CELL, a.y + TOP + DAYS + (i / 7) as f32 * ROW, CELL, ROW);
        let today = d == c.today;
        if today {
            let (cx, cy) = r.center();
            ui.d.fill(Rect::new(cx - 13.5, cy - 13.5, 27.0, 27.0), 13.5, t.accent);
        }
        let here = d.month == c.shown.month;
        let ink = match (today, here) {
            (true, _) => t.on_accent,
            (_, true) => t.text,
            _ => t.text.alpha(t.text_dim.a * 0.55),
        };
        ui.d.text(&d.day.to_string(), if today { BODY_MEDIUM } else { BODY }, r, Align::Center, ink);
    }
}

/// French writes its days and months in lower case, except at the start of a line.
pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}
