//! `oedess --preview out.png`: draws the shell into a picture, without touching the desktop.
//!
//! It runs the exact code that draws the real thing, on made-up data. The pictures of the README come from here, and so do
//! the visual checks in CI.

use std::f32::consts::{PI, TAU};
use std::path::PathBuf;

use oedess_core::color::Color;
use oedess_core::config::{Appearance, Config, GlassMode, IconLook, Style};
use oedess_core::geom::Rect;
use oedess_core::smbios::MemoryModule;
use oedess_core::style::{System, Theme};
use oedess_core::text::Lang;
use windows::Win32::Graphics::Direct3D11::ID3D11RenderTargetView;
use windows::core::Result;

use crate::gfx::Backdrop;
use crate::gfx::draw::Target;
use crate::gfx::glyphs::Glyph;
use crate::gfx::icons::SIDE;
use crate::gfx::image::{self, Fit, Image};
use crate::model::*;
use crate::paint::{Env, Painter};
use crate::ui::{Fades, Input, Ui};
use crate::views::bar::BarView;
use crate::views::dock::DockView;
use crate::views::settings::SettingsView;
use crate::views::{Reveal, menu, panel, settings};

struct Args {
    out: PathBuf,
    scene: String,
    size: (f32, f32),
    scale: f32,
    pointer: Option<f32>,
    wallpaper: Option<PathBuf>,
    tab: Tab,
    config: Config,
    lang: Lang,
}

fn parse(args: &[String]) -> std::result::Result<Args, String> {
    let mut a = Args {
        out: PathBuf::from("preview.png"),
        scene: "desktop".into(),
        size: (1920.0, 1080.0),
        scale: 1.0,
        pointer: None,
        wallpaper: None,
        tab: Tab::Appearance,
        config: Config::default(),
        lang: Lang::Fr,
    };
    a.config.appearance = Appearance::Dark;
    let mut it = args.iter();
    while let Some(k) = it.next() {
        if !k.starts_with("--") {
            a.out = k.into();
            continue;
        }
        let v = it.next().ok_or(format!("{k} needs a value"))?;
        let number = || v.parse::<f32>().map_err(|e| format!("{k}: {e}"));
        match k.as_str() {
            "--scene" => a.scene = v.clone(),
            "--scale" => a.scale = number()?,
            "--pointer" => a.pointer = Some(number()?),
            "--wallpaper" => a.wallpaper = Some(v.into()),
            "--font" => a.config.font = v.clone(),
            "--lang" => a.lang = Lang::pick(v, ""),
            "--style" => a.config.style = *Style::ALL.iter().find(|s| s.key() == v).ok_or("unknown style")?,
            "--icons" => a.config.dock.icons = Some(*IconLook::ALL.iter().find(|s| s.key() == v).ok_or("unknown icons")?),
            "--theme" => a.config.appearance = if v == "light" { Appearance::Light } else { Appearance::Dark },
            "--tab" => {
                a.tab = match v.as_str() {
                    "glass" => Tab::Glass,
                    "dock" => Tab::Dock,
                    "bar" => Tab::Bar,
                    "general" => Tab::General,
                    _ => Tab::Appearance,
                }
            }
            _ => return Err(format!("unknown option {k}")),
        }
    }
    Ok(a)
}

pub fn run(args: &[String]) -> std::result::Result<(), String> {
    let a = parse(args)?;
    draw(&a).map_err(|e| e.to_string())
}

