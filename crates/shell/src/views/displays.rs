//! The monitors as they stand on the desk. A click turns one off, another turns it on again.

use oedess_core::geom::Rect;
use oedess_core::text::S;

use crate::gfx::atlas::{TextStyle, Weight};
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Lit, Model, Setting};
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, Node, Role, STRONG, Ui, id};
use oedess_core::color::Color;

const MAP: f32 = 128.0;
const NUMBER: TextStyle = TextStyle::new(24.0, Weight::Semibold);

pub const SIZE: (f32, f32) = (500.0, 28.0 + MAP + 16.0 + 36.0 + 8.0 + 34.0 + 10.0 + 34.0);

/// The place of each on the map, as large as fits.
fn map(all: &[[f32; 4]], a: Rect) -> Vec<Rect> {
    let edge = |i: usize, f: fn(f32, f32) -> f32, from: f32| all.iter().map(|p| p[i]).fold(from, f);
    let (x0, y0) = (edge(0, f32::min, f32::MAX), edge(1, f32::min, f32::MAX));
    let (w, h) = ((edge(2, f32::max, f32::MIN) - x0).max(1.0), (edge(3, f32::max, f32::MIN) - y0).max(1.0));
    let k = (a.w / w).min(a.h / h);
    let (dx, dy) = (a.x + (a.w - w * k) * 0.5, a.y + (a.h - h * k) * 0.5);
    all.iter().map(|p| Rect::new(dx + (p[0] - x0) * k, dy + (p[1] - y0) * k, (p[2] - p[0]) * k, (p[3] - p[1]) * k).inset(2.5)).collect()
}

pub fn draw(ui: &mut Ui, a: Rect, m: &Model) {
    let t = ui.t;
    let title = ui.tr(S::ScreensLabel);
    ui.d.text(title, STRONG, Rect::new(a.x + 2.0, a.y - 2.0, a.w, 22.0), Align::Left, t.text);
    let places: Vec<[f32; 4]> = m.displays.iter().map(|d| d.place).collect();
    let lit = m.displays.iter().filter(|d| d.state == Lit::On).count();
    for (i, (d, r)) in m.displays.iter().zip(map(&places, Rect::new(a.x, a.y + 28.0, a.w, MAP))).enumerate() {
        let on = d.state == Lit::On;
        let last = on && lit == 1;
        let state = ui.tr(match d.state {
            Lit::On if last => S::StaysOn,
            Lit::On => S::Lit,
            Lit::Black => S::Black,
            Lit::Off => S::Disabled,
        });
        let nid = id(("display", &d.device));
        let touch = ui.node(Node {
            id: nid,
            rect: r,
            role: Role::Toggle,
            label: format!("{} {}, {state}", S::Screen.get(ui.lang), i + 1),
            action: (!last).then(|| Action::TurnDisplay(d.device.clone())),
            alt: None,
            checked: Some(on),
            range: None,
        });
        let (fill, ink) = match d.state {
            Lit::On => (t.text.alpha(0.88), if t.dark { Color::hex(0x14161b) } else { Color::WHITE }),
            Lit::Black => (Color::BLACK.alpha(0.88), Color::WHITE.alpha(0.75)),
            Lit::Off => (Color::BLACK.alpha(0.16), t.text_dim),
        };
        ui.d.fill(r, 9.0, fill);
        if !on {
            ui.d.stroke(r, 9.0, 1.2, t.text.alpha(if d.state == Lit::Black { 0.35 } else { 0.22 }));
        }
        ui.wash(r, 9.0, touch, ink);
        let (_, y) = r.center();
        ui.d.text(&(i + 1).to_string(), NUMBER, Rect::new(r.x, y - 24.0, r.w, 30.0), Align::Center, ink);
        ui.d.text(state, CAPTION, Rect::new(r.x + 3.0, y + 6.0, r.w - 6.0, 16.0), Align::Center, ink.fade(0.8));
        ui.focus_ring(nid, r, 9.0);
    }

    // How: black, or gone.
    let y = a.y + 28.0 + MAP + 16.0;
    let w = a.w * 0.5;
    ui.d.fill(Rect::new(a.x, y, a.w, 36.0), 11.0, t.track.fade(0.75));
    for (i, (s, disable)) in [(S::TurnBlack, false), (S::TurnOff, true)].into_iter().enumerate() {
        let r = Rect::new(a.x + i as f32 * w, y, w, 36.0).inset(3.0);
        let on = m.disable == disable;
        let label = ui.tr(s);
        let nid = id(("how", i));
        let touch = ui.node(Node {
            id: nid,
            rect: r,
            role: Role::Choice,
            label: label.into(),
            action: Some(Action::Set("displays.disable", Setting::Flag(disable))),
            alt: None,
            checked: Some(on),
            range: None,
        });
        if on {
            ui.d.fill(r, 9.0, t.text.alpha(0.20));
        } else {
            ui.wash(r, 9.0, touch, t.text);
        }
        ui.d.text(label, if on { BODY_MEDIUM } else { BODY }, r, Align::Center, t.text);
        ui.focus_ring(nid, r, 9.0);
    }
    let hint = ui.tr(if m.disable { S::TurnOffHint } else { S::TurnBlackHint });
    ui.d.paragraph(hint, CAPTION, a.x + 4.0, y + 42.0, a.w - 8.0, t.text_dim);
    ui.label(id("how-hint"), Rect::new(a.x, y + 42.0, a.w, 32.0), hint.into());

    let all = lit == m.displays.len();
    let label = ui.tr(if all { S::OthersOff } else { S::AllOn });
    let r = Rect::new(a.x, y + 36.0 + 8.0 + 34.0 + 10.0, a.w, 34.0);
    ui.d.fill(r, 17.0, t.card);
    if m.displays.len() > 1 {
        let nid = id("others");
        let touch = ui.button(nid, r, label, Action::TurnOthers);
        ui.wash(r, 17.0, touch, t.text);
        ui.focus_ring(nid, r, 17.0);
    }
    let ink = if m.displays.len() > 1 { t.text } else { t.text_dim.fade(0.6) };
    let tw = ui.d.measure(label, BODY_MEDIUM, 300.0);
    let (x, _) = r.center();
    ui.d.glyph(if all { Glyph::Moon } else { Glyph::Sun }, Rect::new(x - tw * 0.5 - 13.0, r.y + 9.0, 16.0, 16.0), ink);
    ui.d.text(label, BODY_MEDIUM, r.translate(9.0, 0.0), Align::Center, ink);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_keeps_the_monitors_in_their_order() {
        let a = Rect::new(10.0, 20.0, 400.0, 150.0);
        let r = map(&[[-1920.0, 512.0, 0.0, 1592.0], [0.0, 0.0, 3440.0, 1440.0], [3440.0, 0.0, 6000.0, 1440.0]], a);
        assert!(r[0].right() < r[1].x && r[1].right() < r[2].x);
        assert!(r.iter().all(|r| r.x >= a.x && r.right() <= a.right() && r.y >= a.y && r.bottom() <= a.bottom()));
    }
}
