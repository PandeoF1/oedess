//! Everything needed to turn a view into pixels, on a window or on a plain texture.

use oedess_core::style::Theme;
use oedess_core::text::Lang;
use windows::core::Result;

use crate::gfx::atlas::Atlas;
use crate::gfx::draw::{Draw, Target};
use crate::gfx::icons::Icons;
use crate::gfx::{Backdrop, Gfx};
use crate::ui::{Fades, Input, Node, Ui};

pub struct Painter {
    pub gfx: Gfx,
    pub atlas: Atlas,
    pub icons: Icons,
    pub backdrop: Option<Backdrop>,
}

pub struct Env<'a> {
    pub theme: &'a Theme,
    pub lang: Lang,
    pub input: &'a Input,
    pub fades: &'a mut Fades,
    pub dt: f32,
    pub still: bool,
    pub picture: f32,
}

impl Painter {
    pub fn new(font: &str, text_scale: f32) -> Result<Self> {
        let gfx = Gfx::new()?;
        let atlas = Atlas::new(&gfx, font, text_scale)?;
        Ok(Self { gfx, atlas, icons: Icons::default(), backdrop: None })
    }

    /// Runs `view` and draws the result. Returns what can be interacted with, and whether another frame is wanted.
    pub fn paint(&mut self, target: &Target, env: Env, mut view: impl FnMut(&mut Ui)) -> Result<(Vec<Node>, bool)> {
        let Env { theme, lang, input, fades, mut dt, still, picture } = env;
        let mut moving = false;
        // The atlas may fill up halfway through a frame; what was laid out before that points to erased glyphs. Start over
        // once: a single frame never needs more than a fraction of the atlas.
        for attempt in 0..2 {
            let generation = self.atlas.generation;
            let draw = Draw::new(&self.gfx, &mut self.atlas, &self.icons, target.scale);
            let picture = if self.backdrop.is_some() { picture } else { 0.0 };
            let mut ui = Ui { d: draw, t: theme, lang, input, fades, nodes: Vec::new(), dt, still, moving: false, picture };
            view(&mut ui);
            moving |= ui.moving;
            let Ui { d, nodes, .. } = ui;
            if d.atlas.generation == generation || attempt == 1 {
                d.finish(target, self.backdrop.as_ref())?;
                return Ok((nodes, moving));
            }
            dt = 0.0;
        }
        unreachable!()
    }
}
