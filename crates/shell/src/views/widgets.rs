//! Cards that live on the desktop, under every window.

use oedess_core::config::Widget;
use oedess_core::geom::Rect;
use oedess_core::text::{S, percent};

use super::MARGIN;
use super::calendar::{self, capital};
use super::panel::{PAD, gauge, load_color};
use crate::gfx::GlassSpec;
use crate::gfx::atlas::{TextStyle, Weight};
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Model, PanelKind};
use crate::ui::{BODY, BODY_MEDIUM, Ui, id};

const W: f32 = calendar::PAGE.0 + 2.0 * PAD;
const SPACE: f32 = 14.0;
const TIME: TextStyle = TextStyle::new(54.0, Weight::Light);

fn height(w: Widget) -> f32 {
    2.0 * PAD
        + match w {
            Widget::Clock => 92.0,
            Widget::Calendar => calendar::PAGE.1,
            Widget::System => 3.0 * 38.0 - 6.0,
        }
}

pub fn size(items: &[Widget]) -> (f32, f32) {
    let h: f32 = items.iter().map(|w| height(*w) + SPACE).sum::<f32>() - SPACE;
    (W + 2.0 * MARGIN, h.max(1.0) + 2.0 * MARGIN)
}

pub fn draw(ui: &mut Ui, items: &[Widget], m: &Model) {
    let mut y = MARGIN;
    for &w in items {
        let r = Rect::new(MARGIN, y, W, height(w));
        y += r.h + SPACE;
        let t = ui.t;
        ui.d.glass(GlassSpec {
            rect: r,
            second: None,
            radius: t.panel_radius,
            reach: 0.0,
            optics: t.panel,
            // Nothing but the wallpaper can be behind them.
            picture: 1.0,
            calm: 1.0,
            clear: false,
            shadow: t.shadow * 0.6,
            opacity: 1.0,
        });
        if t.high_contrast {
            ui.d.stroke(r, t.panel_radius, 2.0, t.text);
        }
        let a = r.inset(PAD);
        match w {
            Widget::Clock => clock(ui, a, m),
            Widget::Calendar => calendar::page(ui, a, m, false),
            Widget::System => system(ui, a, m),
        }
    }
}

fn clock(ui: &mut Ui, a: Rect, m: &Model) {
    let t = ui.t;
    ui.d.text(&m.bar.time, TIME, Rect::new(a.x, a.y, a.w, 66.0), Align::Center, t.text);
    ui.d.text(&capital(&m.calendar.long), BODY_MEDIUM, Rect::new(a.x, a.y + 68.0, a.w, 20.0), Align::Center, t.text_dim);
    ui.label(id("widget-clock"), a, format!("{} {}", m.bar.time, m.calendar.long));
}

fn system(ui: &mut Ui, a: Rect, m: &Model) {
    let (t, l) = (ui.t, ui.lang);
    let (free, total) = m.about.disk;
    let disk = if total > 0 { 1.0 - free as f32 / total as f32 } else { 0.0 };
    let rows = [
        (Glyph::Processor, S::Processor, m.stats.cpu.last(), Some(PanelKind::Cpu)),
        (Glyph::Memory, S::Memory, m.stats.mem.last(), Some(PanelKind::Memory)),
        (Glyph::Disk, S::Storage, disk, None),
    ];
    for (i, (g, s, v, panel)) in rows.into_iter().enumerate() {
        let r = Rect::new(a.x, a.y + i as f32 * 38.0, a.w, 32.0);
        let (name, value) = (ui.tr(s), percent(v, l));
        let nid = id(("widget", i));
        let hot = r.inset_xy(-6.0, -2.0);
        match panel {
            Some(k) => {
                let touch = ui.button(nid, hot, &format!("{name} {value}"), Action::Panel(k));
                ui.wash(hot, 10.0, touch, t.text);
                ui.focus_ring(nid, hot, 10.0);
            }
            None => ui.label(nid, r, format!("{name} {value}")),
        }
        ui.d.glyph(g, Rect::new(r.x, r.y + 7.0, 18.0, 18.0), t.text);
        let c = Rect::new(r.x + 28.0, r.y, r.w - 28.0, 20.0);
        ui.d.text(name, BODY, c, Align::Left, t.text);
        ui.d.text(&value, BODY_MEDIUM, c, Align::Right, t.text);
        gauge(ui, Rect::new(c.x, r.y + 24.0, c.w, 5.0), v, load_color(t, v));
    }
}
