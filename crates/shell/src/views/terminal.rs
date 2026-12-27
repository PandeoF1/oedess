//! A terminal: rows of characters on glass.

use oedess_core::color::Color;
use oedess_core::geom::Rect;
use oedess_core::style::Theme;
use oedess_core::vt::{self, Caret, Cell, Paint, Term};

use crate::ui::Ui;

/// Around the characters.
pub const PAD: f32 = 12.0;

/// Places are the number of a row and a column.
pub type Place = (usize, usize);

pub struct TerminalView<'a> {
    pub term: &'a Term,
    /// Number of the first row in sight.
    pub first: usize,
    pub picked: Option<(Place, Place)>,
    /// Of a character, in device-independent pixels.
    pub cell: (f32, f32),
    pub front: bool,
}

const DARK: [u32; 16] = [
    0x3a404b, 0xff6b6b, 0x5fd38d, 0xf2c14e, 0x5ea2ff, 0xc792ea, 0x4fd1d9, 0xd5dae3, 0x7d8696, 0xff8f8f, 0x84e6a8, 0xffd97a, 0x8bbcff,
    0xdcb3ff, 0x83e6ec, 0xffffff,
];
const LIGHT: [u32; 16] = [
    0x1c1f26, 0xb3261e, 0x18703c, 0x7d5600, 0x1b56c4, 0x7d35a8, 0x0b6a73, 0x4a505c, 0x5a6270, 0xc93a31, 0x1f8549, 0x8f6500, 0x2b68dd,
    0x9348c0, 0x0e7c86, 0x101216,
];

fn colour(p: Paint, t: &Theme) -> Option<Color> {
    let hex = |v: u32| Color::hex(v);
    Some(match p {
        Paint::Default => return None,
        Paint::Rgb(r, g, b) => hex((r as u32) << 16 | (g as u32) << 8 | b as u32),
        Paint::Indexed(i @ 0..16) => hex(if t.dark { DARK } else { LIGHT }[i as usize]),
        // A cube of six by six by six, then shades of grey.
        Paint::Indexed(i @ 16..232) => {
            let v = |n: u8| if n == 0 { 0 } else { 55 + 40 * n as u32 };
            let i = i - 16;
            hex(v(i / 36) << 16 | v(i / 6 % 6) << 8 | v(i % 6))
        }
        Paint::Indexed(i) => hex((8 + 10 * (i as u32 - 232)) * 0x010101),
    })
}

/// Size of a character in whole pixels: rows and columns must touch.
pub fn cell_px((w, h): (f32, f32), scale: f32) -> (f32, f32) {
    ((w * scale).round().max(1.0), (h * scale).ceil().max(1.0))
}

/// Columns and rows that fit in `r`.
pub fn fits(r: Rect, cell: (f32, f32), scale: f32) -> (usize, usize) {
    let (w, h) = cell_px(cell, scale);
    (((r.w * scale) / w).floor().max(2.0) as usize, ((r.h * scale) / h).floor().max(1.0) as usize)
}

/// The part of the window characters are in.
pub fn inside(r: Rect) -> Rect {
    Rect::new(r.x + PAD, r.y, r.w - 2.0 * PAD + 4.0, r.h - 8.0)
}

/// What the style of a cell comes to: letters, and what is behind them.
fn paints(c: &Cell, t: &Theme) -> (Color, Option<Color>) {
    let mut ink = c.ink();
    // Bold also means bright, as it always has.
    if let (Paint::Indexed(i @ 0..8), true) = (ink, c.has(vt::BOLD)) {
        ink = Paint::Indexed(i + 8);
    }
    let (mut fg, mut bg) = (colour(ink, t).unwrap_or(t.text), colour(c.ground(), t));
    if c.has(vt::INVERSE) {
        let base = t.panel.tint.alpha(1.0);
        (fg, bg) = (bg.unwrap_or(base), Some(fg.alpha(1.0)));
    }
    if c.has(vt::DIM) {
        fg = fg.alpha(fg.a * 0.6);
    }
    (fg, bg)
}