fn draw(a: &Args) -> Result<()> {
    let mut p = Painter::new(&a.config.font, 1.0)?;
    let model = demo(&mut p)?;
    let (w, h) = ((a.size.0 * a.scale) as u32, (a.size.1 * a.scale) as u32);
    let theme = Theme::resolve(&a.config, &System { accent: Color::hex(0x3d8bff), ..Default::default() });

    let res = Backdrop::resolution((w, h));
    let load = |res| match &a.wallpaper {
        Some(path) => image::load(path, (w, h), res, Fit::Fill, [0; 3]),
        None => Ok(wallpaper(res.0, res.1)),
    };
    p.backdrop = Some(Backdrop::from_image(&p.gfx, &load(res)?, theme.dock.frost)?);
    let canvas = p.gfx.texture(w, h, Some(&load((w, h))?.px), true)?;
    let rtv = canvas.rtv.clone().unwrap();

    if a.scene == "wallpaper" {
        return image::save_png(&image::read_back(&p.gfx, &canvas.tex)?, &a.out);
    }
    let mut shot = Shot {
        p: &mut p,
        rtv: &rtv,
        screen: a.size,
        scale: a.scale,
        theme: &theme,
        lang: a.lang,
        solid: a.config.glass.mode == GlassMode::Solid,
    };

    // Menu bar
    let open = match a.scene.as_str() {
        "desktop" | "cpu" => Some(Action::Panel(PanelKind::Cpu)),
        "memory" => Some(Action::Panel(PanelKind::Memory)),
        "menu" => Some(Action::Menu(MenuKind::Edit)),
        _ => None,
    };
    let under = shot.p.backdrop.as_ref().unwrap().luminance(Rect::new(0.0, 0.0, 1.0, 0.03));
    let bar = BarView {
        left: &a.config.bar.left,
        center: &a.config.bar.center,
        right: &a.config.bar.right,
        height: theme.bar_height,
        margin: theme.bar_margin,
        backdrop: under,
        open: open.clone(),
    };
    let bar_h = theme.bar_height + 2.0 * theme.bar_margin + 10.0;
    let nodes = shot.surface(Rect::new(0.0, 0.0, a.size.0, bar_h), Input::default(), |ui| bar.draw(ui, a.size.0, &model))?;
    let below = theme.bar_height + theme.bar_margin + 6.0;
    let anchor = |act: &Action| nodes.iter().find(|n| n.action.as_ref() == Some(act)).map_or(200.0, |n| n.rect.x);

    // Dock
    let mut dock = DockView::default();
    dock.sync(&model.dock, true);
    let size = dock.size(&theme, model.dock.len(), a.size.0);
    let at = Rect::new((a.size.0 - size.0) * 0.5, a.size.1 - size.1, size.0, size.1);
    let input = Input { pointer: a.pointer.map(|x| (x * size.0, size.1 - 34.0)), ..Default::default() };
    shot.settle(at, input, |ui| dock.draw(ui, size, a.size.0, true))?;

    // Popups
    let popup = |shot: &mut Shot, kind: PanelKind, x: f32| -> Result<f32> {
        let s = panel::size(kind, &model);
        let x = x.min(a.size.0 - s.0 + crate::views::MARGIN - 10.0);
        let r = Rect::new(x - crate::views::MARGIN, below - crate::views::MARGIN, s.0, s.1);
        let input = Input { pointer: Some((90.0, 90.0)), ..Default::default() };
        shot.surface(r, input, |ui| panel::draw(ui, &mut Reveal::done(), s, kind, &model))?;
        Ok(x)
    };
    match a.scene.as_str() {
        "desktop" => {
            let x = popup(&mut shot, PanelKind::Cpu, anchor(&Action::Panel(PanelKind::Cpu)))?;
            popup(&mut shot, PanelKind::Memory, x - 312.0 - 28.0 - 12.0)?;
        }
        "cpu" => drop(popup(&mut shot, PanelKind::Cpu, anchor(&Action::Panel(PanelKind::Cpu)))?),
        "memory" => drop(popup(&mut shot, PanelKind::Memory, anchor(&Action::Panel(PanelKind::Memory)))?),
        "volume" => drop(popup(&mut shot, PanelKind::Volume, anchor(&Action::Panel(PanelKind::Volume)))?),
        "menu" => {
            let entries = menu::entries(MenuKind::Edit, a.lang);
            let x = anchor(&Action::Menu(MenuKind::Edit));
            let mut s = (0.0, 0.0);
            shot.surface(Rect::new(0.0, 0.0, 1.0, 1.0), Input::default(), |ui| s = menu::size(&mut ui.d, &entries, a.lang))?;
            let r = Rect::new(x - crate::views::MARGIN, below - crate::views::MARGIN, s.0, s.1);
            let input = Input { pointer: Some((90.0, 150.0)), ..Default::default() };
            shot.settle(r, input, |ui| menu::draw(ui, &mut Reveal::done(), s, &entries, None))?;
        }
        "settings" => {
            let s = settings::size();
            let mut v = SettingsView { reveal: Reveal::done(), tab: a.tab, ..Default::default() };
            let r = Rect::new((a.size.0 - s.0) * 0.5, (a.size.1 - s.1) * 0.42, s.0, s.1);
            shot.settle(r, Input::default(), |ui| v.draw(ui, &a.config, &model))?;
        }
        _ => {}
    }

    let img = image::read_back(&p.gfx, &canvas.tex)?;
    image::save_png(&img, &a.out)
}

struct Shot<'a> {
    p: &'a mut Painter,
    rtv: &'a ID3D11RenderTargetView,
    screen: (f32, f32),
    scale: f32,
    theme: &'a Theme,
    lang: Lang,
    solid: bool,
}

