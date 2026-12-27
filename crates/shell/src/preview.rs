//! `oedess --preview out.png`: draws the shell into a picture, without touching the desktop.
//!
//! It runs the exact code that draws the real thing, on made-up data. The pictures of the README come from here, and so do
//! the visual checks in CI.

use std::f32::consts::{PI, TAU};
use std::path::PathBuf;

use oedess_core::calendar::Date;
use oedess_core::color::Color;
use oedess_core::config::{Appearance, City, Config, Edge, GlassMode, IconLook, Style, Wide, Widget};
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
use crate::sys::gpu::Card;
use crate::sys::player::Track;
use crate::ui::{Fades, Input, Ui};
use crate::views::bar::BarView;
use crate::views::desk::{DeskView, Layer};
use crate::views::dock::DockView;
use crate::views::menu::Space;
use crate::views::settings::SettingsView;
use crate::views::switcher::{self, Switcher};
use crate::views::tasks::{self, TasksView};
use crate::views::{Reveal, menu, panel, settings};

/// Scenes that open one panel under its place in the menu bar.
const PANELS: [(&str, PanelKind); 9] = [
    ("volume", PanelKind::Volume),
    ("gpu", PanelKind::Gpu),
    ("pads", PanelKind::Pads),
    ("music", PanelKind::Media),
    ("control", PanelKind::Control),
    ("calendar", PanelKind::Calendar),
    ("network", PanelKind::Network),
    ("battery", PanelKind::Battery),
    ("displays", PanelKind::Displays),
];

