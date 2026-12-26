use oedess_core::geom::Rect;
use oedess_core::text::{Lang, S, duration, gigabytes};

use super::panel::PAD;
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Model, SystemOp};
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, TITLE, Ui, id};

const ROW: f32 = 24.0;

pub const SIZE: (f32, f32) = (340.0, 104.0 + 16.0 + 6.0 * ROW + 14.0 + 32.0);

pub fn draw(ui: &mut Ui, a: Rect, m: &Model) {
    let (i, s, t, l) = (&m.about, &m.stats, ui.t, ui.lang);
    let mark = Rect::new(a.x + (a.w - 52.0) * 0.5, a.y + 2.0, 52.0, 52.0);
    ui.d.glyph(Glyph::Mark, mark, t.text);
    ui.d.text(&i.computer, TITLE, Rect::new(a.x, a.y + 58.0, a.w, 28.0), Align::Center, t.text);
    ui.d.text(&i.windows, CAPTION, Rect::new(a.x, a.y + 87.0, a.w, 16.0), Align::Center, t.text_dim);
    ui.label(id("computer"), Rect::new(a.x, a.y, a.w, 104.0), format!("{}, {}", i.computer, i.windows));

    let kind = s.modules.first().map_or("", |m| m.kind);
    let memory = format!("{} {kind}", gigabytes(s.mem_total, l));
    let of = if l == Lang::Fr { "libres sur" } else { "free of" };
    let disk = format!("{} {of} {}", gigabytes(i.disk.0, l), gigabytes(i.disk.1, l));
    let rows = [
        (S::Processor, s.cpu_name.clone()),
        (S::Memory, memory),
        (S::Graphics, i.graphics.clone()),
        (S::Storage, disk),
        (S::Screen, i.screens.clone()),
        (S::Uptime, duration(i.uptime, l)),
    ];
    let y = a.y + 104.0 + 16.0;
    for (n, (name, value)) in rows.into_iter().enumerate() {
        let r = Rect::new(a.x, y + n as f32 * ROW, a.w, ROW);
        let name = ui.tr(name);
        ui.d.text(name, BODY, Rect::new(r.x, r.y, 104.0, r.h), Align::Right, t.text_dim);
        ui.d.text(&value, BODY_MEDIUM, Rect::new(r.x + 116.0, r.y, r.w - 116.0 - PAD * 0.5, r.h), Align::Left, t.text);
        ui.label(id(("about", n)), r, format!("{name}: {value}"));
    }
    let label = ui.tr(S::MoreInfo);
    let w = ui.d.measure(label, BODY_MEDIUM, 300.0) + 32.0;
    let r = Rect::new(a.x + (a.w - w) * 0.5, y + 6.0 * ROW + 14.0, w, 32.0);
    let nid = id("more");
    let touch = ui.button(nid, r, label, Action::System(SystemOp::About));
    ui.d.fill(r, 16.0, t.card);
    ui.wash(r, 16.0, touch, t.text);
    ui.d.text(label, BODY_MEDIUM, r, Align::Center, t.text);
    ui.focus_ring(nid, r, 16.0);
}