impl Shot<'_> {
    fn target(&self, r: Rect) -> Target<'_> {
        let s = self.scale;
        let (x, y) = ((r.x * s).round(), (r.y * s).round());
        let (sw, sh) = (self.screen.0 * s, self.screen.1 * s);
        Target {
            rtv: self.rtv,
            size: ((r.w * s).ceil(), (r.h * s).ceil()),
            origin: (x, y),
            scale: s,
            clear: false,
            backdrop: [x / sw, y / sh, 1.0 / sw, 1.0 / sh],
        }
    }

    fn surface(&mut self, r: Rect, input: Input, view: impl FnMut(&mut Ui)) -> Result<Vec<crate::ui::Node>> {
        self.frame(r, &input, 1.0, &mut Fades::default(), view)
    }

    fn frame(&mut self, r: Rect, input: &Input, dt: f32, fades: &mut Fades, view: impl FnMut(&mut Ui)) -> Result<Vec<crate::ui::Node>> {
        let rtv = self.rtv.clone();
        let target = Target { rtv: &rtv, ..self.target(r) };
        let env = Env { theme: self.theme, lang: self.lang, input, fades, dt, still: false, picture: if self.solid { 0.0 } else { 1.0 } };
        Ok(self.p.paint(&target, env, view)?.nodes)
    }

    /// Lets every animation finish on a scratch texture, then draws the resting frame.
    fn settle(&mut self, r: Rect, input: Input, mut view: impl FnMut(&mut Ui)) -> Result<()> {
        let mut fades = Fades::default();
        let t = self.target(r).size;
        let scratch = self.p.gfx.texture(t.0 as u32, t.1 as u32, None, true)?;
        let rtv = scratch.rtv.clone().unwrap();
        for _ in 0..60 {
            let target = Target { rtv: &rtv, origin: (0.0, 0.0), ..self.target(r) };
            let env = Env { theme: self.theme, lang: self.lang, input: &input, fades: &mut fades, dt: 0.05, still: false, picture: 1.0 };
            if !self.p.paint(&target, env, &mut view)?.moving {
                break;
            }
        }
        self.frame(r, &input, 0.0, &mut fades, view)?;
        Ok(())
    }
}

/// Folded ribbons in petrol blue, drawn by formula so that no picture has to ship with the source.
fn wallpaper(w: u32, h: u32) -> Image {
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    let stops = [0x02090fu32, 0x07303f, 0x2c7fa3, 0x9ad3ea, 0xe9f6fc].map(Color::hex);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / h as f32, y as f32 / h as f32);
            // A fan centred off the lower right corner; each blade is lit by its own gentle wave.
            let (dx, dy) = (2.05 - u, 1.22 - v);
            let (a, r) = (dy.atan2(dx), dx.hypot(dy));
            let blade = a * 15.0 / PI * 2.0;
            let (n, f) = (blade.floor(), blade.fract());
            let phase = r * 4.6 + n * 1.35 + (f * PI).sin() * 0.55;
            let fold = (0.5 + 0.5 * phase.sin()).powf(1.4);
            let edge = ((f * PI).sin() * 6.0).clamp(0.0, 1.0);
            let shade = (fold * (0.35 + 0.65 * (f * PI).sin().sqrt()) + 0.10 * (r * TAU).cos()).clamp(0.0, 1.0) * (0.25 + 0.75 * edge);
            let k = shade * 3.999;
            let c = stops[k as usize].mix(stops[k as usize + 1], k.fract());
            px.extend([(c.b * 255.0) as u8, (c.g * 255.0) as u8, (c.r * 255.0) as u8, 255]);
        }
    }
    Image { w, h, px }
}

