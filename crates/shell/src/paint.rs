//! Everything needed to turn a view into pixels, on a window or on a plain texture.

use oedess_core::config::Mirror;
use oedess_core::style::{Light, Theme};
use oedess_core::text::Lang;
use windows::core::Result;

use crate::gfx::atlas::Atlas;
use crate::gfx::draw::{Draw, Pane, Target};
use crate::gfx::icons::Icons;
use crate::gfx::{Backdrop, Gfx};
use crate::ui::{Fades, Input, Node, Ui};

pub struct Painter {
    pub gfx: Gfx,
    pub atlas: Atlas,
    pub icons: Icons,
}

pub struct Env<'a> {
    /// What the glass bends: the picture of the monitor being drawn on.
    pub backdrop: Option<&'a Backdrop>,
    pub theme: &'a Theme,
    pub lang: Lang,
    pub input: &'a Input,
    pub fades: &'a mut Fades,
    pub dt: f32,
    pub still: bool,
    /// The light that some glass makes the pointer carry, at the price of a frame each time it moves.
    pub lamp: bool,
    pub picture: f32,
}

pub struct Frame {
    /// What can be interacted with.
    pub nodes: Vec<Node>,
    /// Where the system has to blur what is behind the window.
    pub panes: Vec<Pane>,
    /// Another frame is wanted.
    pub moving: bool,
}

impl Painter {
    pub fn new(font: &str, text_scale: f32) -> Result<Self> {
        let gfx = Gfx::new()?;
        let atlas = Atlas::new(&gfx, font, text_scale)?;
        Ok(Self { gfx, atlas, icons: Icons::default() })
    }

    /// Runs `view` and draws the result.
    pub fn paint(&mut self, target: &Target, env: Env, mut view: impl FnMut(&mut Ui)) -> Result<Frame> {
        let Env { backdrop, theme, lang, input, fades, mut dt, still, lamp, picture } = env;
        let mut moving = false;
        // Only for glass that answers to it: any other would be drawn again for nothing.
        let mirror = lamp && theme.mirror == Mirror::All;
        let lit = lamp && theme.panel.light == Light::Aurora || mirror;
        // A view may ask for the reflection itself: it then looks for the pointer, and only one of the two may.
        let asks = lamp && !lit && theme.mirror == Mirror::Control;
        let lamp = if asks { [0.0; 3] } else { fades.lamp(input.pointer.filter(|_| lit), dt, still, &mut moving) };
        // The atlas may fill up halfway through a frame; what was laid out before that points to erased glyphs. Start over
        // once: a single frame never needs more than a fraction of the atlas.
        for attempt in 0..2 {
            let generation = self.atlas.generation;
            let mut draw = Draw::new(&self.gfx, &mut self.atlas, &self.icons, target.scale);
            (draw.lamp, draw.mirror, draw.accent) = (lamp, mirror, theme.accent);
            let picture = if backdrop.is_some() { picture } else { 0.0 };
            let mut ui = Ui { d: draw, t: theme, lang, input, fades, nodes: Vec::new(), dt, still, moving: false, picture };
            view(&mut ui);
            moving |= ui.moving;
            let Ui { mut d, nodes, .. } = ui;
            if d.atlas.generation == generation || attempt == 1 {
                let panes = std::mem::take(&mut d.panes);
                d.finish(target, backdrop)?;
                return Ok(Frame { nodes, panes, moving });
            }
            dt = 0.0;
        }
        unreachable!()
    }
}
