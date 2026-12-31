//! The computer is about to go out. Asked over the whole screen, with buttons too large to be missed or pressed by mistake.

use std::f32::consts::TAU;

use oedess_core::color::Color;
use oedess_core::geom::Rect;
use oedess_core::style::{Light, Optics};
use oedess_core::text::S;

use super::Reveal;
use super::dock::draw_icon;
use crate::gfx::GlassSpec;
use crate::gfx::atlas::{TextStyle, Weight};
use crate::gfx::draw::Align;
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Leaving, SystemOp};
use crate::ui::{BODY, Id, Node, Role, Ui, id};

const DISC: f32 = 132.0;
const HEAD: TextStyle = TextStyle::new(40.0, Weight::Semibold);
const NOTE: TextStyle = TextStyle::new(16.0, Weight::Regular);
const SAY: TextStyle = TextStyle::new(16.0, Weight::Semibold);
const BUTTON: (f32, f32) = (196.0, 52.0);
const ICON: f32 = 36.0;
/// Icons of open programs, at most.
const ICONS: usize = 12;
const ROUND: f32 = 58.0;
const APART: f32 = 116.0;

/// Everything that can be done from here.
const OPS: [SystemOp; 5] = [SystemOp::Lock, SystemOp::Sleep, SystemOp::SignOut, SystemOp::Restart, SystemOp::ShutDown];

/// The button that does it: where the focus starts.
pub fn sure() -> Id {
    id("sure")
}

/// How it looks, and what it is called.
pub fn face(op: SystemOp) -> (Glyph, S) {
    match op {
        SystemOp::Lock => (Glyph::Padlock, S::DoLock),
        SystemOp::Sleep => (Glyph::Moon, S::DoSleep),
        SystemOp::SignOut => (Glyph::SignOut, S::DoSignOut),
        SystemOp::Restart => (Glyph::Restart, S::DoRestart),
        _ => (Glyph::Power, S::DoShutDown),
    }
}

/// The question, and what will happen in a moment.
fn words(op: SystemOp) -> (S, S) {
    match op {
        SystemOp::Sleep => (S::AskSleep, S::InSleep),
        SystemOp::SignOut => (S::AskSignOut, S::InSignOut),
        SystemOp::Restart => (S::AskRestart, S::InRestart),
        _ => (S::AskShutDown, S::InShutDown),
    }
}

/// Of the button that does it, and of what is written on it.
fn colors(op: SystemOp) -> (Color, Color) {
    let (c, ink) = match op {
        SystemOp::Sleep => (0x6d64f0, 0xffffff),
        SystemOp::SignOut => (0x2f7fe8, 0xffffff),
        SystemOp::Restart => (0xffb340, 0x201500),
        _ => (0xe5432e, 0xffffff),
    };
    (Color::hex(c), Color::hex(ink))
}

