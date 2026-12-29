//! Text runs and vector glyphs, rasterised once and kept in a single texture.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use oedess_core::path::{self, Seg};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D11::ID3D11ShaderResourceView;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::IDXGISurface;
use windows::core::{HSTRING, Interface, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

use super::device::{Gfx, Texture};
use super::glyphs::{Glyph, Ink};

const WIDTH: u32 = 1024;
const HEIGHT: u32 = 768;
/// Empty border around every entry, so that neighbours never bleed into each other.
const PAD: f32 = 2.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Weight {
    Regular = 400,
    Medium = 500,
    Semibold = 600,
}

/// Size in quarter pixels, to stay hashable.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextStyle {
    quarter: u16,
    pub weight: Weight,
}

impl TextStyle {
    pub const fn new(size: f32, weight: Weight) -> Self {
        Self { quarter: (size * 4.0) as u16, weight }
    }

    pub fn size(self) -> f32 {
        self.quarter as f32 / 4.0
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub uv: [f32; 4],
    pub px_w: f32,
    pub px_h: f32,
    pub pad: f32,
    /// Layout size in device-independent pixels.
    pub advance: f32,
    pub height: f32,
    /// Some of it has colours of its own, and is in another entry. See `Atlas::emoji`.
    pub emoji: bool,
}

/// Where the pictures are in a text, in UTF-16 as Windows counts. Signs that are letters unless they are told otherwise stay letters.
fn emoji(text: &str) -> Vec<DWRITE_TEXT_RANGE> {
    let mut all: Vec<DWRITE_TEXT_RANGE> = Vec::new();
    let (mut at, mut joined) = (0, false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let n = c.len_utf16() as u32;
        let (picture, more) = (matches!(c as u32, 0x1f000..=0x1faff), matches!(c as u32, 0xfe0f | 0x200d | 0x20e3 | 0xe0020..=0xe007f));
        let last = all.last_mut().filter(|r| r.startPosition + r.length == at);
        match last {
            Some(r) if picture || more || joined => r.length += n,
            _ if picture || chars.peek() == Some(&'\u{fe0f}') => all.push(DWRITE_TEXT_RANGE { startPosition: at, length: n }),
            _ => {}
        }
        joined = c == '\u{200d}';
        at += n;
    }
    all
}

/// A font in which every character has the same width.
struct Mono {
    font: HSTRING,
    size: f32,
    /// Regular, bold, italic, both.
    formats: [IDWriteTextFormat; 4],
    /// Of one character, in device-independent pixels.
    cell: (f32, f32),
}

pub struct Atlas {
    tex: Texture,
    target: ID2D1Bitmap1,
    brush: ID2D1SolidColorBrush,
    /// For what is in the other entry.
    nothing: ID2D1SolidColorBrush,
    entries: HashMap<u64, Entry>,
    formats: HashMap<TextStyle, IDWriteTextFormat>,
    tabular: IDWriteTypography,
    font: HSTRING,
    text_scale: f32,
    /// Characters of a terminal, one by one: which one, its style, and the scale.
    cells: HashMap<u64, Entry>,
    mono: Option<Mono>,
    // Shelf packing.
    x: f32,
    y: f32,
    shelf: f32,
    /// Bumped when the texture is wiped: frames built before that must be built again.
    pub generation: u32,
}

impl Atlas {
    pub fn new(gfx: &Gfx, font: &str, text_scale: f32) -> Result<Self> {
        let tex = gfx.texture(WIDTH, HEIGHT, None, true)?;
        unsafe {
            let surface: IDXGISurface = tex.tex.cast()?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let target = gfx.d2d.CreateBitmapFromDxgiSurface(&surface, Some(&props))?;
            let white = D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
            let brush = gfx.d2d.CreateSolidColorBrush(&white, None)?;
            let nothing = gfx.d2d.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
            let tabular = gfx.dwrite.CreateTypography()?;
            tabular.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?;
            let mut me = Self {
                tex,
                target,
                brush,
                nothing,
                entries: HashMap::new(),
                formats: HashMap::new(),
                tabular,
                font: HSTRING::from(font),
                text_scale,
                cells: HashMap::new(),
                mono: None,
                x: 0.0,
                y: 0.0,
                shelf: 0.0,
                generation: 0,
            };
            me.wipe(gfx);
            Ok(me)
        }
    }