fn demo(p: &mut Painter) -> Result<Model> {
    // name, glyph, tile colours (None: a free-standing shape), glyph colour, pinned, running
    type Demo = (&'static str, Glyph, Option<(u32, u32)>, u32, bool, bool);
    const APPS: [Demo; 11] = [
        ("Explorateur de fichiers", Glyph::Folder, None, 0xf6c343, true, true),
        ("Navigateur", Glyph::Compass, Some((0x3aa0ff, 0x1657d8)), 0xffffff, true, true),
        ("Terminal", Glyph::Terminal, Some((0x2c313a, 0x14171c)), 0xe9eef5, true, true),
        ("Messages", Glyph::Bubble, Some((0x6c7bff, 0x4a55e8)), 0xffffff, true, true),
        ("Musique", Glyph::Music, Some((0xff6a7e, 0xe8304f)), 0xffffff, true, false),
        ("Notes", Glyph::Note, Some((0xfafafa, 0xe8e8ea)), 0xd9962b, true, false),
        ("Studio", Glyph::Wave, Some((0x17c3a2, 0x078a78)), 0xffffff, true, false),
        ("Couleurs", Glyph::Palette, None, 0xb074ff, true, false),
        ("Réglages", Glyph::Gear, Some((0x9aa4b2, 0x616b7a)), 0xffffff, true, false),
        ("Applications", Glyph::Grid, Some((0xffa24a, 0xf0701c)), 0xffffff, false, true),
        ("Moniteur", Glyph::Processor, None, 0x4bd07f, false, true),
    ];
    let mut dock = Vec::new();
    for (i, (name, glyph, tile, ink, pinned, running)) in APPS.into_iter().enumerate() {
        let side = SIDE as u32;
        let tex = p.gfx.texture(side, side, None, true)?;
        let rtv = tex.rtv.clone().unwrap();
        let target =
            Target { rtv: &rtv, size: (SIDE as f32, SIDE as f32), origin: (0.0, 0.0), scale: 1.0, clear: true, backdrop: [0.0; 4] };
        let theme = Theme::resolve(&Config::default(), &System::default());
        let env = Env {
            theme: &theme,
            lang: Lang::Fr,
            input: &Input::default(),
            fades: &mut Fades::default(),
            dt: 0.0,
            still: true,
            picture: 0.0,
        };
        p.paint(&target, env, |ui| {
            let r = Rect::new(0.0, 0.0, SIDE as f32, SIDE as f32);
            if let Some((a, b)) = tile {
                ui.d.gradient(r, 0.0, Color::hex(a), Color::hex(b));
                ui.d.glyph(glyph, r.inset(30.0), Color::hex(ink));
            } else {
                ui.d.glyph(glyph, r.inset(4.0), Color::hex(ink));
            }
        })?;
        let icon = p.icons.insert(&p.gfx, &image::read_back(&p.gfx, &tex.tex)?.px)?;
        dock.push(DockItem { key: name.into(), name: name.into(), icon: Some(icon), kind: ItemKind::App, pinned, running, active: i == 2 });
    }
    let icon = |i: usize| dock[i].icon;
    let process = |i: usize, name: &str, cpu: f32, mb: u64| Process { name: name.into(), icon: icon(i), cpu, memory: mb << 20 };
    let mut stats = Stats {
        cpu_name: "Ryzen 7 9800X3D".into(),
        cores: (0..16).map(|i| 0.10 + 0.35 * (i as f32 * 2.3).sin().abs() + if i == 14 { 0.45 } else { 0.0 }).collect(),
        by_cpu: vec![
            process(1, "Navigateur", 0.037, 0),
            process(6, "Studio", 0.024, 0),
            process(3, "Messages", 0.016, 0),
            process(2, "Terminal", 0.014, 0),
            process(0, "Explorateur", 0.004, 0),
        ],
        mem_used: 11_210_000_000,
        mem_total: 64 << 30,
        by_memory: vec![
            process(1, "Navigateur", 0.0, 1430),
            process(6, "Studio", 0.0, 812),
            process(3, "Messages", 0.0, 550),
            process(4, "Musique", 0.0, 359),
            process(0, "Explorateur", 0.0, 238),
        ],
        modules: ["G.Skill", "G.Skill"].map(|v| MemoryModule { vendor: v.into(), size_mb: 32768, speed: 6000, kind: "DDR5" }).to_vec(),
        ..Default::default()
    };
    for i in 0..SAMPLES {
        let t = i as f32;
        stats
            .cpu
            .push((0.16 + 0.14 * (t * 0.31).sin() + 0.12 * (t * 0.83).sin() + 0.40 * (-(t - 27.0).powi(2) / 7.0).exp()).clamp(0.04, 1.0));
        stats.mem.push(0.150 + 0.018 * (t * 0.12).sin());
    }
    stats.cpu.push(0.11);
    dock.push(DockItem {
        key: "trash".into(),
        name: "Corbeille".into(),
        icon: None,
        kind: ItemKind::Trash,
        pinned: true,
        running: false,
        active: false,
    });
    Ok(Model {
        dock,
        bar: Bar {
            app: "Terminal".into(),
            has_window: true,
            date: "sam. 26 déc.".into(),
            time: "21:26".into(),
            link: Link::Wifi(3),
            battery: Some(Battery { level: 0.82, charging: false }),
            sound: Some(Sound { level: 0.6, muted: false }),
            input: "FR".into(),
            tray: Vec::new(),
        },
        stats,
        autostart: true,
        config_error: None,
    })
}