impl TerminalView<'_> {
    pub fn draw(&self, ui: &mut Ui, r: Rect) {
        let (t, scale) = (ui.t, ui.d.scale);
        let r = inside(r);
        let (w, h) = cell_px(self.cell, scale);
        let (left, top) = ((r.x * scale).round(), (r.y * scale).round());
        let (cols, rows) = self.term.size();
        let last = self.first + rows;
        let picked = self.picked.map(|(a, b)| if a <= b { (a, b) } else { (b, a) });

        // What is behind first, so that no letter is cut by its neighbour.
        for n in self.first..last {
            let Some(row) = self.term.row(n) else { continue };
            let y = top + (n - self.first) as f32 * h;
            let mut x = 0;
            while x < row.cells.len() {
                let bg = paints(&row.cells[x], t).1;
                let same = row.cells[x..].iter().take_while(|c| paints(c, t).1 == bg).count().max(1);
                if let Some(c) = bg {
                    ui.d.block([left + x as f32 * w, y, same as f32 * w, h], c);
                }
                x += same;
            }
            if let Some((a, b)) = picked.filter(|(a, b)| (a.0..=b.0).contains(&n)) {
                let from = if n == a.0 { a.1 } else { 0 };
                let to = if n == b.0 { b.1 + 1 } else { cols };
                if to > from {
                    ui.d.block([left + from as f32 * w, y, (to - from) as f32 * w, h], t.accent.alpha(0.42));
                }
            }
        }

        let (cx, cy) = self.term.cursor();
        let at = self.term.top() + cy;
        let on = self.term.modes.cursor && (self.first..last).contains(&at);
        // A block hides the letter it stands on, which is therefore drawn in another colour.
        let block = on && self.front && self.term.modes.caret == Caret::Block;
        if on {
            let wide = self.term.row(at).and_then(|r| r.cells.get(cx)).is_some_and(Cell::wide);
            let (x, y) = (left + cx as f32 * w, top + (at - self.first) as f32 * h);
            let w = if wide { 2.0 * w } else { w };
            let line = (1.6 * scale).round().max(1.0);
            let c = t.accent.mix(t.text.alpha(1.0), 0.25);
            match self.term.modes.caret {
                _ if !self.front => ui.d.stroke(Rect::new(x / scale, y / scale, w / scale, h / scale), 1.0, 1.0, c.alpha(0.8)),
                Caret::Block => ui.d.block([x, y, w, h], c),
                Caret::Bar => ui.d.block([x, y, line, h], c),
                Caret::Underline => ui.d.block([x, y + h - line, w, line], c),
            }
        }

        for n in self.first..last {
            let Some(row) = self.term.row(n) else { continue };
            let y = top + (n - self.first) as f32 * h;
            for (i, c) in row.cells.iter().enumerate() {
                let line = c.has(vt::UNDERLINE | vt::STRIKE);
                if c.c == ' ' && !line {
                    continue;
                }
                let mut ink = paints(c, t).0;
                if block && n == at && i == cx {
                    ink = t.on_accent;
                }
                let x = left + i as f32 * w;
                let wide = if c.wide() { 2.0 * w } else { w };
                if !solid(ui, c.c, [x, y, w, h], ink) && c.c != ' ' {
                    ui.d.cell(c.c, c.has(vt::BOLD) as u8 | (c.has(vt::ITALIC) as u8) << 1, (x, y), ink);
                }
                if line {
                    let thick = scale.round().max(1.0);
                    if c.has(vt::UNDERLINE) {
                        ui.d.block([x, y + h - 2.0 * thick, wide, thick], ink);
                    }
                    if c.has(vt::STRIKE) {
                        ui.d.block([x, (y + h * 0.55).round(), wide, thick], ink);
                    }
                }
            }
        }

        // Where one is in what has scrolled away.
        let (from, to) = self.term.span();
        if self.first < self.term.top() {
            let (all, high) = ((to - from) as f32, r.h);
            let bar = (rows as f32 / all * high).max(24.0);
            let y = r.y + (high - bar) * (self.first - from) as f32 / (all - rows as f32).max(1.0);
            ui.d.fill(Rect::new(r.right() + 1.0, y, 4.0, bar), 2.0, t.text.alpha(0.35));
        }
    }
}

/// Blocks and plain lines, which fonts never quite make meet. Returns whether it was one of them.
fn solid(ui: &mut Ui, c: char, [x, y, w, h]: [f32; 4], ink: Color) -> bool {
    let v = c as u32;
    let part = |ui: &mut Ui, a: f32, b: f32, c: f32, d: f32| {
        let (l, t, r, b) = ((x + a * w).round(), (y + b * h).round(), (x + c * w).round(), (y + d * h).round());
        ui.d.block([l, t, (r - l).max(1.0), (b - t).max(1.0)], ink);
    };
    match v {
        0x2580 => part(ui, 0.0, 0.0, 1.0, 0.5),
        0x2581..=0x2588 => part(ui, 0.0, 1.0 - (v - 0x2580) as f32 / 8.0, 1.0, 1.0),
        0x2589..=0x258f => part(ui, 0.0, 0.0, (0x2590 - v) as f32 / 8.0, 1.0),
        0x2590 => part(ui, 0.5, 0.0, 1.0, 1.0),
        0x2591..=0x2593 => ui.d.block([x, y, w, h], ink.alpha(ink.a * 0.25 * (v - 0x2590) as f32)),
        0x2500 | 0x2502 | 0x250c | 0x2510 | 0x2514 | 0x2518 | 0x251c | 0x2524 | 0x252c | 0x2534 | 0x253c => {
            // Which of the four sides it reaches: left, up, right, down.
            let [l, u, r, d] = match v {
                0x2500 => [1, 0, 1, 0],
                0x2502 => [0, 1, 0, 1],
                0x250c => [0, 0, 1, 1],
                0x2510 => [1, 0, 0, 1],
                0x2514 => [0, 1, 1, 0],
                0x2518 => [1, 1, 0, 0],
                0x251c => [0, 1, 1, 1],
                0x2524 => [1, 1, 0, 1],
                0x252c => [1, 0, 1, 1],
                0x2534 => [1, 1, 1, 0],
                _ => [1, 1, 1, 1],
            }
            .map(|n: u8| n == 1);
            let thick = (ui.d.scale * 1.1).round().max(1.0);
            let (cx, cy) = ((x + (w - thick) * 0.5).round(), (y + (h - thick) * 0.5).round());
            if l || r {
                let (a, b) = (if l { x } else { cx }, if r { x + w } else { cx + thick });
                ui.d.block([a, cy, b - a, thick], ink);
            }
            if u || d {
                let (a, b) = (if u { y } else { cy }, if d { y + h } else { cy + thick });
                ui.d.block([cx, a, thick, b - a], ink);
            }
        }
        _ => return false,
    }
    true
}
