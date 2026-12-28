//! The draw list. Views describe a frame in device-independent pixels; this turns it into instances and submits them.

use oedess_core::color::Color;
use oedess_core::geom::Rect;
use oedess_core::style::Optics;
use windows::Win32::Graphics::Direct3D11::ID3D11RenderTargetView;
use windows::core::Result;

use super::Backdrop;
use super::atlas::{Atlas, TextStyle};
use super::device::{Gfx, Pass, Texture};
use super::glyphs::Glyph;
use super::icons::{IconId, Icons};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Inst {
    rect: [f32; 4],
    aux: [f32; 4],
    c0: [f32; 4],
    c1: [f32; 4],
    p: [f32; 4],
    q: [f32; 4],
}

const FILL: f32 = 0.0;
const STROKE: f32 = 1.0;
const SHADOW: f32 = 2.0;
const TEXT: f32 = 3.0;
const ICON: f32 = 4.0;
const GLASS: f32 = 5.0;
const CURVE: f32 = 6.0;
// See snow.hlsl.
const FLAKE: f32 = 11.0;
const PILE: f32 = 12.0;
const BALL: f32 = 13.0;
const BONE: f32 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pane {
    pub rect: [f32; 4],
    pub radius: f32,
    pub opacity: f32,
}

pub struct Target<'a> {
    pub rtv: &'a ID3D11RenderTargetView,
    /// Viewport size, pixels.
    pub size: (f32, f32),
    /// Viewport position inside the texture (only non-zero when several surfaces share one picture).
    pub origin: (f32, f32),
    pub scale: f32,
    pub clear: bool,
    /// uv = pixel * zw + xy
    pub backdrop: [f32; 4],
}

/// One pane of glass, possibly made of two bodies that melt together.
#[derive(Clone, Copy)]
pub struct GlassSpec {
    pub rect: Rect,
    pub second: Option<Rect>,
    pub radius: f32,
    /// Distance at which the two bodies start to join.
    pub reach: f32,
    pub optics: Optics,
    /// How much of the refracted picture to draw; the rest lets the system's own blur show through.
    pub picture: f32,
    /// Tames what is behind until text can be read on it: dims the bright parts for white text, lifts the dark ones for black.
    pub calm: f32,
    pub shadow: f32,
    pub opacity: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct IconDraw {
    pub id: IconId,
    pub rect: Rect,
    /// 0 keeps the icon's own outline.
    pub radius: f32,
    /// 0 = original colours, 1 = only the glyph, painted with `ink`, -1 = original colours, but greys turned into `ink`.
    pub glyph: f32,
    pub ink: Color,
    pub opacity: f32,
}

pub struct Draw<'a> {
    pub gfx: &'a Gfx,
    pub atlas: &'a mut Atlas,
    pub icons: &'a Icons,
    pub scale: f32,
    insts: Vec<Inst>,
    runs: Vec<(Pass, u32)>,
    /// Glass bodies whose background is left to the system: rectangle and radius in pixels, and how visible it must be.
    pub panes: Vec<Pane>,
    /// Multiplies the opacity of everything that follows.
    pub opacity: f32,
    pub offset: (f32, f32),
    /// The light the pointer carries: where, and how strong. For glass that has an eye for it.
    pub lamp: [f32; 3],
    /// This glass reflects the pointer.
    pub mirror: bool,
    pub accent: Color,
}

impl<'a> Draw<'a> {
    pub fn new(gfx: &'a Gfx, atlas: &'a mut Atlas, icons: &'a Icons, scale: f32) -> Self {
        Self {
            gfx,
            atlas,
            icons,
            scale,
            insts: Vec::with_capacity(128),
            runs: Vec::new(),
            panes: Vec::new(),
            opacity: 1.0,
            offset: (0.0, 0.0),
            lamp: [0.0; 3],
            mirror: false,
            accent: Color::WHITE,
        }
    }

    fn px(&self, r: Rect) -> [f32; 4] {
        let r = r.translate(self.offset.0, self.offset.1).scale(self.scale);
        [r.x, r.y, r.w, r.h]
    }

    /// The same rectangle on whole pixels.
    pub fn snap(&self, r: Rect) -> Rect {
        let at = |v: f32, o: f32| ((v + o) * self.scale).round() / self.scale - o;
        let long = |v: f32| (v * self.scale).round() / self.scale;
        Rect::new(at(r.x, self.offset.0), at(r.y, self.offset.1), long(r.w), long(r.h))
    }