pub fn draw(ui: &mut Ui, reveal: &mut Reveal, (w, h): (f32, f32), l: &Leaving) {
    let t = ui.t;
    let come = reveal.come(ui);
    ui.d.offset = (0.0, 0.0);
    // All of the screen, out of focus. Its edges are far outside: there is nothing to see of them.
    let solid = t.panel.tint.a >= 1.0;
    let fog = Optics {
        hollow: 0.0,
        bezel: 0.5,
        refraction: 0.0,
        dispersion: 0.0,
        frost: 1.0,
        saturation: 1.15,
        tint: if solid { t.panel.tint } else { Color::BLACK.alpha(0.38) },
        rim: 0.0,
        light: Light::Plain,
        sweep: 1.0,
    };
    glass(ui, Rect::new(0.0, 0.0, w, h).inset(-40.0), 0.0, fog, 0.0);

    let (glyph, does) = face(l.op);
    let (asks, soon) = words(l.op);
    let (paint, on_paint) = if t.high_contrast { (t.accent, t.on_accent) } else { colors(l.op) };
    let open = if l.op == SystemOp::Sleep { &[][..] } else { &l.open[..] };
    let icons = open.len().min(ICONS);
    let row = if icons > 0 { ICON + 26.0 } else { 0.0 };
    let tall = DISC + 34.0 + 48.0 + 10.0 + 24.0 + row + 40.0 + BUTTON.1;
    let foot = h - 142.0;
    let (cx, mut y) = (w * 0.5, ((foot - tall) * 0.5).max(24.0));
    ui.d.offset = (0.0, (1.0 - come) * 26.0);

    // The sign, and the time that is left around it.
    let disc = Rect::new(cx - DISC * 0.5, y, DISC, DISC);
    if !t.high_contrast {
        ui.d.shadow(disc, None, DISC * 0.5, 46.0, 0.0, 0.0, paint.alpha(0.55));
    }
    glass(ui, disc, DISC * 0.5, Optics { sweep: come, bezel: 26.0, ..t.panel }, t.shadow);
    ui.d.glyph(glyph, disc.inset(36.0), t.text);
    if let Some((left, whole)) = l.left {
        let n = whole.clamp(12, 60);
        for i in 0..n {
            let (sin, cos) = (i as f32 / n as f32 * TAU).sin_cos();
            let on = i * whole < left * n;
            let (x, y) = (cx + sin * (DISC * 0.5 + 15.0), disc.center().1 - cos * (DISC * 0.5 + 15.0));
            let d = if on { 4.5 } else { 3.0 };
            ui.d.fill(Rect::new(x - d * 0.5, y - d * 0.5, d, d), d * 0.5, if on { t.text } else { t.text.alpha(0.28) });
        }
    }
    y = disc.bottom() + 34.0;

    let line = |y: f32, h: f32| Rect::new(24.0, y, w - 48.0, h);
    let s = ui.tr(asks);
    ui.d.text(s, HEAD, line(y, 48.0), Align::Center, t.text);
    ui.label(id("asks"), line(y, 48.0), s.into());
    y += 58.0;
    let mut note = match (l.op, open) {
        (SystemOp::Sleep, _) => ui.tr(S::KeepsWork).to_owned(),
        (_, []) => ui.tr(S::SaveWork).to_owned(),
        (_, [(name, _)]) => format!("{} {}", ui.tr(S::OneOpen).replace("{}", name), ui.tr(S::SaveWork)),
        (_, all) => format!("{} {}", ui.tr(S::ManyOpen).replace("{}", &all.len().to_string()), ui.tr(S::SaveWork)),
    };
    if let Some((left, _)) = l.left {
        note = format!("{}. {note}", ui.tr(soon).replace("{}", &left.to_string()));
    }
    ui.d.text(&note, NOTE, line(y, 24.0), Align::Center, t.text.alpha(0.78));
    ui.label(id("note"), line(y, 24.0), note);
    y += 24.0;
    if icons > 0 {
        y += 26.0;
        let step = ICON + 14.0;
        let x = cx - (icons as f32 * step - 14.0) * 0.5;
        for (i, (_, icon)) in open.iter().take(icons).enumerate() {
            draw_icon(ui, *icon, Glyph::App, Rect::new(x + i as f32 * step, y, ICON, ICON));
        }
        y += ICON;
    }
    y += 40.0;

    let radius = BUTTON.1 * 0.5;
    let no = Rect::new(cx - BUTTON.0 - 8.0, y, BUTTON.0, BUTTON.1);
    let yes = Rect::new(cx + 8.0, y, BUTTON.0, BUTTON.1);
    let (s, nid) = (ui.tr(S::Cancel), id("no"));
    glass(ui, no, radius, Optics { sweep: come, bezel: 14.0, ..t.panel }, t.shadow * 0.7);
    let touch = ui.button(nid, no, s, Action::Cancel);
    ui.wash(no, radius, touch, t.text);
    ui.d.text(s, SAY, no, Align::Center, t.text);
    ui.focus_ring(nid, no, radius);
    let s = ui.tr(does);
    let touch = ui.button(sure(), yes, s, Action::System(l.op));
    ui.d.shadow(yes, None, radius, 20.0, 6.0, 0.0, paint.alpha(0.40));
    ui.d.gradient(yes, radius, paint.mix(Color::WHITE, 0.10), paint);
    ui.wash(yes, radius, touch, on_paint);
    ui.d.text(s, SAY, yes, Align::Center, on_paint);
    ui.focus_ring(sure(), yes, radius);

    // Something else after all.
    ui.d.offset = (0.0, (1.0 - come) * 12.0);
    let x = cx - (OPS.len() - 1) as f32 * APART * 0.5;
    for (i, op) in OPS.into_iter().enumerate() {
        let (glyph, name) = face(op);
        let r = Rect::new(x + i as f32 * APART - ROUND * 0.5, foot, ROUND, ROUND);
        let (nid, name, on) = (id(("instead", i)), ui.tr(name), op == l.op);
        let radius = ROUND * 0.5;
        glass(ui, r, radius, Optics { sweep: come, bezel: 16.0, ..t.panel }, t.shadow * 0.6);
        let touch = ui.node(Node {
            id: nid,
            rect: Rect { h: r.h + 26.0, ..r },
            role: Role::Choice,
            label: name.into(),
            action: Some(if op == SystemOp::Lock { Action::System(op) } else { Action::Power(op) }),
            alt: None,
            checked: Some(on),
            range: None,
        });
        if on {
            ui.d.fill(r.inset(1.0), radius - 1.0, t.text);
        }
        let ink = if on { Color::hex(0x15171c) } else { t.text };
        ui.wash(r, radius, touch, ink);
        ui.d.glyph(glyph, r.inset(18.0), ink);
        ui.focus_ring(nid, r, radius);
        let name_at = Rect::new(r.x - APART * 0.5 + ROUND * 0.5, r.bottom() + 9.0, APART, 18.0);
        ui.d.text(name, BODY, name_at, Align::Center, t.text.alpha(if on { 1.0 } else { 0.72 }));
    }
    (ui.d.opacity, ui.d.offset) = (1.0, (0.0, 0.0));
}

fn glass(ui: &mut Ui, rect: Rect, radius: f32, optics: Optics, shadow: f32) {
    let picture = ui.picture;
    ui.d.glass(GlassSpec { rect, second: None, radius, reach: 0.0, optics, picture, calm: 1.0, shadow, opacity: 1.0 });
}
