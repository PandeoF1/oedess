//! Every installed program, one keystroke away.

use oedess_core::geom::Rect;
use oedess_core::text::S;

use super::dock::draw_icon;
use super::panel::{GAP, PAD};
use crate::gfx::atlas::{TextStyle, Weight};
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Model};
use crate::ui::{BODY, CAPTION, Id, Node, Role, Ui, id};

pub const COLS: usize = 7;
const ROWS: usize = 4;
pub const PAGE: usize = COLS * ROWS;
const CELL: (f32, f32) = (102.0, 100.0);
const FIELD: f32 = 44.0;
const FOOT: f32 = 26.0;
const ICON: f32 = 52.0;
const QUERY: TextStyle = TextStyle::new(17.0, Weight::Regular);

pub fn size(_: &Model) -> (f32, f32) {
    (COLS as f32 * CELL.0 + 2.0 * PAD, FIELD + GAP + ROWS as f32 * CELL.1 + FOOT)
}

/// The search field: where the focus starts.
pub fn query() -> Id {
    id("query")
}

pub fn pages(found: usize) -> usize {
    found.div_ceil(PAGE).max(1)
}

pub fn draw(ui: &mut Ui, a: Rect, m: &Model) {
    let (l, t) = (&m.launcher, ui.t);
    // Search field
    let f = Rect::new(a.x, a.y, a.w, FIELD);
    ui.d.fill(f, FIELD * 0.5, t.card);
    ui.d.stroke(f, FIELD * 0.5, 1.0, t.hairline);
    ui.d.glyph(Glyph::Search, Rect::new(f.x + 15.0, f.y + 12.0, 20.0, 20.0), t.text_dim);
    let line = Rect::new(f.x + 46.0, f.y, f.w - 66.0, f.h);
    let placeholder = ui.tr(S::SearchApps);
    let mut x = line.x;
    if l.query.is_empty() {
        ui.d.text(placeholder, QUERY, line.translate(6.0, 0.0), Align::Left, t.text_dim);
    } else {
        // A trailing space has no ink, but moves the caret all the same.
        let w = ui.d.measure(&l.query, QUERY, line.w) + (l.query.len() - l.query.trim_end().len()) as f32 * 4.5;
        if l.selected {
            ui.d.fill(Rect::new(x - 2.0, f.y + 10.0, w + 5.0, 24.0), 5.0, t.accent.alpha(0.45));
        }
        ui.d.text(&l.query, QUERY, line, Align::Left, t.text);
        x += w;
    }
    ui.d.fill(Rect::new(x + 1.0, f.y + 12.0, 2.0, 20.0), 1.0, t.accent);
    ui.nodes.push(Node {
        id: query(),
        rect: f,
        role: Role::Field,
        label: format!("{placeholder}: {}", l.query),
        action: None,
        alt: None,
        checked: None,
        range: None,
    });

    let grid = Rect::new(a.x, f.bottom() + GAP, a.w, ROWS as f32 * CELL.1);
    if l.found.is_empty() {
        let s = ui.tr(if l.loaded { S::NoResult } else { S::Loading });
        let r = Rect::new(grid.x, grid.y + grid.h * 0.5 - 40.0, grid.w, 24.0);
        ui.d.text(s, BODY, r, Align::Center, t.text_dim);
        ui.label(id("nothing"), r, s.into());
        if l.loaded && !l.query.trim().is_empty() {
            let s = ui.tr(S::SearchFiles);
            let w = ui.d.measure(s, BODY, 500.0) + 32.0;
            let r = Rect::new(grid.x + (grid.w - w) * 0.5, r.bottom() + 10.0, w, 34.0);
            let nid = id("files");
            let touch = ui.button(nid, r, s, Action::SearchFiles);
            ui.d.fill(r, 17.0, t.card);
            ui.wash(r, 17.0, touch, t.text);
            ui.d.text(s, BODY, r, Align::Center, t.text);
            ui.focus_ring(nid, r, 17.0);
        }
        return;
    }
    let first = l.page * PAGE;
    for (i, p) in l.found.iter().skip(first).take(PAGE).filter_map(|i| l.programs.get(*i)).enumerate() {
        let r = Rect::new(grid.x + (i % COLS) as f32 * CELL.0, grid.y + (i / COLS) as f32 * CELL.1, CELL.0, CELL.1);
        let nid = id(("program", &p.target));
        let touch = ui.node(Node {
            id: nid,
            rect: r,
            role: Role::Button,
            label: p.name.clone(),
            action: Some(Action::Open(p.target.clone())),
            alt: Some(Action::Pin(p.target.clone(), true)),
            checked: None,
            range: None,
        });
        let cell = r.inset(3.0);
        // While typing, the first answer is the one that Enter starts.
        if i == 0 && l.page == 0 && !l.query.is_empty() && !ui.input.keyboard {
            ui.d.fill(cell, 14.0, t.hover);
        }
        ui.wash(cell, 14.0, touch, t.text);
        let size = if touch.press { ICON - 3.0 } else { ICON };
        let ic = Rect::new(r.x + (r.w - size) * 0.5, r.y + 12.0 + (ICON - size) * 0.5, size, size);
        draw_icon(ui, l.icons.get(&p.target).copied(), Glyph::App, ic);
        ui.d.text(&p.name, CAPTION, Rect::new(r.x + 6.0, r.y + 12.0 + ICON + 7.0, r.w - 12.0, 18.0), Align::Center, t.text);
        ui.focus_ring(nid, cell, 14.0);
    }

    // One dot per page.
    let n = pages(l.found.len());
    if n > 1 {
        let step = 14.0;
        let y = a.bottom() - 6.0;
        let x = a.x + (a.w - (n - 1) as f32 * step) * 0.5;
        for i in 0..n {
            let on = i == l.page;
            let d = if on { 7.0 } else { 5.0 };
            ui.d.fill(Rect::new(x + i as f32 * step - d * 0.5, y - d * 0.5, d, d), d * 0.5, if on { t.text } else { t.track });
        }
        for (g, by, s, x) in [(Glyph::Left, -1, S::Previous, x - 34.0), (Glyph::Right, 1, S::Next, x + (n - 1) as f32 * step + 12.0)] {
            if (l.page as i32 + by) >= 0 && (l.page as i32 + by) < n as i32 {
                let label = ui.tr(s);
                ui.icon_button(id(("page", by)), Rect::new(x, y - 11.0, 22.0, 22.0), g, 13.0, label, Action::Page(by));
            }
        }
    }
}