    /// Snapped to whole pixels: straight edges stay sharp.
    fn snapped(&self, r: Rect) -> [f32; 4] {
        let [x, y, w, h] = self.px(r);
        let (l, t) = (x.round(), y.round());
        [l, t, (x + w).round() - l, (y + h).round() - t]
    }

    fn push(&mut self, pass: Pass, i: Inst) {
        self.insts.push(i);
        match self.runs.last_mut() {
            Some((p, n)) if *p == pass => *n += 1,
            _ => self.runs.push((pass, 1)),
        }
    }

    pub fn fill(&mut self, r: Rect, radius: f32, c: Color) {
        self.gradient(r, radius, c, c);
    }

    pub fn gradient(&mut self, r: Rect, radius: f32, top: Color, bottom: Color) {
        let i = Inst {
            rect: self.px(r),
            c0: top.fade(self.opacity).array(),
            c1: bottom.fade(self.opacity).array(),
            p: [radius * self.scale, 0.0, 0.0, 0.0],
            q: [0.0, 0.0, 0.0, FILL],
            ..Default::default()
        };
        self.push(Pass::Ui, i);
    }

    pub fn stroke(&mut self, r: Rect, radius: f32, width: f32, c: Color) {
        let i = Inst {
            rect: self.px(r),
            c0: c.fade(self.opacity).array(),
            p: [radius * self.scale, width * self.scale, 0.0, 0.0],
            q: [0.0, 0.0, 0.0, STROKE],
            ..Default::default()
        };
        self.push(Pass::Ui, i);
    }

    /// Horizontal or vertical hairline, exactly one physical pixel thick.
    pub fn hairline(&mut self, r: Rect, c: Color) {
        let mut rect = self.snapped(r);
        rect[2] = rect[2].max(1.0);
        rect[3] = rect[3].max(1.0);
        let c = c.fade(self.opacity).array();
        self.push(Pass::Ui, Inst { rect, c0: c, c1: c, q: [0.0, 0.0, 0.0, FILL], ..Default::default() });
    }

    pub fn shadow(&mut self, r: Rect, second: Option<Rect>, radius: f32, blur: f32, dy: f32, reach: f32, c: Color) {
        let s = self.scale;
        let i = Inst {
            rect: self.px(r),
            aux: second.map_or([0.0; 4], |b| self.px(b)),
            c0: c.fade(self.opacity).array(),
            p: [radius * s, blur * s, dy * s, reach * s],
            q: [0.0, 0.0, 0.0, SHADOW],
            ..Default::default()
        };
        self.push(Pass::Ui, i);
    }

    pub fn glass(&mut self, g: GlassSpec) {
        let s = self.scale;
        if g.shadow > 0.0 {
            // A wide one for the height, a close one for the contact.
            self.shadow(g.rect, g.second, g.radius, 22.0, 7.0, g.reach, Color::BLACK.alpha(g.shadow * 0.80 * g.opacity));
            self.shadow(g.rect, g.second, g.radius, 3.0, 1.0, g.reach, Color::BLACK.alpha(g.shadow * 0.50 * g.opacity));
        }
        let o = g.optics;
        if g.picture < 1.0 && o.tint.a < 1.0 {
            for r in std::iter::once(g.rect).chain(g.second) {
                self.panes.push(Pane { rect: self.px(r), radius: g.radius * s, opacity: (1.0 - g.picture) * g.opacity * self.opacity });
            }
        }
        let i = Inst {
            rect: self.px(g.rect),
            aux: g.second.map_or([0.0; 4], |b| self.px(b)),
            c0: o.tint.array(),
            // Which light, then how far the gleam is.
            c1: [g.picture, g.calm, g.opacity * self.opacity, o.light as u8 as f32 + o.sweep.clamp(0.0, 1.0) * 0.96],
            // How frosted in steps of 0.5 %, then the dispersion.
            p: [g.radius * s, o.bezel * s, o.refraction, (o.frost * 200.0).round() + o.dispersion.clamp(0.0, 1.0) * 0.96],
            q: [o.rim, o.saturation, g.reach * s, GLASS],
        };
        self.push(Pass::Glass, i);
    }

    pub fn icon(&mut self, d: IconDraw) {
        let Some(info) = self.icons.info(d.id) else { return };
        let e = info.edge;
        let i = Inst {
            rect: self.px(d.rect),
            aux: info.crop,
            c0: d.ink.alpha(d.opacity * self.opacity).array(),
            c1: [e.r, e.g, e.b, if info.full_bleed { 1.0 } else { 0.0 }],
            p: [d.radius * self.scale, d.glyph, 0.0, 0.0],
            q: [d.id.0 as f32, 0.0, 0.0, ICON],
        };
        self.push(Pass::Ui, i);
    }

