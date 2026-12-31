//! Turns the configuration into concrete numbers and colours for the views.

use crate::color::Color;
use crate::config::{Appearance, Config, Edge, GlassMode, IconLook, Lens, Mirror, Shape, Spot, Style};

/// How light plays on the glass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    /// Caught by the rim, from the upper left.
    Plain,
    /// Clear glass with a thick edge that shines all around and mirrors what is next to it.
    Clear,
    /// Coloured like a film of oil, with veils of an aurora, and a lamp that follows the pointer.
    Aurora,
}

/// Optical recipe of the glass. Lengths are in device-independent pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Optics {
    /// Width of the curved edge that bends light.
    pub bezel: f32,
    /// How far the edge pulls the background, relative to the bezel. Past 1, the whole slab is a lens.
    pub refraction: f32,
    /// Colour fringing at the edge, 0..=1.
    pub dispersion: f32,
    /// Blur of the flat part: 0 is a clear pane, 0.5 enough to read on it, 1 a fog.
    pub frost: f32,
    pub saturation: f32,
    pub tint: Color,
    /// Brightness of the light caught by the rim.
    pub rim: f32,
    pub light: Light,
    /// How far a gleam has crossed the glass, 0..=1. Nothing shows at either end.
    pub sweep: f32,
    /// How hollow its middle is, 0..=1: it makes things smaller there, as the edge makes them larger.
    pub hollow: f32,
}

/// How the menu bar sits on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarShape {
    /// Edge to edge, straight on the wallpaper.
    Clear,
    /// Separate floating pills.
    Islands,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub high_contrast: bool,
    pub text: Color,
    pub text_dim: Color,
    pub accent: Color,
    /// Text drawn on top of the accent colour.
    pub on_accent: Color,
    pub hover: Color,
    pub press: Color,
    pub card: Color,
    pub track: Color,
    pub hairline: Color,
    pub shadow: f32,
    /// The glass that reflects the pointer.
    pub mirror: Mirror,
    /// Of small buttons. See `Optics`.
    pub hollow: f32,
    pub panel: Optics,
    pub window: Optics,
    pub dock: Optics,
    pub bar: Optics,
    pub music: Optics,
    pub desktop: Optics,
    /// The most frosted of all: what pictures are prepared for.
    pub frost: f32,

    pub bar_shape: BarShape,
    pub bar_height: f32,
    pub bar_margin: f32,

    pub icon_size: f32,
    pub magnification: f32,
    pub icon_look: IconLook,
    pub icon_gap: f32,
    pub dock_pad: f32,
    pub dock_margin: f32,
    pub dock_edge: Edge,
    pub dock_radius: f32,
    /// Corner radius of an icon, as a fraction of its size.
    pub icon_radius: f32,
    /// Keep the trash in its own drop of glass, fused to the dock when they get close.
    pub split_dock: bool,
    /// Width of the running indicator (a dot when equal to its 4 px height).
    pub indicator: f32,
    pub panel_radius: f32,
}

/// What the system tells us, read once and refreshed on change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct System {
    pub dark: bool,
    pub accent: Color,
    pub transparency: bool,
    pub high_contrast: bool,
    pub animations: bool,
}

impl Default for System {
    fn default() -> Self {
        Self { dark: true, accent: Color::hex(0x3d8bff), transparency: true, high_contrast: false, animations: true }
    }
}

impl Theme {
    /// How much lower than the bar the pill of the music is, above and below: among other pills, it is one of them.
    pub fn island_inset(&self) -> f32 {
        if self.bar_shape == BarShape::Islands { 0.0 } else { 2.0 }
    }

