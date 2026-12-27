//! What oedess is doing right now, for whoever wants to know why. It stays above every window until it is closed.

use oedess_core::geom::Rect;
use oedess_core::text::S;

use super::panel::plate;
use super::{MARGIN, Reveal};
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::model::Action;
use crate::ui::{BODY, BODY_MEDIUM, CAPTION_BOLD, TITLE, Ui, id};

const WIDTH: f32 = 380.0;
const PAD: f32 = 18.0;
const HEAD: f32 = 38.0;
const TITLE_H: f32 = 24.0;
const ROW: f32 = 22.0;
const GAP: f32 = 10.0;
const FOOT: f32 = 32.0;

pub type Section = (S, Vec<(String, String)>);

#[derive(Default)]
pub struct ProbeView {
    pub reveal: Reveal,
    pub sections: Vec<Section>,
}

impl ProbeView {
    pub fn size(&self) -> (f32, f32) {
        let list: f32 = self.sections.iter().map(|s| TITLE_H + s.1.len() as f32 * ROW + 8.0 + GAP).sum();
        (WIDTH + 2.0 * MARGIN, HEAD + list + FOOT + 2.0 * PAD + 2.0 * MARGIN)
    }

    /// The same as text, for a bug report.
    pub fn text(&self, l: oedess_core::text::Lang) -> String {
        let section = |(s, rows): &Section| {
            let rows: String = rows.iter().map(|(name, value)| format!("  {name}: {value}\r\n")).collect();
            format!("{}\r\n{rows}", s.get(l))
        };
        self.sections.iter().map(section).collect()
    }

    pub fn draw(&mut self, ui: &mut Ui) {
        let (w, h) = self.size();
        let pane = Rect::new(MARGIN, MARGIN, w - 2.0 * MARGIN, h - 2.0 * MARGIN);
        self.reveal.window(ui, pane);
        let t = ui.t;
        let a = pane.inset(PAD);
        let title = ui.tr(S::Probe);
        ui.d.text(title, TITLE, Rect::new(a.x, a.y - 4.0, 300.0, 30.0), Align::Left, t.text);
        let close = ui.tr(S::Close);
        ui.icon_button(id("close"), Rect::new(a.right() - 30.0, a.y - 4.0, 30.0, 30.0), Glyph::Close, 16.0, close, Action::CloseProbe);
        let mut y = a.y + HEAD;
        for (n, (s, rows)) in self.sections.iter().enumerate() {
            let r = Rect::new(a.x, y, a.w, TITLE_H + rows.len() as f32 * ROW + 8.0);
            plate(ui, r);
            ui.d.text(s.get(ui.lang), CAPTION_BOLD, Rect::new(r.x + 12.0, r.y + 5.0, r.w - 24.0, 18.0), Align::Left, t.text_dim);
            for (i, (name, value)) in rows.iter().enumerate() {
                let line = Rect::new(r.x + 12.0, r.y + TITLE_H + i as f32 * ROW, r.w - 24.0, ROW);
                let used = ui.d.text(name, BODY, line, Align::Left, t.text);
                let rest = Rect { x: line.x + used + 10.0, w: line.w - used - 10.0, ..line };
                ui.d.text(value, BODY_MEDIUM, rest, Align::Right, t.text);
                ui.label(id(("probe", n, i)), line, format!("{name}: {value}"));
            }
            y += r.h + GAP;
        }
        let mut x = a.x;
        for (i, (s, action)) in
            [(S::CopyAll, Action::CopyProbe), (S::OpenLog, Action::OpenLog), (S::OpenConfig, Action::OpenConfig)].into_iter().enumerate()
        {
            let label = ui.tr(s);
            let w = ui.d.measure(label, BODY, 300.0) + 26.0;
            let r = Rect::new(x, y, w, FOOT);
            let nid = id(("probe-button", i));
            let touch = ui.button(nid, r, label, action);
            ui.d.fill(r, 16.0, t.card);
            ui.wash(r, 16.0, touch, t.text);
            ui.d.text(label, BODY, r, Align::Center, t.text);
            ui.focus_ring(nid, r, 16.0);
            x += w + 8.0;
        }
    }
}
