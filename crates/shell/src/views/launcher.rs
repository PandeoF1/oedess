//! Every installed program, one keystroke away.

use oedess_core::geom::Rect;
use oedess_core::text::S;

use super::dock::draw_icon;
use super::panel::{GAP, PAD};
use crate::gfx::atlas::{TextStyle, Weight};
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Launcher, Model, Program};
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, Id, Node, Role, Ui, id};

pub const COLS: usize = 7;
const ROWS: usize = 4;
pub const PAGE: usize = COLS * ROWS;
const CELL: (f32, f32) = (102.0, 100.0);
const FIELD: f32 = 44.0;
const FOOT: f32 = 26.0;
const TITLE: f32 = 26.0;
const ICON: f32 = 52.0;
const QUERY: TextStyle = TextStyle::new(17.0, Weight::Regular);

pub fn size(_: &Model) -> (f32, f32) {
    (COLS as f32 * CELL.0 + 2.0 * PAD, FIELD + GAP + ROWS as f32 * CELL.1 + FOOT)
}

/// The search field: where the focus starts.
pub fn query() -> Id {
    id("query")
}

/// Whether there is a page before the list: favorites and what was opened last. It leaves as soon as something is written.
fn home(l: &Launcher) -> bool {
    l.query.is_empty() && !l.found.is_empty() && !(l.favorites.is_empty() && l.recent.is_empty())
}

/// The first page has titles instead of a fourth row. How many favorites it holds, and how many others are left beside `favorites`.
pub const FAVORITES: usize = COLS * (ROWS - 1);
pub fn room(favorites: usize) -> usize {
    FAVORITES - favorites.min(FAVORITES).div_ceil(COLS) * COLS
}

pub fn pages(l: &Launcher) -> usize {
    (l.found.len().div_ceil(PAGE) + home(l) as usize).max(1)
}

/// The programs of the page on display.
pub fn shown(l: &Launcher) -> Vec<usize> {
    let before = home(l) as usize;
    if l.page < before {
        return l.favorites.iter().chain(&l.recent).copied().collect();
    }
    l.found.iter().skip((l.page - before) * PAGE).take(PAGE).copied().collect()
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
    if l.page == 0 && home(l) {
        let mut y = grid.y;
        if !l.favorites.is_empty() {
            y = title(ui, grid, y, S::Favorites);
            cells(ui, l, &l.favorites, Rect { y, ..grid });
            y += l.favorites.len().div_ceil(COLS) as f32 * CELL.1 + 8.0;
        }
        if !l.recent.is_empty() {
            y = title(ui, grid, y, S::Recent);
            cells(ui, l, &l.recent, Rect { y, ..grid });
        }
    } else {
        cells(ui, l, &shown(l), grid);
    }

    // One dot per page.
    let n = pages(l);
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

/// Returns where what it announces starts.
fn title(ui: &mut Ui, grid: Rect, y: f32, s: S) -> f32 {
    let (s, t) = (ui.tr(s), ui.t);
    let r = Rect::new(grid.x + 14.0, y, grid.w - 28.0, 20.0);
    ui.d.text(s, BODY_MEDIUM, r, Align::Left, t.text);
    ui.label(id(("title", s)), r, s.into());
    y + TITLE
}

/// Programs, `COLS` in a row from the corner of `grid`.
fn cells(ui: &mut Ui, l: &Launcher, list: &[usize], grid: Rect) {
    for (i, p) in list.iter().filter_map(|i| l.programs.get(*i)).enumerate() {
        let r = Rect::new(grid.x + (i % COLS) as f32 * CELL.0, grid.y + (i / COLS) as f32 * CELL.1, CELL.0, CELL.1);
        // While typing, the first answer is the one that Enter starts.
        cell(ui, l, p, r, i == 0 && l.page == 0 && !l.query.is_empty());
    }
}

fn cell(ui: &mut Ui, l: &Launcher, p: &Program, r: Rect, first: bool) {
    let t = ui.t;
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
    if first && !ui.input.keyboard {
        ui.d.fill(cell, 14.0, t.hover);
    }
    ui.wash(cell, 14.0, touch, t.text);
    let size = if touch.press { ICON - 3.0 } else { ICON };
    let ic = Rect::new(r.x + (r.w - size) * 0.5, r.y + 12.0 + (ICON - size) * 0.5, size, size);
    draw_icon(ui, l.icons.get(&p.target).copied(), Glyph::App, ic);
    ui.d.text(&p.name, CAPTION, Rect::new(r.x + 6.0, r.y + 12.0 + ICON + 7.0, r.w - 12.0, 18.0), Align::Center, t.text);
    ui.focus_ring(nid, cell, 14.0);
    // Only where one is about to use it.
    let sid = id(("star", &p.target));
    let focus = ui.input.focus.filter(|_| ui.input.keyboard);
    if ui.hovered(r) || focus == Some(nid) || focus == Some(sid) {
        let on = l.favorites.iter().any(|i| l.programs.get(*i).is_some_and(|o| o.target == p.target));
        let (g, s) = if on { (Glyph::Starred, S::NotFavorite) } else { (Glyph::Star, S::Favorite) };
        let label = format!("{}: {}", ui.tr(s), p.name);
        ui.icon_button(sid, Rect::new(cell.right() - 25.0, cell.y + 1.0, 24.0, 24.0), g, 14.0, &label, Action::Favorite(p.target.clone()));
        // A click goes to the first that is there, and the star lies on the program.
        let last = ui.nodes.len() - 1;
        ui.nodes.swap(last - 1, last);
    }
}