    pub fn srv(&self) -> ID3D11ShaderResourceView {
        self.tex.srv.clone()
    }

    /// Called when the font or the scale changed, or when the texture is full.
    pub fn wipe(&mut self, gfx: &Gfx) {
        self.entries.clear();
        self.cells.clear();
        (self.x, self.y, self.shelf) = (0.0, 0.0, 0.0);
        self.generation = self.generation.wrapping_add(1);
        unsafe {
            gfx.d2d.SetTarget(&self.target);
            gfx.d2d.BeginDraw();
            gfx.d2d.Clear(None);
            let _ = gfx.d2d.EndDraw(None, None);
            gfx.d2d.SetTarget(None);
        }
    }

    fn reserve(&mut self, gfx: &Gfx, w: f32, h: f32) -> Option<(f32, f32)> {
        if w > WIDTH as f32 || h > HEIGHT as f32 {
            return None;
        }
        if self.x + w > WIDTH as f32 {
            (self.x, self.y, self.shelf) = (0.0, self.y + self.shelf, 0.0);
        }
        if self.y + h > HEIGHT as f32 {
            self.wipe(gfx);
        }
        let at = (self.x, self.y);
        self.x += w;
        self.shelf = self.shelf.max(h);
        Some(at)
    }

    fn format(&mut self, gfx: &Gfx, style: TextStyle) -> Result<IDWriteTextFormat> {
        if let Some(f) = self.formats.get(&style) {
            return Ok(f.clone());
        }
        unsafe {
            let f = gfx.dwrite.CreateTextFormat(
                &self.font,
                None,
                DWRITE_FONT_WEIGHT(style.weight as i32),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                style.size() * self.text_scale,
                w!(""),
            )?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let sign = gfx.dwrite.CreateEllipsisTrimmingSign(&f)?;
            f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &sign)?;
            self.formats.insert(style, f.clone());
            Ok(f)
        }
    }

    pub fn text(&mut self, gfx: &Gfx, text: &str, style: TextStyle, scale: f32, max: f32) -> Option<Entry> {
        self.run(gfx, text, style, scale, max, false, false)
    }

    /// The pictures of a text that has some, each at its place among letters that do not show.
    pub fn emoji(&mut self, gfx: &Gfx, text: &str, style: TextStyle, scale: f32, max: f32, wrap: bool) -> Option<Entry> {
        self.run(gfx, text, style, scale, max, wrap, true)
    }

    pub fn paragraph(&mut self, gfx: &Gfx, text: &str, style: TextStyle, scale: f32, width: f32) -> Option<Entry> {
        self.run(gfx, text, style, scale, width, true, false)
    }