    pub fn resolve(c: &Config, sys: &System) -> Self {
        let dark = match c.appearance {
            Appearance::Auto => sys.dark,
            Appearance::Dark => true,
            Appearance::Light => false,
        };
        let solid = c.glass.mode == GlassMode::Solid || !sys.transparency || sys.high_contrast;
        let accent = Color::parse(&c.accent).unwrap_or(sys.accent).alpha(1.0);
        let ink = if dark { Color::WHITE } else { Color::hex(0x101216) };
        let base = if dark { Color::hex(0x1a1d23) } else { Color::hex(0xf4f6f9) };

        // (bezel, refraction, dispersion, frost, tint of the dock and of what holds text, rim)
        let (bezel, refraction, dispersion, frost, tints, rim): (f32, f32, f32, f32, (f32, f32), f32) = match c.style {
            Style::Onde => (30.0, 1.2, 0.20, 0.20, (0.08, 0.14), 1.0),
            Style::Cupertino => (23.0, 1.0, 0.14, 0.42, (0.14, 0.20), 0.90),
            Style::Ilots => (18.0, 0.9, 0.08, 0.26, (0.16, 0.22), 0.70),
            Style::Cristal => (32.0, 1.3, 0.22, 0.12, (0.03, 0.08), 1.1),
            Style::Aurore => (32.0, 1.2, 0.26, 0.20, (0.06, 0.13), 1.1),
        };
        let light = match c.style {
            Style::Cristal => Light::Clear,
            Style::Aurore => Light::Aurora,
            _ => Light::Plain,
        };
        // The settings go from nothing to twice what a style asks for: there is room on both sides.
        let all = &c.glass.all;
        let optics = |own: &Lens, tint: f32, k_bezel: f32| {
            let twice = |own: Option<f32>, all: Option<f32>| own.or(all).unwrap_or(0.5) * 2.0;
            let refraction = own.refraction.or(all.refraction).map_or(refraction, |r| r * 2.0);
            // A stronger lens is a thicker one: more of it is curved.
            let bezel = bezel * (1.0 + 1.2 * (refraction - 1.0).max(0.0)) * twice(own.edge, all.edge);
            let hue = own.tint_color.as_ref().or(all.tint_color.as_ref()).and_then(|c| Color::parse(c));
            // What holds text is as many layers of the same tint as the style wants, and only solid when the dock is.
            let layers = ((1.0 - tint).ln() / (1.0 - tints.0).ln()).clamp(1.0, 3.0);
            let t = match (own.tint, all.tint) {
                (Some(t), _) => t,
                (_, Some(t)) => 1.0 - (1.0 - t).powf(layers),
                // A colour that was chosen is meant to be seen.
                _ if hue.is_some() => tint.max(0.30),
                _ => tint,
            };
            let base = hue.map_or(base, |c| written_on(c, dark));
            Optics {
                bezel: bezel * k_bezel,
                refraction,
                dispersion: own.dispersion.or(all.dispersion).unwrap_or(dispersion),
                frost: own.blur.or(all.blur).unwrap_or(frost),
                saturation: 1.8 * twice(own.vivid, all.vivid),
                tint: base.alpha(if solid { 1.0 } else { t }),
                rim: if sys.high_contrast { 0.0 } else { rim * twice(own.shine, all.shine) },
                light: if sys.high_contrast || solid { Light::Plain } else { light },
                sweep: 1.0,
                hollow: 0.0,
            }
        };

        let (icon, mag, look, gap, pad, margin) = match c.style {
            Style::Onde => (50.0, 1.55, IconLook::Tile, 10.0, 9.0, 8.0),
            Style::Cupertino => (52.0, 1.5, IconLook::Tile, 8.0, 8.0, 6.0),
            Style::Ilots => (36.0, 1.0, IconLook::Mono, 8.0, 7.0, 8.0),
            Style::Cristal => (52.0, 1.5, IconLook::Tile, 8.0, 10.0, 8.0),
            Style::Aurore => (50.0, 1.55, IconLook::Tile, 10.0, 10.0, 9.0),
        };
        let islands = match c.bar.shape {
            Shape::Auto => matches!(c.style, Style::Ilots | Style::Aurore),
            shape => shape == Shape::Islands,
        };
        let g = &c.glass;
        let (panel, dock) = (optics(&g.panels, tints.1, 1.0), optics(&g.dock, tints.0, 1.0));
        let (bar, music) = (optics(&g.bar, tints.0 * 1.15, 0.6), optics(&g.music, tints.1, 1.0));
        // On a large pane a thick edge looks like a second frame inside of the first: it stays thin.
        let mut window = optics(&g.windows, tints.1, 0.5);
        // And hold more to read.
        if g.windows.blur.or(all.blur).is_none() {
            window.frost += 0.08;
        }
        // Cards lie flat on the wallpaper. A panel that floats bends what is behind; so many lenses side by side only make smears.
        let mut desktop = optics(&g.desktop, tints.1, 0.6);
        if g.desktop.refraction.is_none() {
            desktop.refraction *= 0.45;
        }
        desktop.dispersion = g.desktop.dispersion.unwrap_or(0.0);
        let icon_size = c.dock.icon_size.unwrap_or(icon);
        let icon_radius = match c.style {
            Style::Onde | Style::Aurore => 0.30,
            Style::Cristal => 0.27,
            _ => 0.25,
        };

        Self {
            dark,
            hollow: if solid { 0.0 } else { c.glass.hollow },
            high_contrast: sys.high_contrast,
            text: ink.alpha(if sys.high_contrast { 1.0 } else { 0.96 }),
            text_dim: ink.alpha(if sys.high_contrast {
                1.0
            } else if dark {
                0.68
            } else {
                0.70
            }),
            accent,
            on_accent: if accent.contrast(Color::WHITE) >= 3.0 { Color::WHITE } else { Color::hex(0x101216) },
            hover: ink.alpha(if dark { 0.12 } else { 0.08 }),
            press: ink.alpha(if dark { 0.20 } else { 0.14 }),
            card: if dark { Color::WHITE.alpha(0.055) } else { Color::WHITE.alpha(0.42) },
            track: ink.alpha(if dark { 0.16 } else { 0.13 }),
            hairline: ink.alpha(if sys.high_contrast {
                1.0
            } else if dark {
                0.13
            } else {
                0.10
            }),
            shadow: if dark { 0.38 } else { 0.22 },
            frost: [panel, window, dock, bar, music, desktop].iter().fold(0.0, |f, o| o.frost.max(f)),
            mirror: if solid { Mirror::Off } else { c.glass.mirror },
            panel,
            window,
            dock,
            bar,
            music,
            desktop,

            bar_shape: if islands { BarShape::Islands } else { BarShape::Clear },
            bar_height: c.bar.height.unwrap_or(if islands { 34.0 } else { 30.0 }),
            bar_margin: if islands { 8.0 } else { 0.0 },

            icon_size,
            magnification: c.dock.magnification.unwrap_or(mag),
            icon_look: c.dock.icons.unwrap_or(look),
            icon_gap: gap,
            dock_pad: pad,
            dock_margin: margin,
            dock_edge: c.dock.position,
            // Concentric with the icons: outer radius = inner radius + padding.
            dock_radius: icon_size * icon_radius + pad + 2.0,
            icon_radius,
            split_dock: matches!(c.style, Style::Onde | Style::Aurore),
            indicator: if matches!(c.style, Style::Cupertino | Style::Cristal) { 4.0 } else { 12.0 },
            panel_radius: c.roundness.unwrap_or(0.5)
                * 2.0
                * match c.style {
                    Style::Ilots => 14.0,
                    Style::Cristal => 26.0,
                    Style::Aurore => 24.0,
                    _ => 20.0,
                },
        }
    }

