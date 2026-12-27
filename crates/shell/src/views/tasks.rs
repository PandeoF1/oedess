//! Everything that is running, and a way to end it.

use oedess_core::color::Color;
use oedess_core::geom::Rect;
use oedess_core::text::{S, bytes, percent};

use super::panel::{degrees, graph, load_color, plate};
use super::{MARGIN, Reveal};
use crate::gfx::draw::{Align, IconDraw};
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Model, SystemOp};
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, CAPTION_BOLD, Node, Role, STRONG, TITLE, Ui, id};

const WIDTH: f32 = 720.0;
const HEIGHT: f32 = 660.0;
const PAD: f32 = 20.0;
const TILE: f32 = 104.0;
const ROW: f32 = 31.0;
/// How many programs are in sight.
pub const ROWS: usize = 12;
/// Right edges of the columns, from the right one of the table.
const COUNT: f32 = 230.0;
const CPU: f32 = 122.0;
const MEMORY: f32 = 12.0;

#[derive(Default)]
pub struct TasksView {
    pub reveal: Reveal,
    pub by_memory: bool,
    /// The first program in sight.
    pub first: usize,
    pub picked: Option<String>,
    /// The button has been pressed once: the second time counts.
    pub armed: bool,
    pub refused: bool,
}

pub fn size() -> (f32, f32) {
    (WIDTH + 2.0 * MARGIN, HEIGHT + 2.0 * MARGIN)
}

impl TasksView {
    /// Keeps the list within its ends.
    pub fn scroll(&mut self, by: i32, all: usize) {
        self.first = self.first.saturating_add_signed(by as isize).min(all.saturating_sub(ROWS));
    }

