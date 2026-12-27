//! Alt+Tab: every open window, as it is right now. The pictures are not ours: Windows draws them over the glass, for free.

use oedess_core::geom::Rect;

use super::dock::draw_icon;
use super::{MARGIN, Reveal};
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::gfx::icons::IconId;
use crate::model::Action;
use crate::ui::{BODY, BODY_MEDIUM, Ui, id};

const PAD: f32 = 16.0;
const EDGE: f32 = 9.0;
const HEAD: f32 = 28.0;
const GAP: f32 = 6.0;

pub struct Card {
    pub hwnd: isize,
    pub title: String,
    pub icon: Option<IconId>,
    /// Width over height.
    pub shape: f32,
    /// Windows has no picture of a minimised window.
    pub minimized: bool,
    pub cell: Rect,
}

impl Card {
    /// Where its picture goes.
    pub fn picture(&self) -> Rect {
        let r = self.cell.inset(EDGE);
        Rect { y: r.y + HEAD - 4.0, h: r.h - HEAD + 4.0, ..r }
    }
}

#[derive(Default)]
pub struct Switcher {
    pub cards: Vec<Card>,
    pub at: usize,
    pub size: (f32, f32),
}

impl Switcher {
    /// Gives each card its place, as large as `room` allows, in centred rows.
    pub fn arrange(&mut self, room: (f32, f32)) {
        let most = (room.0 - 2.0 * PAD, room.1 - 2.0 * PAD);
        for tall in [200.0, 170.0, 145.0, 120.0, 100.0, 80.0, 60.0] {
            let wide = |c: &Card| (tall * c.shape).clamp(130.0, tall * 2.2f32.max(130.0 / tall)) + 2.0 * EDGE;
            let mut rows: Vec<(f32, Vec<usize>)> = Vec::new();
            for (i, c) in self.cards.iter().enumerate() {
                let w = wide(c);
                match rows.last_mut() {
                    Some((used, row)) if *used + GAP + w <= most.0 => {
                        *used += GAP + w;
                        row.push(i);
                    }
                    _ => rows.push((w, vec![i])),
                }
            }
            let high = tall + HEAD - 4.0 + 2.0 * EDGE;
            let total = rows.len() as f32 * (high + GAP) - GAP;
            if total > most.1 && tall > 60.0 {
                continue;
            }
            let width = rows.iter().map(|r| r.0).fold(0.0, f32::max);
            for (y, (used, row)) in rows.iter().enumerate() {
                let mut x = MARGIN + PAD + (width - used) * 0.5;
                for i in row {
                    let w = wide(&self.cards[*i]);
                    self.cards[*i].cell = Rect::new(x.round(), MARGIN + PAD + y as f32 * (high + GAP), w.round(), high);
                    x += w + GAP;
                }
            }
            self.size = (width.ceil() + 2.0 * (PAD + MARGIN), total + 2.0 * (PAD + MARGIN));
            return;
        }
    }

    pub fn step(&mut self, by: isize) {
        let n = self.cards.len().max(1) as isize;
        self.at = (self.at as isize + by).rem_euclid(n) as usize;
    }

    /// To the row above or below, at about the same place.
    pub fn climb(&mut self, by: f32) {
        let Some(from) = self.cards.get(self.at).map(|c| c.cell) else { return };
        let row = from.y + by * (from.h + GAP);
        let near = |c: &Card| (c.cell.center().0 - from.center().0).abs();
        let there = self.cards.iter().enumerate().filter(|(_, c)| (c.cell.y - row).abs() < 1.0);
        if let Some((i, _)) = there.min_by(|a, b| near(a.1).total_cmp(&near(b.1))) {
            self.at = i;
        }
    }

    pub fn draw(&self, ui: &mut Ui, reveal: &mut Reveal) {
        let pane = Rect::new(MARGIN, MARGIN, self.size.0 - 2.0 * MARGIN, self.size.1 - 2.0 * MARGIN);
        reveal.pane(ui, pane);
        let t = ui.t;
        for (i, c) in self.cards.iter().enumerate() {
            let nid = id(("window", c.hwnd));
            let touch = ui.button(nid, c.cell, &c.title, Action::SwitchTo(i));
            let on = i == self.at;
            if on {
                ui.d.fill(c.cell, 14.0, t.text.alpha(0.17));
                ui.d.stroke(c.cell, 14.0, 1.5, t.text.alpha(0.55));
            } else {
                ui.wash(c.cell, 14.0, touch, t.text);
            }
            let r = c.cell.inset(EDGE);
            draw_icon(ui, c.icon, Glyph::App, Rect::new(r.x + 1.0, r.y - 1.0, 20.0, 20.0));
            let style = if on { BODY_MEDIUM } else { BODY };
            ui.d.text(
                &c.title,
                style,
                Rect::new(r.x + 28.0, r.y - 1.0, r.w - 30.0, 20.0),
                Align::Left,
                if on { t.text } else { t.text_dim },
            );
            let p = c.picture();
            ui.d.fill(p, 6.0, t.track.fade(0.5));
            if c.minimized {
                let side = (p.h * 0.5).min(64.0);
                let (x, y) = p.center();
                draw_icon(ui, c.icon, Glyph::App, Rect::new(x - side * 0.5, y - side * 0.5, side, side));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(n: usize) -> Switcher {
        let card = |i| Card { hwnd: i as isize, title: String::new(), icon: None, shape: 1.6, minimized: false, cell: Rect::default() };
        Switcher { cards: (0..n).map(card).collect(), ..Default::default() }
    }

    #[test]
    fn everything_fits_in_the_room_there_is() {
        for n in [1, 2, 7, 25, 60] {
            let mut s = of(n);
            s.arrange((1500.0, 800.0));
            let inside = Rect::new(MARGIN, MARGIN, s.size.0 - 2.0 * MARGIN, s.size.1 - 2.0 * MARGIN);
            assert!(inside.w <= 1500.0 + 1.0 && inside.h <= 800.0, "{n}: {:?}", s.size);
            for (i, c) in s.cards.iter().enumerate() {
                assert!(c.cell.x >= inside.x && c.cell.right() <= inside.right() + 1.0 && c.cell.bottom() <= inside.bottom());
                assert!(c.picture().h > 20.0);
                let apart = |o: &Card| c.cell.right() <= o.cell.x + 1.0 || (c.cell.y - o.cell.y).abs() > 1.0;
                assert!(s.cards[i + 1..].iter().all(apart));
            }
        }
    }

    #[test]
    fn one_goes_around_and_from_row_to_row() {
        let mut s = of(9);
        s.arrange((1500.0, 800.0));
        s.step(-1);
        assert_eq!(s.at, 8);
        s.step(1);
        assert_eq!(s.at, 0);
        s.climb(1.0);
        assert!(s.at > 0 && s.cards[s.at].cell.y > s.cards[0].cell.y);
        s.climb(-1.0);
        assert_eq!(s.cards[s.at].cell.y, s.cards[0].cell.y);
        s.climb(-1.0);
        assert_eq!(s.cards[s.at].cell.y, s.cards[0].cell.y);
    }
}