    pub fn optics(&self, spot: Spot) -> &Optics {
        match spot {
            Spot::All | Spot::Dock => &self.dock,
            Spot::Bar => &self.bar,
            Spot::Panels => &self.panel,
            Spot::Windows => &self.window,
            Spot::Music => &self.music,
            Spot::Desktop => &self.desktop,
        }
    }
}

/// The nearest shade of a colour that the text of the theme can be read on.
fn written_on(mut c: Color, dark: bool) -> Color {
    let (text, away, least) = if dark { (Color::WHITE, Color::BLACK, 5.5) } else { (Color::BLACK, Color::WHITE, 8.0) };
    for _ in 0..40 {
        if c.contrast(text) >= least {
            break;
        }
        c = c.mix(away, 0.08);
    }
    c.alpha(1.0)
}

/// The brightest grey that white text can be read on, and by symmetry the darkest one for black text.
pub const LEGIBLE: f32 = 0.56;

/// What glass that carries text makes of the brightness behind it: dark places stay as they are under white text, and bright
/// ones level off before it gets lost. The shader does the same.
pub fn calmed(luma: f32, dark: bool) -> f32 {
    let curve = |v: f32| LEGIBLE * (1.0 - (-v / LEGIBLE).exp());
    if dark { curve(luma) } else { 1.0 - curve(1.0 - luma) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> impl Iterator<Item = (Config, System)> {
        Style::ALL.iter().flat_map(|&style| {
            [true, false].into_iter().map(move |dark| (Config { style, ..Config::default() }, System { dark, ..System::default() }))
        })
    }

    #[test]
    fn panel_text_stays_readable_over_the_worst_background() {
        for (c, s) in all() {
            let t = Theme::resolve(&c, &s);
            let worst = if t.dark { Color::WHITE } else { Color::BLACK };
            let v = calmed(worst.r, t.dark);
            let bg = Color::rgba(v, v, v, 1.0).mix(t.panel.tint.alpha(1.0), t.panel.tint.a);
            let ratio = bg.mix(t.text.alpha(1.0), t.text.a).contrast(bg);
            assert!(ratio >= 4.5, "{:?} dark={}: {ratio}", c.style, s.dark);
        }
    }

    #[test]
    fn turning_off_transparency_makes_everything_opaque() {
        let t = Theme::resolve(&Config::default(), &System { transparency: false, ..System::default() });
        assert_eq!((t.panel.tint.a, t.dock.tint.a), (1.0, 1.0));
    }

    #[test]
    fn text_on_the_accent_is_readable_for_any_accent() {
        for hex in ["#ffee00", "#0a0a0a", "#3d8bff", "#ffffff", "#888888"] {
            let t = Theme::resolve(&Config { accent: hex.into(), ..Config::default() }, &System::default());
            assert!(t.on_accent.contrast(t.accent) >= 3.0, "{hex}");
        }
    }

    #[test]
    fn the_user_wins_over_the_style() {
        let mut c = Config::default();
        (c.dock.icon_size, c.dock.icons, c.glass.all.tint) = (Some(64.0), Some(IconLook::Natural), Some(0.0));
        let t = Theme::resolve(&c, &System::default());
        assert_eq!((t.icon_size, t.icon_look, t.dock.tint.a), (64.0, IconLook::Natural, 0.0));
    }

    #[test]
    fn the_bar_can_be_of_another_shape_than_the_style_has_it() {
        for (mut c, sys) in all() {
            let own = Theme::resolve(&c, &sys);
            for (shape, want) in [(Shape::Line, BarShape::Clear), (Shape::Islands, BarShape::Islands), (Shape::Auto, own.bar_shape)] {
                c.bar.shape = shape;
                let t = Theme::resolve(&c, &sys);
                assert_eq!((t.bar_shape, t.bar_margin > 0.0), (want, want == BarShape::Islands));
                // Nothing else is.
                assert_eq!((t.icon_look, t.icon_size, t.dock), (own.icon_look, own.icon_size, own.dock));
            }
        }
    }

    #[test]
    fn a_place_wins_over_everywhere_and_leaves_the_others_alone() {
        let mut c = Config::default();
        (c.glass.all.blur, c.glass.dock.blur, c.glass.music.tint) = (Some(0.2), Some(0.9), Some(0.7));
        let t = Theme::resolve(&c, &System::default());
        assert_eq!((t.dock.frost, t.panel.frost, t.bar.frost, t.frost), (0.9, 0.2, 0.2, 0.9));
        assert_eq!(t.music.tint.a, 0.7);
        assert!(t.panel.tint.a < 0.7);
    }

    #[test]
    fn text_is_readable_on_a_tint_of_any_colour() {
        for hex in ["#ffee00", "#0a0a0a", "#3d8bff", "#ffffff", "#ff0000"] {
            for (mut c, s) in all() {
                (c.glass.all.tint_color, c.glass.all.tint) = (Some(hex.into()), Some(1.0));
                let t = Theme::resolve(&c, &s);
                assert!(t.panel.tint.contrast(t.text.alpha(1.0)) >= 4.5, "{hex} dark={}", s.dark);
            }
        }
    }

    #[test]
    fn every_setting_of_the_glass_has_room_on_both_sides() {
        for (c, s) in all() {
            let with = |v: f32| {
                let mut c = c.clone();
                (c.glass.all.refraction, c.glass.all.blur, c.glass.all.tint) = (Some(v), Some(v), Some(v));
                Theme::resolve(&c, &s)
            };
            let (none, own, full) = (with(0.0), Theme::resolve(&c, &s), with(1.0));
            for of in [|t: &Theme| t.panel, |t: &Theme| t.dock] {
                let (a, b, c) = (of(&none), of(&own), of(&full));
                assert!(a.refraction < b.refraction && b.refraction < c.refraction && b.bezel < c.bezel, "{own:?}");
                assert!(a.frost < b.frost && b.frost < c.frost && a.tint.a < b.tint.a && b.tint.a < c.tint.a, "{own:?}");
            }
        }
    }
}