struct Args {
    out: PathBuf,
    scene: String,
    size: (f32, f32),
    scale: f32,
    pointer: Option<f32>,
    wallpaper: Option<PathBuf>,
    /// A maximised window right below the bar.
    topped: bool,
    /// Milliseconds since another player came on display.
    swapped: Option<u64>,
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
        topped: false,
        swapped: None,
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
            "--size" => {
                let (w, h) = v.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).ok_or("--size needs WxH")?;
                a.size = (w, h);
            }
            "--edge" => a.config.dock.position = *Edge::ALL.iter().find(|s| s.key() == v).ok_or("unknown edge")?,
            "--ultrawide" => a.config.bar.ultrawide = *Wide::ALL.iter().find(|s| s.key() == v).ok_or("edges or center")?,
            "--refraction" => a.config.glass.refraction = Some(number()?),
            "--blur" => a.config.glass.blur = Some(number()?),
            "--tint" => a.config.glass.tint = Some(number()?),
            "--dispersion" => a.config.glass.dispersion = Some(number()?),
            "--topped" => a.topped = v == "on",
            "--swapped" => a.swapped = Some(number()? as u64),
            "--merged" => a.config.bar.merge_titles = v == "on",
            "--widgets" => a.config.widgets.enabled = v == "on",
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
                    "widgets" => Tab::Widgets,
                    "plugins" => Tab::Plugins,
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
    let mut model = demo(&mut p)?;
    model.bar.merged = a.config.bar.merge_titles;
    if let Some(ms) = a.swapped {
        let at = std::time::Instant::now() - std::time::Duration::from_millis(ms);
        model.swap = Some(crate::model::Swap { at, from: Some(0), left: "Firefox".into() });
        let pictures: Vec<_> = model.dock.iter().filter_map(|i| i.icon).collect();
        let shown = model.playing.iter_mut().chain(&mut model.others);
        shown.zip(pictures).for_each(|(p, icon)| p.cover = Some(icon));
    }
    let (w, h) = ((a.size.0 * a.scale) as u32, (a.size.1 * a.scale) as u32);
    let theme = Theme::resolve(&a.config, &System { accent: Color::hex(0x3d8bff), ..Default::default() });

    let res = Backdrop::resolution((w, h));
    let load = |res| match &a.wallpaper {
        Some(path) => image::load(path, (w, h), res, Fit::Fill, [0; 3]),
        None => Ok(wallpaper(res.0, res.1)),
    };
    let backdrop = Backdrop::from_image(&p.gfx, &load(res)?, theme.dock.frost)?;
    let canvas = p.gfx.texture(w, h, Some(&load((w, h))?.px), true)?;
    let rtv = canvas.rtv.clone().unwrap();

    if a.scene == "wallpaper" {
        return image::save_png(&image::read_back(&p.gfx, &canvas.tex)?, &a.out);
    }
    let mut shot = Shot {
        p: &mut p,
        backdrop: &backdrop,
        rtv: &rtv,
        screen: a.size,
        scale: a.scale,
        theme: &theme,
        lang: a.lang,
        solid: a.config.glass.mode == GlassMode::Solid,
    };

    if a.scene == "cold" {
        // Nobody reads the temperature yet.
        (model.stats.cpu_heat, model.stats.cpu_own) = (None, Some(false));
    }

    // Menu bar
    let open = match a.scene.as_str() {
        "desktop" | "cpu" | "cold" => Some(Action::Panel(PanelKind::Cpu)),
        "memory" => Some(Action::Panel(PanelKind::Memory)),
        "tray" => Some(Action::Panel(PanelKind::Tray)),
        "menu" => Some(Action::Menu(MenuKind::Edit)),
        "window" => Some(Action::Menu(MenuKind::Window)),
        s => PANELS.iter().find(|p| p.0 == s).map(|p| Action::Panel(p.1)),
    };
    let under = backdrop.luminance(Rect::new(0.0, 0.0, 1.0, 0.03));
    let middle = (a.size.1 * 16.0 / 9.0).min(a.size.0);
    let bar = BarView {
        left: &a.config.bar.left,
        center: &a.config.bar.center,
        right: &a.config.bar.right,
        height: theme.bar_height,
        margin: theme.bar_margin,
        zone: if a.config.bar.ultrawide == Wide::Center { ((a.size.0 - middle) * 0.5, (a.size.0 + middle) * 0.5) } else { (0.0, a.size.0) },
        backdrop: under,
        solid: a.topped as u8 as f32,
        open: open.clone(),
    };
    let bar_h = theme.bar_height + 2.0 * theme.bar_margin + 10.0;
    let nodes = shot.surface(Rect::new(0.0, 0.0, a.size.0, bar_h), Input::default(), |ui| bar.draw(ui, a.size.0, &model))?;
    let below = theme.bar_height + theme.bar_margin + 6.0;
    let anchor = |act: &Action| nodes.iter().find(|n| n.action.as_ref() == Some(act)).map_or(200.0, |n| n.rect.x);

    // Dock
    let mut dock = DockView::default();
    dock.sync(&model.dock, true);
    let top = theme.bar_height + theme.bar_margin;
    let room = if theme.dock_edge == Edge::Bottom { a.size.0 } else { a.size.1 - top };
    let size = dock.size(&theme, model.dock.len(), room);
    let (mx, my) = ((a.size.0 - size.0) * 0.5, top + (a.size.1 - top - size.1) * 0.5);
    let (at, pointer) = match theme.dock_edge {
        Edge::Bottom => (Rect::new(mx, a.size.1 - size.1, size.0, size.1), a.pointer.map(|x| (x * size.0, size.1 - 34.0))),
        Edge::Left => (Rect::new(0.0, my, size.0, size.1), a.pointer.map(|y| (34.0, y * size.1))),
        Edge::Right => (Rect::new(a.size.0 - size.0, my, size.0, size.1), a.pointer.map(|y| (size.0 - 34.0, y * size.1))),
    };
    if a.config.widgets.enabled {
        let side = theme.icon_size + 2.0 * (theme.dock_pad + theme.dock_margin);
        let area = match theme.dock_edge {
            Edge::Bottom => Rect::new(0.0, top, a.size.0, a.size.1 - top - side),
            Edge::Left => Rect::new(side, top, a.size.0 - side, a.size.1 - top),
            Edge::Right => Rect::new(0.0, top, a.size.0 - side, a.size.1 - top),
        };
        let mut desk = DeskView::default();
        desk.arrange(Widget::ALL, &model.files, &Default::default(), area);
        shot.surface(Rect::new(0.0, 0.0, a.size.0, a.size.1), Input::default(), |ui| desk.draw(ui, &model, Layer::Lying))?;
    }
    shot.settle(at, Input { pointer, ..Default::default() }, |ui| dock.draw(ui, size, room, true))?;

    // Popups
    let popup = |shot: &mut Shot, kind: PanelKind, x: f32| -> Result<f32> {
        let s = panel::size(kind, &model);
        let x = x.min(a.size.0 - s.0 + 2.0 * crate::views::MARGIN - 8.0);
        let r = Rect::new(x - crate::views::MARGIN, below - crate::views::MARGIN, s.0, s.1);
        let view = |ui: &mut Ui| panel::draw(ui, &mut Reveal::done(), s, kind, &model);
        // Caught on its way.
        if a.swapped.is_some() {
            shot.surface(r, Input::default(), view).map(drop)?
        } else {
            shot.settle(r, Input::default(), view)?
        }
        Ok(x)
    };
    match a.scene.as_str() {
        "desktop" => {
            let x = popup(&mut shot, PanelKind::Cpu, anchor(&Action::Panel(PanelKind::Cpu)))?;
            popup(&mut shot, PanelKind::Memory, x - 312.0 - 28.0 - 12.0)?;
        }
        "cpu" | "cold" => {
            popup(&mut shot, PanelKind::Cpu, anchor(&Action::Panel(PanelKind::Cpu)))?;
        }
        "memory" => {
            popup(&mut shot, PanelKind::Memory, anchor(&Action::Panel(PanelKind::Memory)))?;
        }
        "tray" => {
            popup(&mut shot, PanelKind::Tray, anchor(&Action::Panel(PanelKind::Tray)))?;
        }
        s if PANELS.iter().any(|p| p.0 == s) => {
            let kind = PANELS.iter().find(|p| p.0 == s).unwrap().1;
            {
                popup(&mut shot, kind, anchor(&Action::Panel(kind)))?;
            }
        }
        s @ ("launcher" | "about") => {
            let kind = if s == "about" { PanelKind::About } else { PanelKind::Launcher };
            let s = panel::size(kind, &model);
            let r = Rect::new((a.size.0 - s.0) * 0.5, (a.size.1 - s.1) * 0.42, s.0, s.1);
            shot.settle(r, Input::default(), |ui| panel::draw(ui, &mut Reveal::done(), s, kind, &model))?;
        }
        "menu" | "window" => {
            let kind = if a.scene == "menu" { MenuKind::Edit } else { MenuKind::Window };
            let entries = menu::entries(kind, a.lang, Space { wide: a.size.0 > 2.0 * a.size.1, screens: 2, on_top: true });
            let x = anchor(&Action::Menu(kind));
            let mut s = (0.0, 0.0);
            shot.surface(Rect::new(0.0, 0.0, 1.0, 1.0), Input::default(), |ui| s = menu::size(&mut ui.d, &entries, a.lang))?;
            let r = Rect::new(x - crate::views::MARGIN, below - crate::views::MARGIN, s.0, s.1);
            let input = Input { pointer: Some((90.0, 150.0)), ..Default::default() };
            shot.settle(r, input, |ui| menu::draw(ui, &mut Reveal::done(), s, &entries, None))?;
        }
        "switcher" => {
            let card = |(i, d): (usize, &DockItem)| switcher::Card {
                hwnd: i as isize,
                title: d.name.clone(),
                icon: d.icon,
                shape: 1.5,
                minimized: i > 2,
                leaving: i == 3,
                cell: Rect::default(),
            };
            let mut list = Switcher { cards: model.dock.iter().skip(1).take(5).enumerate().map(card).collect(), at: 1, size: (0.0, 0.0) };
            list.arrange((a.size.0 * 0.86, a.size.1 * 0.80));
            let s = list.size;
            let r = Rect::new((a.size.0 - s.0) * 0.5, (a.size.1 - s.1) * 0.5, s.0, s.1);
            let input = Input { pointer: list.cards.first().map(|c| (c.cell.right() - 20.0, c.cell.y + 18.0)), ..Default::default() };
            shot.settle(r, input, |ui| list.draw(ui, &mut Reveal::done()))?;
        }
        "tasks" => {
            let s = tasks::size();
            let mut v = TasksView { reveal: Reveal::done(), picked: Some("Studio".into()), armed: true, ..Default::default() };
            let r = Rect::new((a.size.0 - s.0) * 0.5, (a.size.1 - s.1) * 0.42, s.0, s.1);
            shot.settle(r, Input::default(), |ui| v.draw(ui, &model))?;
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
    backdrop: &'a Backdrop,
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
        let env = Env {
            backdrop: Some(self.backdrop),
            theme: self.theme,
            lang: self.lang,
            input,
            fades,
            dt,
            still: false,
            lamp: true,
            picture: if self.solid { 0.0 } else { 1.0 },
        };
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
            let env = Env {
                backdrop: Some(self.backdrop),
                theme: self.theme,
                lang: self.lang,
                input: &input,
                fades: &mut fades,
                dt: 0.05,
                still: false,
                lamp: true,
                picture: 1.0,
            };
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
            backdrop: None,
            theme: &theme,
            lang: Lang::Fr,
            input: &Input::default(),
            fades: &mut Fades::default(),
            dt: 0.0,
            still: true,
            lamp: true,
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
    let process = |i: usize, name: &str, cpu: f32, mb: u64| Process {
        name: name.into(),
        pid: 0,
        count: 1 + i as u32 % 4,
        icon: icon(i),
        cpu,
        memory: mb << 20,
    };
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
        card: Some(Card { load: 0.34, heat: Some(58.0), power: Some(0.41), fan: Some(1180), used: 5 << 30, total: 12 << 30 }),
        cpu_heat: Some(52.0),
        cpu_own: Some(true),
        heat_shown: [true; 2],
        card_name: "GeForce RTX 5070".into(),
        modules: ["G.Skill", "G.Skill"].map(|v| MemoryModule { vendor: v.into(), size_mb: 32768, speed: 6000, kind: "DDR5" }).to_vec(),
        ..Default::default()
    };
    for i in 0..SAMPLES {
        let t = i as f32;
        stats
            .cpu
            .push((0.16 + 0.14 * (t * 0.31).sin() + 0.12 * (t * 0.83).sin() + 0.40 * (-(t - 27.0).powi(2) / 7.0).exp()).clamp(0.04, 1.0));
        stats.gpu.push((0.30 + 0.22 * (t * 0.24).sin()).clamp(0.02, 1.0));
        stats.cpu_heats.push(0.50 + 0.10 * (t * 0.21).sin());
        stats.heat.push(0.52 + 0.06 * (t * 0.1).sin());
        stats.mem.push(0.150 + 0.018 * (t * 0.12).sin());
    }
    stats.cpu.push(0.11);
    let mut traffic = oedess_core::history::History::default();
    for i in 0..SAMPLES {
        traffic.push(1e5 + 4.6e6 * ((i as f32 * 0.21).sin() * (i as f32 * 0.57).cos()).abs());
    }
    let names = [
        "Agenda",
        "Calculatrice",
        "Carnet",
        "Courrier",
        "Dessin",
        "Explorateur",
        "Horloge",
        "Journal",
        "Lecteur",
        "Messages",
        "Météo",
        "Musique",
        "Navigateur",
        "Notes",
        "Paramètres",
        "Photos",
        "Podcasts",
        "Studio",
        "Tableur",
        "Terminal",
        "Traduction",
        "Visio",
    ];
    let programs: Vec<Program> =
        names.iter().map(|n| Program { name: (*n).into(), target: (*n).into(), folded: n.to_lowercase() }).collect();
    let tray = [
        (3, "Messages, 3 non lus", true),
        (4, "Musique", true),
        (6, "G502 X – 67%", true),
        (0, "Explorateur", false),
        (5, "Paramètres", false),
    ];
    let tray = tray.map(|(i, tip, shown)| TrayIcon {
        level: oedess_core::icon::percentage(tip),
        key: i as u32,
        icon: icon(i),
        fine: true,
        tip: tip.into(),
        program: tip.to_lowercase(),
        shown,
    });
    let apps = dock.len();
    let program_icons = programs.iter().enumerate().filter_map(|(i, p)| Some((p.target.clone(), dock[i % apps].icon?))).collect();
    let mut launcher = dock[0].clone();
    (launcher.key, launcher.name, launcher.icon) = ("launcher".into(), "Lanceur".into(), None);
    (launcher.kind, launcher.pinned, launcher.running, launcher.active) = (ItemKind::Launcher, true, false, false);
    let faces: Vec<_> = dock.iter().map(|d| d.icon).collect();
    dock.insert(0, launcher);
    dock.push(DockItem {
        key: "trash".into(),
        name: "Corbeille".into(),
        icon: None,
        kind: ItemKind::Trash,
        pinned: true,
        running: false,
        active: false,
    });
    let mut flow = Traffic { down: 12.4e6, up: 3.0e4, ..Default::default() };
    for v in stats.cpu.iter() {
        flow.past.push(v * 2e7);
    }
    let display = |i: usize, place, state| Display { device: format!("DISPLAY{i}"), place, state };
    Ok(Model {
        displays: vec![
            display(1, [-1920.0, 512.0, 0.0, 1592.0], Lit::Off),
            display(2, [0.0, 0.0, 3440.0, 1440.0], Lit::On),
            display(3, [3440.0, 0.0, 6000.0, 1440.0], Lit::Black),
        ],
        disable: false,
        prism: true,
        motionless: true,
        dock,
        bar: Bar {
            on_top: true,
            merged: false,
            app: "Terminal".into(),
            has_window: true,
            menus: Vec::new(),
            date: "sam. 26 déc.".into(),
            time: "21:26".into(),
            link: Link::Wifi(3),
            battery: Some(Battery { level: 0.82, charging: false, plugged: false, left: Some(312), saver: false }),
            sound: Some(Sound { level: 0.6, muted: false }),
            input: "FR".into(),
            pads: vec![
                Pad { name: "Xbox Series X|S".into(), seat: Some(1), charge: Charge::Level(3), radio: Some(1) },
                Pad { name: "DualSense".into(), seat: None, charge: Charge::Unknown, radio: None },
            ],
            tray: tray.to_vec(),
            tray_room: 12,
        },
        tasks: stats.by_memory.clone(),
        stats,
        control: Control {
            wifi: Some(true),
            bluetooth: Some(false),
            brightness: Some(0.72),
            media: Some(Media { title: "Clair de lune".into(), artist: "Claude Debussy".into(), playing: true }),
        },
        connection: Connection {
            name: "Atelier".into(),
            adapter: "Wi-Fi 7 BE200 320MHz".into(),
            address: "192.168.1.24".into(),
            down: 4.2e6,
            up: 3.4e5,
            networks: [
                ("Atelier", 3, true, true),
                ("Atelier invités", 3, true, false),
                ("Studio 4", 2, true, false),
                ("Gare", 1, false, false),
            ]
            .map(|(n, bars, secured, on)| Network { name: n.into(), bars, secured, connected: on, known: on })
            .to_vec(),
            denied: false,
            wireless: true,
        },
        traffic,
        calendar: Calendar {
            today: Date::new(2026, 12, 26),
            shown: Date::new(2026, 12, 26),
            first: 0,
            long: "samedi 26 décembre".into(),
            title: "décembre 2026".into(),
            days: ["lun", "mar", "mer", "jeu", "ven", "sam", "dim"].map(String::from).to_vec(),
            picked: Date::new(2026, 12, 27),
            picked_long: "dimanche 27 décembre".into(),
            busy: vec![Date::new(2026, 12, 20), Date::new(2026, 12, 27), Date::new(2026, 12, 31)],
            list: oedess_core::ics::parse(
                "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:20261227T093000\nDTEND:20261227T103000\nSUMMARY:Point d’équipe\nLOCATION:Visio\n\
                 END:VEVENT\nBEGIN:VEVENT\nDTSTART:20261227T190000\nDTEND:20261227T210000\nSUMMARY:Dîner en famille\nEND:VEVENT\nEND:VCALENDAR",
                |m| m,
            ),
        },
        launcher: Launcher { found: (0..programs.len()).collect(), programs, icons: program_icons, loaded: true, ..Default::default() },
        about: About {
            computer: "ATELIER".into(),
            windows: "Windows 11 Professionnel 25H2".into(),
            graphics: "GeForce RTX 5070".into(),
            screens: "3440 × 1440 · 2560 × 1440".into(),
            uptime: 312,
            disk: (412 << 30, 953 << 30),
        },
        playing: Some(Playing {
            track: Track {
                title: "Clair de lune".into(),
                artist: "Claude Debussy".into(),
                source: "Spotify".into(),
                playing: false,
                position: 127.0,
                length: 302.0,
            },
            cover: None,
            tone: Some(Color::hex(0xb4532a)),
            since: std::time::Instant::now(),
            volume: Some(0.7),
        }),
        others: vec![Playing {
            track: Track {
                title: "What is the world fastest drone?".into(),
                artist: "YouTube".into(),
                source: "Firefox".into(),
                playing: true,
                position: 12.0,
                length: 240.0,
            },
            cover: None,
            tone: None,
            since: std::time::Instant::now(),
            volume: None,
        }],
        swap: None,
        pulse: None,
        pulled: None,
        naming: None,
        agenda: Agenda { linked: true, failed: false },
        weather: Some(Weather {
            city: "Annecy".into(),
            now: 7.6,
            code: 2,
            daylight: true,
            high: 9.0,
            low: 2.0,
            hours: [(10, 2, 7.0), (11, 2, 8.0), (12, 0, 9.0), (13, 61, 8.0), (14, 61, 8.0), (15, 3, 7.0)]
                .map(|(hour, code, heat)| Hour { hour, code, daylight: true, heat })
                .into(),
            sun: vec![(499, 1002), (500, 1003)],
            offset: 3600,
        }),
        weather_failed: false,
        clock: (21, 26),
        utc: 9 * 60 + 10,
        world: [(City::NewYork, 926, 0, -360), (City::London, 1226, 0, -60), (City::Dubai, 26, 1, 180), (City::Tokyo, 326, 1, 480)]
            .map(|(c, minutes, day, ahead)| WorldClock { name: c.name(Lang::Fr), minutes, day, ahead })
            .into(),
        drives: vec![
            Drive { name: "C:".into(), free: 150 << 30, total: 931 << 30 },
            Drive { name: "D:".into(), free: 640 << 30, total: 1863 << 30 },
        ],
        flow,
        desk_icons: ["Factures", "Vacances 2026", "Lettre de motivation.docx", "Budget.xlsx", "Studio"]
            .iter()
            .enumerate()
            .filter_map(|(i, f)| Some(((*f).to_owned(), faces[i % faces.len()]?)))
            .collect(),
        files: ["Factures", "Vacances 2026", "Lettre de motivation.docx", "Budget.xlsx", "Studio"]
            .map(|f| DeskFile { path: f.into(), name: f.into(), folder: !f.contains('.') })
            .into(),
        picked: vec!["Budget.xlsx".into()],
        dark: true,
        autostart: true,
        config_error: None,
    })
}