    pub fn draw(&mut self, ui: &mut Ui, m: &Model) {
        let pane = Rect::new(MARGIN, MARGIN, WIDTH, HEIGHT);
        self.reveal.window(ui, pane);
        let (t, l) = (ui.t, ui.lang);
        let a = pane.inset(PAD);
        let title = ui.tr(S::TaskManager);
        ui.d.text(title, TITLE, Rect::new(a.x, a.y - 4.0, 400.0, 30.0), Align::Left, t.text);
        let close = ui.tr(S::Close);
        ui.icon_button(id("close"), Rect::new(a.right() - 30.0, a.y - 4.0, 30.0, 30.0), Glyph::Close, 16.0, close, Action::CloseTasks);

        let s = &m.stats;
        let heat = s.card.and_then(|c| c.heat).map_or(String::new(), |h| degrees(h, l));
        let used = format!("{} / {}", bytes(s.mem_used, l), bytes(s.mem_total, l));
        let tiles = [
            (
                Glyph::Processor,
                S::Processor,
                &s.cpu,
                s.cpu_heat.map_or(s.cpu_name.clone(), |h| format!("{}  ·  {}", s.cpu_name, degrees(h, l))),
            ),
            (Glyph::Memory, S::Memory, &s.mem, used),
            (Glyph::Graphics, S::Graphics, &s.gpu, heat),
        ];
        let w = (a.w - 24.0) / 3.0;
        for (i, (g, name, history, detail)) in tiles.into_iter().enumerate() {
            let r = Rect::new(a.x + i as f32 * (w + 12.0), a.y + 38.0, w, TILE);
            plate(ui, r);
            let c = r.inset_xy(12.0, 10.0);
            let (name, value) = (ui.tr(name), percent(history.last(), l));
            ui.d.glyph(g, Rect::new(c.x, c.y + 1.0, 18.0, 18.0), t.text);
            ui.d.text(name, BODY_MEDIUM, Rect::new(c.x + 26.0, c.y, c.w - 26.0, 20.0), Align::Left, t.text);
            ui.d.text(&value, STRONG, Rect::new(c.x, c.y, c.w, 20.0), Align::Right, t.text);
            ui.d.text(&detail, CAPTION, Rect::new(c.x, c.y + 20.0, c.w, 16.0), Align::Left, t.text_dim);
            ui.label(id(("tile", i)), r, format!("{name} {value} {detail}"));
            graph(ui, Rect::new(c.x, c.y + 40.0, c.w, c.h - 44.0), history.iter());
        }

        // Head of the table
        let table = Rect::new(a.x, a.y + 38.0 + TILE + 12.0, a.w, 30.0 + ROWS as f32 * ROW + 6.0);
        plate(ui, table);
        let head = Rect::new(table.x, table.y, table.w, 30.0);
        let name = ui.tr(S::Name);
        ui.d.text(name, CAPTION_BOLD, head.inset_xy(14.0, 0.0), Align::Left, t.text_dim);
        for (i, (s, right, sorts)) in
            [(S::Processes, COUNT, None), (S::Processor, CPU, Some(false)), (S::Memory, MEMORY, Some(true))].into_iter().enumerate()
        {
            let r = Rect::new(table.right() - right - 100.0, head.y + 3.0, 100.0, 24.0);
            let s = ui.tr(s);
            let on = sorts == Some(self.by_memory);
            if let Some(by_memory) = sorts {
                let nid = id(("sort", i));
                let touch = ui.node(Node {
                    id: nid,
                    rect: r,
                    role: Role::Choice,
                    label: s.into(),
                    action: Some(Action::TaskSort(by_memory)),
                    alt: None,
                    checked: Some(on),
                    range: None,
                });
                ui.wash(r, 8.0, touch, t.text);
                ui.focus_ring(nid, r, 8.0);
            }
            ui.d.text(s, CAPTION_BOLD, r.inset_xy(6.0, 0.0), Align::Right, if on { t.accent } else { t.text_dim });
        }
        ui.d.hairline(Rect::new(table.x + 14.0, head.bottom(), table.w - 28.0, 0.0), t.hairline);

        for (i, p) in m.tasks.iter().skip(self.first).take(ROWS).enumerate() {
            let r = Rect::new(table.x + 5.0, head.bottom() + 3.0 + i as f32 * ROW, table.w - 10.0, ROW);
            let on = self.picked.as_ref() == Some(&p.name);
            let nid = id(("task", &p.name));
            let (cpu, memory) = (percent(p.cpu, l), bytes(p.memory, l));
            let touch = ui.node(Node {
                id: nid,
                rect: r,
                role: Role::Choice,
                label: format!("{} {cpu} {memory}", p.name),
                action: Some(Action::TaskPick(p.name.clone())),
                alt: None,
                checked: Some(on),
                range: None,
            });
            let bar = r.inset_xy(0.0, 1.0);
            if on {
                ui.d.fill(bar, 9.0, t.accent.alpha(0.34));
            }
            ui.wash(bar, 9.0, touch, t.text);
            let face = Rect::new(r.x + 9.0, r.y + (ROW - 20.0) * 0.5, 20.0, 20.0);
            match p.icon {
                Some(icon) => ui.d.icon(IconDraw { id: icon, rect: face, radius: 0.0, glyph: 0.0, ink: t.text, opacity: 1.0 }),
                None => ui.d.glyph(Glyph::Gear, face.inset(2.0), t.text_dim),
            }
            ui.d.text(&p.name, BODY, Rect::new(r.x + 38.0, r.y, r.w - 38.0 - COUNT - 60.0, r.h), Align::Left, t.text);
            let cell = |right: f32| Rect::new(table.right() - right - 106.0, r.y, 100.0, r.h);
            if p.count > 1 {
                ui.d.text(&p.count.to_string(), BODY, cell(COUNT), Align::Right, t.text_dim);
            }
            ui.d.text(&cpu, BODY, cell(CPU), Align::Right, if p.cpu > 0.2 { load_color(t, p.cpu.max(0.8)) } else { t.text });
            ui.d.text(&memory, BODY, cell(MEMORY), Align::Right, t.text);
            ui.focus_ring(nid, bar, 9.0);
        }
        if m.tasks.len() > ROWS {
            // Where we are in the list
            let track = Rect::new(table.right() - 6.0, head.bottom() + 6.0, 3.0, ROWS as f32 * ROW - 6.0);
            let all = m.tasks.len() as f32;
            let h = (track.h * ROWS as f32 / all).max(20.0);
            let y = track.y + (track.h - h) * self.first as f32 / (all - ROWS as f32);
            ui.d.fill(Rect { y, h, ..track }, 1.5, t.text_dim.fade(0.6));
        }

        // Foot
        let y = table.bottom() + 12.0;
        let windows = ui.tr(S::WindowsTaskManager);
        let w = ui.d.measure(windows, BODY, 400.0) + 28.0;
        button(ui, "windows", Rect::new(a.x, y, w, 32.0), windows, t.card, t.text, Some(Action::System(SystemOp::WindowsTaskManager)));
        let hint = if self.refused { ui.tr(S::EndRefused) } else { "" };
        let (label, fill, ink) =
            if self.armed { (S::EndForSure, Color::hex(0xe5484d), Color::WHITE) } else { (S::EndTask, t.card, t.text) };
        let label = ui.tr(label);
        let bw = ui.d.measure(label, BODY, 400.0) + 32.0;
        let r = Rect::new(a.right() - bw, y, bw, 32.0);
        ui.d.text(hint, CAPTION, Rect::new(a.x + w + 12.0, y, r.x - a.x - w - 24.0, 32.0), Align::Right, t.text_dim);
        let able = self.picked.is_some();
        button(ui, "end", r, label, fill, if able { ink } else { t.text_dim.fade(0.6) }, able.then_some(Action::TaskEnd));
    }
}

fn button(ui: &mut Ui, key: &str, r: Rect, label: &str, fill: Color, ink: Color, action: Option<Action>) {
    ui.d.fill(r, 16.0, fill);
    match action {
        Some(a) => {
            let nid = id(key);
            let touch = ui.button(nid, r, label, a);
            ui.wash(r, 16.0, touch, ui.t.text);
            ui.focus_ring(nid, r, 16.0);
        }
        None => ui.label(id(key), r, label.into()),
    }
    ui.d.text(label, BODY, r, Align::Center, ink);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_stops_at_both_ends() {
        let mut v = TasksView::default();
        v.scroll(-3, 100);
        assert_eq!(v.first, 0);
        v.scroll(500, 100);
        assert_eq!(v.first, 100 - ROWS);
        // Programs have ended meanwhile.
        v.scroll(0, 5);
        assert_eq!(v.first, 0);
    }
}