    fn run(&mut self, gfx: &Gfx, text: &str, style: TextStyle, scale: f32, max: f32, wrap: bool, pictures: bool) -> Option<Entry> {
        // Cached without the width first: most text fits, and its look does not depend on the space it was offered.
        let key = |w: u32| hash(&(text, style, scale.to_bits(), wrap, pictures, w));
        if !wrap
            && let Some(e) = self.entries.get(&key(0))
            && e.advance <= max + 0.5
        {
            return Some(*e);
        }
        if let Some(e) = self.entries.get(&key(max.to_bits())) {
            return Some(*e);
        }
        unsafe {
            let format = self.format(gfx, style).ok()?;
            let wide: Vec<u16> = text.encode_utf16().collect();
            let layout = gfx.dwrite.CreateTextLayout(&wide, &format, if wrap { max } else { 4096.0 }, 4096.0).ok()?;
            if wrap {
                layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP).ok()?;
            }
            layout.SetTypography(&self.tabular, DWRITE_TEXT_RANGE { startPosition: 0, length: wide.len() as u32 }).ok()?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m).ok()?;
            let cut = !wrap && m.widthIncludingTrailingWhitespace > max + 0.5;
            if cut {
                layout.SetMaxWidth(max.max(1.0)).ok()?;
                layout.GetMetrics(&mut m).ok()?;
            }
            let found = emoji(text);
            let mut from = 0;
            for r in &found {
                if !pictures {
                    layout.SetDrawingEffect(&self.nothing, *r).ok()?;
                } else if r.startPosition > from {
                    layout
                        .SetDrawingEffect(&self.nothing, DWRITE_TEXT_RANGE { startPosition: from, length: r.startPosition - from })
                        .ok()?;
                }
                from = r.startPosition + r.length;
            }
            if pictures && (from as usize) < wide.len() {
                let rest = DWRITE_TEXT_RANGE { startPosition: from, length: wide.len() as u32 - from };
                layout.SetDrawingEffect(&self.nothing, rest).ok()?;
            }
            let how = if pictures { D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT } else { D2D1_DRAW_TEXT_OPTIONS_NONE };
            let advance = m.widthIncludingTrailingWhitespace;
            let (w, h) = ((advance * scale).ceil() + 2.0 * PAD, (m.height * scale).ceil() + 2.0 * PAD);
            let (x, y) = self.reserve(gfx, w, h)?;
            self.paint(gfx, x, y, w, h, |d, brush| {
                d.SetTransform(&Matrix3x2 { M11: scale, M12: 0.0, M21: 0.0, M22: scale, M31: x + PAD, M32: y + PAD });
                d.DrawTextLayout(Vector2 { X: 0.0, Y: 0.0 }, &layout, brush, how);
            })
            .ok()?;
            let e = Entry { emoji: !found.is_empty(), ..entry(x, y, w, h, advance, m.height) };
            self.entries.insert(key(if cut || wrap { max.to_bits() } else { 0 }), e);
            Some(e)
        }
    }

    /// Chooses the font of terminals: the first of these that is installed. Returns the size of a character.
    pub fn set_mono(&mut self, gfx: &Gfx, fonts: &[&str], size: f32) -> Result<(f32, f32)> {
        unsafe {
            let mut known = None;
            gfx.dwrite.GetSystemFontCollection(&mut known, false)?;
            let there = |f: &str| {
                let (mut i, mut found) = (0, false.into());
                let all: &IDWriteFontCollection = known.as_ref()?;
                all.FindFamilyName(&HSTRING::from(f), &mut i, &mut found).ok()?;
                found.as_bool().then(|| HSTRING::from(f))
            };
            let font = fonts.iter().filter(|f| !f.is_empty()).find_map(|f| there(f)).unwrap_or(HSTRING::from("Consolas"));
            if let Some(m) = self.mono.as_ref().filter(|m| m.font == font && m.size == size) {
                return Ok(m.cell);
            }
            let format = |i: i32| {
                let weight = DWRITE_FONT_WEIGHT(if i & 1 != 0 { 700 } else { 400 });
                let style = if i & 2 != 0 { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL };
                let f = gfx.dwrite.CreateTextFormat(&font, None, weight, style, DWRITE_FONT_STRETCH_NORMAL, size, w!(""))?;
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                Ok::<_, windows::core::Error>(f)
            };
            let formats = [format(0)?, format(1)?, format(2)?, format(3)?];
            let mut m = DWRITE_TEXT_METRICS::default();
            gfx.dwrite.CreateTextLayout(&[b'0' as u16], &formats[0], 4096.0, 4096.0)?.GetMetrics(&mut m)?;
            let cell = (m.widthIncludingTrailingWhitespace, m.height);
            self.mono = Some(Mono { font, size, formats, cell });
            self.wipe(gfx);
            Ok(cell)
        }
    }

    /// One character of a terminal. `style`: 1 for bold, 2 for italic.
    pub fn cell(&mut self, gfx: &Gfx, c: char, style: u8, scale: f32) -> Option<Entry> {
        let key = c as u64 | (style as u64 & 3) << 21 | (scale.to_bits() as u64) << 32;
        if let Some(e) = self.cells.get(&key) {
            return Some(*e);
        }
        let (format, height) = self.mono.as_ref().map(|m| (m.formats[style as usize & 3].clone(), m.cell.1))?;
        let mut b = [0u16; 2];
        unsafe {
            let layout = gfx.dwrite.CreateTextLayout(c.encode_utf16(&mut b), &format, 4096.0, 4096.0).ok()?;
            // A character borrowed from another font may be taller: it must not push the line down.
            let _ = layout.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, height, height * 0.8);
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m).ok()?;
            let advance = m.widthIncludingTrailingWhitespace;
            let (w, h) = ((advance * scale).ceil() + 2.0 * PAD, (height * scale).ceil() + 2.0 * PAD);
            let (x, y) = self.reserve(gfx, w, h)?;
            self.paint(gfx, x, y, w, h, |d, brush| {
                d.SetTransform(&Matrix3x2 { M11: scale, M12: 0.0, M21: 0.0, M22: scale, M31: x + PAD, M32: y + PAD });
                d.DrawTextLayout(Vector2 { X: 0.0, Y: 0.0 }, &layout, brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
            })
            .ok()?;
            let e = entry(x, y, w, h, advance, height);
            self.cells.insert(key, e);
            Some(e)
        }
    }

    pub fn glyph(&mut self, gfx: &Gfx, g: Glyph, size: f32, scale: f32) -> Option<Entry> {
        let px = (size * scale).round().max(1.0);
        let key = hash(&(g, px.to_bits()));
        if let Some(e) = self.entries.get(&key) {
            return Some(*e);
        }
        let side = px + 2.0 * PAD;
        let (x, y) = self.reserve(gfx, side, side)?;
        let parts: Vec<(ID2D1PathGeometry1, Ink)> =
            g.parts().iter().filter_map(|(d, ink)| Some((geometry(&gfx.d2d_factory, d, crisp(*ink, px))?, *ink))).collect();
        self.paint(gfx, x, y, side, side, |d, brush| unsafe {
            let k = px / 24.0;
            d.SetTransform(&Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: x + PAD, M32: y + PAD });
            for (geo, ink) in &parts {
                match *ink {
                    Ink::Fill(o) => {
                        brush.SetOpacity(o);
                        d.FillGeometry(geo, brush, None);
                    }
                    Ink::Line(w, o) => {
                        brush.SetOpacity(o);
                        let round = D2D1_STROKE_STYLE_PROPERTIES {
                            startCap: D2D1_CAP_STYLE_ROUND,
                            endCap: D2D1_CAP_STYLE_ROUND,
                            dashCap: D2D1_CAP_STYLE_ROUND,
                            lineJoin: D2D1_LINE_JOIN_ROUND,
                            miterLimit: 4.0,
                            ..Default::default()
                        };
                        let f: Result<ID2D1Factory> = gfx.d2d_factory.cast();
                        let style = f.and_then(|f| f.CreateStrokeStyle(&round, None)).ok();
                        d.DrawGeometry(geo, brush, w, style.as_ref());
                    }
                }
            }
            brush.SetOpacity(1.0);
        })
        .ok()?;
        let e = entry(x, y, side, side, size, size);
        self.entries.insert(key, e);
        Some(e)
    }

    fn paint(&self, gfx: &Gfx, x: f32, y: f32, w: f32, h: f32, f: impl FnOnce(&ID2D1DeviceContext, &ID2D1SolidColorBrush)) -> Result<()> {
        unsafe {
            let d = &gfx.d2d;
            d.SetTarget(&self.target);
            d.BeginDraw();
            d.SetTransform(&Matrix3x2::identity());
            d.PushAxisAlignedClip(&D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }, D2D1_ANTIALIAS_MODE_ALIASED);
            // Subpixel rendering needs an opaque background; ours is glass.
            d.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            f(d, &self.brush);
            d.SetTransform(&Matrix3x2::identity());
            d.PopAxisAlignedClip();
            let r = d.EndDraw(None, None);
            d.SetTarget(None);
            r
        }
    }
}