    /// A picture out of focus that fills `r`, for text of the theme to be written on.
    pub fn ground(&mut self, id: IconId, r: Rect, radius: f32, dark: bool) {
        let Some(info) = self.icons.info(id) else { return };
        let i = Inst {
            rect: self.px(r),
            aux: info.crop,
            c0: Color::WHITE.fade(self.opacity).array(),
            p: [radius * self.scale, 0.0, if dark { 1.0 } else { -1.0 }, 0.0],
            q: [id.0 as f32, 0.0, 0.0, ICON],
            ..Default::default()
        };
        self.push(Pass::Ui, i);
    }

    /// One piece of a curve as wide as `r`, and the light under it. How far below the top it starts and ends, how much it would
    /// climb at the pace it has there, and the colours of both ends.
    pub fn curve(&mut self, r: Rect, ends: [f32; 2], slopes: [f32; 2], width: f32, light: f32, [from, to]: [Color; 2]) {
        let s = self.scale;
        let i = Inst {
            rect: self.snapped(r),
            c0: from.fade(self.opacity).array(),
            c1: to.fade(self.opacity).array(),
            p: [ends[0] * s, ends[1] * s, slopes[0] * s, slopes[1] * s],
            q: [width * s, light, 0.0, CURVE],
            ..Default::default()
        };
        self.push(Pass::Ui, i);
    }

    /// A liquid in a vessel. `level`: how far its surface is below the edge; `swell`: how high its wave is; `phase`: where it is.
    pub fn liquid(&mut self, r: Rect, radius: f32, (level, swell, phase): (f32, f32, f32), top: Color, bottom: Color) {
        let s = self.scale;
        let i = Inst {
            rect: self.px(r),
            c0: top.fade(self.opacity).array(),
            c1: bottom.fade(self.opacity).array(),
            p: [radius * s, level.max(0.5) * s, swell * s, phase],
            q: [0.0, 0.0, 0.0, FILL],
            ..Default::default()
        };
        self.push(Pass::Ui, i);
    }

