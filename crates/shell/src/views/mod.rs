//! Pure drawing code: every view turns a model and a theme into a frame. None of them talks to Windows.

mod about;
pub mod bar;
pub mod calendar;
pub mod control;
pub mod desk;
pub mod displays;
pub mod dock;
pub mod files;
pub mod frame;
mod goings;
pub mod launcher;
pub mod menu;
pub mod music;
pub mod network;
pub mod notices;
pub mod panel;
pub mod player;
pub mod power;
pub mod probe;
pub mod servers;
pub mod settings;
pub mod snow;
pub mod switcher;
pub mod tasks;
pub mod terminal;
pub mod widgets;

use oedess_core::geom::Rect;
use oedess_core::motion::Spring;

use oedess_core::color::Color;

use crate::gfx::GlassSpec;
use crate::gfx::draw::IconDraw;
use crate::gfx::glyphs::Glyph;
use crate::model::TrayIcon;
use crate::ui::Ui;

/// Room around a floating pane for its shadow.
pub const MARGIN: f32 = 32.0;

/// The opening motion shared by every popup: it slides a few pixels into place while fading in.
pub struct Reveal(Spring, f32, Option<(f32, f32)>);

impl Default for Reveal {
    fn default() -> Self {
        let mut s = Spring::new(0.0, 0.26, 0.86);
        s.target = 1.0;
        Self(s, -12.0, None)
    }
}

impl Reveal {
    /// Skips the motion.
    pub fn done() -> Self {
        Self(Spring::new(1.0, 0.26, 0.86), 0.0, None)
    }

    /// For what opens above the dock.
    pub fn rising() -> Self {
        Self(Self::default().0, 12.0, None)
    }

    /// For what grows out of something of this size, at the middle of its upper edge.
    pub fn growing(from: (f32, f32)) -> Self {
        let mut s = Spring::new(0.0, 0.34, 0.80);
        s.target = 1.0;
        Self(s, 0.0, Some(from))
    }

    /// Stopped on its way.
    pub fn held(from: (f32, f32), at: f32) -> Self {
        Self(Spring::new(at, 0.34, 0.80), 0.0, Some(from))
    }

    /// What it grows out of, where it is now, and how far that is, a little past 1 at times.
    pub fn grow(&mut self, ui: &mut Ui, r: Rect) -> (Rect, Rect, f32) {
        if ui.still {
            self.0.jump(self.0.target);
        }
        ui.moving |= self.0.step(ui.dt);
        let (w, h) = self.2.unwrap_or((r.w, r.h));
        let from = Rect::new(r.center().0 - w * 0.5, r.y, w, h);
        (from, from.toward(&r, self.0.value.max(0.0)), self.0.value)
    }

    pub fn close(&mut self) {
        self.0.target = 0.0;
        self.0.response = if self.2.is_some() { 0.20 } else { 0.11 };
        self.0.damping = 1.0;
    }

    pub fn closed(&self) -> bool {
        self.0.target == 0.0 && self.0.value < 0.02
    }

    /// Leaves `ui` offset so that what follows comes in. Says how far it has come.
    pub fn come(&mut self, ui: &mut Ui) -> f32 {
        if ui.still {
            self.0.jump(self.0.target);
        }
        ui.moving |= self.0.step(ui.dt);
        let k = self.0.value;
        ui.d.opacity = (k * 1.4).clamp(0.0, 1.0);
        ui.d.offset = (0.0, (1.0 - k) * self.1);
        k.clamp(0.0, 1.0)
    }

    /// Draws the pane, whose content moves with it.
    pub fn pane(&mut self, ui: &mut Ui, r: Rect) {
        let glass = ui.t.panel;
        self.slab(ui, r, glass);
    }

    /// The same for a window that stays.
    pub fn window(&mut self, ui: &mut Ui, r: Rect) {
        let glass = ui.t.window;
        self.slab(ui, r, glass);
    }

    fn slab(&mut self, ui: &mut Ui, r: Rect, glass: oedess_core::style::Optics) {
        let sweep = self.come(ui);
        let t = ui.t;
        // The curved edge of a large pane would leave nothing flat to read on in a small one.
        let bezel = glass.bezel.min(r.w.min(r.h) * 0.14);
        ui.d.glass(GlassSpec {
            rect: r,
            second: None,
            radius: t.panel_radius,
            reach: 0.0,
            optics: oedess_core::style::Optics { sweep, bezel, ..glass },
            picture: ui.picture,
            calm: 1.0,
            shadow: t.shadow,
            opacity: 1.0,
        });
        if t.high_contrast {
            ui.d.stroke(r, t.panel_radius, 2.0, t.text);
        }
    }
}

/// Drawn again, with the pixels they never had. A mouse that sleeps does not say how charged it is, and stays the same mouse.
fn redrawn(t: &TrayIcon) -> Option<Glyph> {
    let mouse = |tip| oedess_core::icon::is_mouse(&t.program, tip);
    match t.level {
        Some(_) => Some(if mouse(&t.tip) { Glyph::Mouse } else { Glyph::Bolt }),
        None => mouse("").then_some(Glyph::Mouse),
    }
}

/// The notification icon of an application, over something that `ink` reads well on.
fn tray_icon(ui: &mut Ui, t: &TrayIcon, r: Rect, ink: Color, opacity: f32) {
    if let Some(glyph) = redrawn(t) {
        return ui.d.glyph(glyph, r.inset(-1.0), ink.fade(opacity));
    }
    let Some(id) = t.icon else { return ui.d.glyph(Glyph::App, r, ink.alpha(ink.a * opacity * 0.7)) };
    // Windows expects these to sit on a taskbar, whose colour is not ours.
    let lost = ui.d.icons.info(id).is_some_and(|i| i.lost_on(ink.r > 0.5));
    let (glyph, ink) = if lost { (-1.0, ink) } else { (0.0, Color::WHITE) };
    // They are drawn pixel by pixel: half a pixel off, and they blur.
    let rect = ui.d.snap(if t.fine { Rect { w: r.w + 1.0, h: r.h + 1.0, ..r } } else { r });
    ui.d.icon(IconDraw { id, rect, radius: 0.0, glyph, ink, opacity });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mouse_stays_the_same_while_it_sleeps() {
        let icon = |program: &str, tip: &str, level| TrayIcon { program: program.into(), tip: tip.into(), level, ..TrayIcon::default() };
        assert!(redrawn(&icon("openmouse-bridge", "OpenMouse", None)) == Some(Glyph::Mouse));
        assert!(redrawn(&icon("openmouse-bridge", "66%", Some(0.66))) == Some(Glyph::Mouse));
        assert!(redrawn(&icon("headset", "5 %", Some(0.05))) == Some(Glyph::Bolt));
        // Another program may only be talking about one.
        assert!(redrawn(&icon("steam", "Mouse settings", None)).is_none());
    }
}