fn entry(x: f32, y: f32, w: f32, h: f32, advance: f32, height: f32) -> Entry {
    let (aw, ah) = (WIDTH as f32, HEIGHT as f32);
    Entry { uv: [x / aw, y / ah, w / aw, h / ah], px_w: w, px_h: h, pad: PAD, advance, height, emoji: false }
}

fn hash(v: &impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// Pixels per unit of the grid a small glyph is drawn on, when its lines should follow whole pixels: a line of one pixel that
/// falls between two of them is two grey ones.
fn crisp(ink: Ink, px: f32) -> Option<f32> {
    (matches!(ink, Ink::Line(..)) && px <= 22.0).then_some(px / 24.0)
}

/// Moves the ends of every segment to the middle of a pixel, and what bends it along with the nearest end. Tiny rounds stay as
/// they are: half a pixel would make eggs of them.
fn fit(segs: &mut [Seg], k: f32) {
    for figure in segs.chunk_by_mut(|_, next| !matches!(next, Seg::Move(..))) {
        let ends = |axis: usize| {
            let at = figure.iter().filter_map(move |s| match s {
                Seg::Move(x, y) | Seg::Line(x, y) => Some([*x, *y][axis]),
                Seg::Cubic(p) => Some(p[4 + axis]),
                Seg::Quad(p) => Some(p[2 + axis]),
                Seg::Close => None,
            });
            at.clone().fold(f32::MIN, f32::max) - at.fold(f32::MAX, f32::min)
        };
        let round = figure.iter().any(|s| matches!(s, Seg::Cubic(_) | Seg::Quad(_)));
        if !round || ends(0).max(ends(1)) * k > 6.0 {
            fit_figure(figure, k);
        }
    }
}

fn fit_figure(segs: &mut [Seg], k: f32) {
    let near = |v: f32| (((v * k - 0.5).round() + 0.5) / k) - v;
    let mut from = (0.0, 0.0);
    for s in segs {
        match s {
            Seg::Move(x, y) | Seg::Line(x, y) => {
                from = (near(*x), near(*y));
                (*x, *y) = (*x + from.0, *y + from.1);
            }
            Seg::Cubic(p) => {
                let to = (near(p[4]), near(p[5]));
                for (i, d) in [from.0, from.1, to.0, to.1, to.0, to.1].into_iter().enumerate() {
                    p[i] += d;
                }
                from = to;
            }
            Seg::Quad(p) => {
                let to = (near(p[2]), near(p[3]));
                for (i, d) in [(from.0 + to.0) * 0.5, (from.1 + to.1) * 0.5, to.0, to.1].into_iter().enumerate() {
                    p[i] += d;
                }
                from = to;
            }
            Seg::Close => {}
        }
    }
}

fn geometry(factory: &ID2D1Factory1, d: &str, grid: Option<f32>) -> Option<ID2D1PathGeometry1> {
    let mut segs = path::parse(d)?;
    if let Some(k) = grid {
        fit(&mut segs, k);
    }
    let v = |x, y| Vector2 { X: x, Y: y };
    unsafe {
        let geo = factory.CreatePathGeometry().ok()?;
        let sink = geo.Open().ok()?;
        sink.SetFillMode(D2D1_FILL_MODE_ALTERNATE);
        let mut open = false;
        for s in segs {
            match s {
                Seg::Move(x, y) => {
                    if open {
                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    }
                    sink.BeginFigure(v(x, y), D2D1_FIGURE_BEGIN_FILLED);
                    open = true;
                }
                Seg::Line(x, y) => sink.AddLine(v(x, y)),
                Seg::Cubic(p) => {
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v(p[0], p[1]), point2: v(p[2], p[3]), point3: v(p[4], p[5]) })
                }
                Seg::Quad(p) => sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: v(p[0], p[1]), point2: v(p[2], p[3]) }),
                Seg::Close => {
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    open = false;
                }
            }
        }
        if open {
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
        }
        sink.Close().ok()?;
        Some(geo)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_told_from_letters() {
        let at = |t: &str| emoji(t).iter().map(|r| (r.startPosition, r.length)).collect::<Vec<_>>();
        assert!(at("Ma playlist n° 2 ♥ — été").is_empty());
        assert_eq!(at("a 😎 b"), [(2, 2)]);
        // A family is one picture, a heart that asks for its colour too, and so is a flag.
        assert_eq!(at("👨\u{200d}👩\u{200d}👧!"), [(0, 8)]);
        assert_eq!(at("x❤\u{fe0f}🇫🇷"), [(1, 6)]);
    }
}