    pub fn measure(&mut self, text: &str, style: TextStyle, max: f32) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        self.atlas.text(self.gfx, text, style, self.scale, max).map_or(0.0, |e| e.advance)
    }

    /// Draws one line, vertically centred in `r` and cut with an ellipsis when it does not fit. Returns its width.
    pub fn text(&mut self, text: &str, style: TextStyle, r: Rect, align: Align, c: Color) -> f32 {
        if text.is_empty() || r.w < 1.0 {
            return 0.0;
        }
        let Some(e) = self.atlas.text(self.gfx, text, style, self.scale, r.w) else { return 0.0 };
        let x = match align {
            Align::Left => r.x,
            Align::Center => r.x + (r.w - e.advance) * 0.5,
            Align::Right => r.right() - e.advance,
        };
        self.sprite(e, x, r.y + (r.h - e.height) * 0.5, c);
        e.advance
    }

    /// One character of a terminal, at this place in whole pixels.
    pub fn cell(&mut self, c: char, style: u8, (x, y): (f32, f32), ink: Color) {
        let Some(e) = self.atlas.cell(self.gfx, c, style, self.scale) else { return };
        let i = Inst {
            rect: [x - e.pad, y - e.pad, e.px_w, e.px_h],
            aux: e.uv,
            c0: ink.fade(self.opacity).array(),
            q: [0.0, 0.0, 0.0, TEXT],
            ..Default::default()
        };
        self.push(Pass::Ui, i);
    }

    /// A rectangle in whole pixels.
    pub fn block(&mut self, rect: [f32; 4], c: Color) {
        let c = c.fade(self.opacity).array();
        self.push(Pass::Ui, Inst { rect, c0: c, c1: c, q: [0.0, 0.0, 0.0, FILL], ..Default::default() });
    }

    /// Multi-line text, top aligned. Returns its height.
    pub fn paragraph(&mut self, text: &str, style: TextStyle, x: f32, y: f32, width: f32, c: Color) -> f32 {
        let Some(e) = self.atlas.paragraph(self.gfx, text, style, self.scale, width) else { return 0.0 };
        self.sprite(e, x, y, c);
        e.height
    }

    /// Of a paragraph, without drawing it.
    pub fn height_of(&mut self, text: &str, style: TextStyle, width: f32) -> f32 {
        self.atlas.paragraph(self.gfx, text, style, self.scale, width).map_or(0.0, |e| e.height)
    }

    pub fn glyph(&mut self, g: Glyph, r: Rect, c: Color) {
        let size = r.w.min(r.h);
        let Some(e) = self.atlas.glyph(self.gfx, g, size, self.scale) else { return };
        let (cx, cy) = r.center();
        self.sprite(e, cx - size * 0.5, cy - size * 0.5, c);
    }

    fn sprite(&mut self, e: super::atlas::Entry, x: f32, y: f32, c: Color) {
        let (x, y) = ((x + self.offset.0) * self.scale, (y + self.offset.1) * self.scale);
        // Glyph bitmaps only look right on whole pixels.
        let i = Inst {
            rect: [x.round() - e.pad, y.round() - e.pad, e.px_w, e.px_h],
            aux: e.uv,
            c0: c.fade(self.opacity).array(),
            q: [0.0, 0.0, 0.0, TEXT],
            ..Default::default()
        };
        self.push(Pass::Ui, i);
    }

    // ---- Snow, all of it in pixels of the surface.

    /// `soft`: how much of it is edge. `turn`: how far a crystal has turned; without one it is only a dot. `shade`: how blue it gets
    /// towards the edge, to be seen on white.
    pub fn flake(&mut self, (x, y): (f32, f32), (w, h): (f32, f32), c: Color, soft: f32, turn: Option<f32>, shade: f32) {
        let i = Inst {
            rect: [x - w, y - h, 2.0 * w, 2.0 * h],
            c0: c.array(),
            p: [soft.max(0.01), turn.is_some() as u8 as f32, turn.unwrap_or(0.0), shade],
            q: [0.0, 0.0, 0.0, FLAKE],
            ..Default::default()
        };
        self.push(Pass::Snow, i);
    }

    /// One column of a heap that lies at `y`, from `x` to `x + w`: how deep it is on both sides, and how steep there. `from`: where
    /// this surface is on the desktop, for the grain not to move with it.
    pub fn pile(&mut self, (x, y, w): (f32, f32, f32), ends: [f32; 2], slopes: [f32; 2], unit: f32, from: f32) {
        let top = ends[0].max(ends[1]) + 3.0 * unit;
        let i = Inst {
            rect: [x, y - top, w, top + 11.0 * unit],
            p: [ends[0], ends[1], slopes[0], slopes[1]],
            q: [y, unit, from, PILE],
            ..Default::default()
        };
        self.push(Pass::Snow, i);
    }

    pub fn snowball(&mut self, (x, y): (f32, f32), r: f32, angle: f32, which: u32, unit: f32) {
        let i = Inst {
            rect: [x - r, y - r, 2.0 * r, 2.0 * r],
            p: [angle, (which % 64) as f32, unit, 0.0],
            q: [0.0, 0.0, 0.0, BALL],
            ..Default::default()
        };
        self.push(Pass::Snow, i);
    }

    /// From `a` to `b`, so wide at each end, in these two colours. `cut`: the ends are straight rather than round.
    pub fn bone(&mut self, a: (f32, f32), b: (f32, f32), (r1, r2): (f32, f32), [from, to]: [Color; 2], cut: bool) {
        let r = r1.max(r2) + 1.0;
        let (x, y) = (a.0.min(b.0) - r, a.1.min(b.1) - r);
        let i = Inst {
            rect: [x, y, a.0.max(b.0) + r - x, a.1.max(b.1) + r - y],
            c0: from.array(),
            c1: to.array(),
            p: [a.0, a.1, b.0, b.1],
            q: [r1, r2, cut as u8 as f32, BONE],
            ..Default::default()
        };
        self.push(Pass::Snow, i);
    }

    pub fn finish(self, target: &Target, backdrop: Option<&Backdrop>) -> Result<()> {
        let of = |t: fn(&Backdrop) -> &Texture| backdrop.map(|b| t(b).srv.clone());
        let views = [of(|b| &b.sharp), of(|b| &b.soft), Some(self.atlas.srv()), self.icons.srv(), of(|b| &b.mid)];
        let ([x, y, strength], a) = (self.lamp, self.accent);
        let light = [x * self.scale, y * self.scale, strength, self.mirror as u8 as f32, a.r, a.g, a.b, 0.0];
        self.gfx.submit(target, light, &self.insts, &self.runs, views)
    }
}
