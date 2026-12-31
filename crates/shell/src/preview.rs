//! `oedess --preview out.png`: draws the shell into a picture, without touching the desktop.
//!
//! It runs the exact code that draws the real thing, on made-up data. The pictures of the README come from here, and so do
//! the visual checks in CI.

mod music;
mod servers;

use std::f32::consts::{PI, TAU};
use std::path::PathBuf;

use oedess_core::calendar::Date;
use oedess_core::color::Color;
use oedess_core::config::{
    Appearance, City, Config, Edge, Engine, GlassMode, IconLook, Island, LOOKS, Mirror, Module, Set, Shape, Spot, Style, Wide, Widget,
};
use oedess_core::geom::Rect;
use oedess_core::listing::Item;
use oedess_core::smbios::MemoryModule;
use oedess_core::snow::{Shelf, Weather as Sky, World};
use oedess_core::style::{System, Theme};
use oedess_core::text::{Lang, S};
use oedess_core::vt::Term;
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
use crate::views::desk::{Band, DeskView, Layer};
use crate::views::dock::DockView;
use crate::views::files::{FilesView, Folder, Place, State};
use crate::views::frame::{self, Frame, STRIP};
use crate::views::menu::Space;
use crate::views::music::MusicView;
use crate::views::notices::{self, Bubble};
use crate::views::servers::{self as board, ServersView};
use crate::views::settings::SettingsView;
use crate::views::switcher::{self, Switcher};
use crate::views::tasks::{self, TasksView};
use crate::views::terminal::{self, TerminalView};
use crate::views::{Reveal, launcher, menu, panel, power, settings};

/// Scenes that open one panel under its place in the menu bar.
const PANELS: [(&str, PanelKind); 15] = [
    ("timer", PanelKind::Timer),
    ("bluetooth", PanelKind::Bluetooth),
    ("call", PanelKind::Call),
    ("notices", PanelKind::Notices),
    ("volume", PanelKind::Volume),
    ("gpu", PanelKind::Gpu),
    ("pads", PanelKind::Pads),
    ("phone", PanelKind::Phone),
    ("locked", PanelKind::Phone),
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
    /// Where the pointer is on an open panel.
    over: Option<(f32, f32)>,
    wallpaper: Option<PathBuf>,
    /// A maximised window right below the bar.
    topped: bool,
    /// Milliseconds since another player came on display.
    swapped: Option<u64>,
    /// How far the island has opened.
    opening: Option<f32>,
    /// The place whose glass is being set.
    spot: Spot,
    widget: Widget,
    /// What is typed in the launcher.
    query: String,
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
        over: None,
        wallpaper: None,
        topped: false,
        swapped: None,
        opening: None,
        spot: Spot::All,
        widget: Widget::Weather,
        query: String::new(),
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
            "--over" => a.over = v.split_once('x').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?))),
            "--wallpaper" => a.wallpaper = Some(v.into()),
            "--size" => {
                let (w, h) = v.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).ok_or("--size needs WxH")?;
                a.size = (w, h);
            }
            "--edge" => a.config.dock.position = *Edge::ALL.iter().find(|s| s.key() == v).ok_or("unknown edge")?,
            "--bar" => a.config.bar.shape = *Shape::ALL.iter().find(|s| s.key() == v).ok_or("auto, line or islands")?,
            "--ultrawide" => a.config.bar.ultrawide = *Wide::ALL.iter().find(|s| s.key() == v).ok_or("edges or center")?,
            "--refraction" => a.config.glass.all.refraction = Some(number()?),
            "--blur" => a.config.glass.all.blur = Some(number()?),
            "--tint" => a.config.glass.all.tint = Some(number()?),
            "--dispersion" => a.config.glass.all.dispersion = Some(number()?),
            "--mirror" => a.config.glass.mirror = *Mirror::ALL.iter().find(|s| s.key() == v).ok_or("off, control or all")?,
            "--topped" => a.topped = v == "on",
            "--swapped" => a.swapped = Some(number()? as u64),
            "--island" => a.config.bar.island = *Island::ALL.iter().find(|s| s.key() == v).ok_or("black, glass or cover")?,
            "--island-open" => a.config.bar.island_open = *Island::ALL.iter().find(|s| s.key() == v).ok_or("black, glass or cover")?,
            "--hollow" => a.config.glass.hollow = number()?,
            "--edge-width" => a.config.glass.all.edge = Some(number()?),
            "--shine" => a.config.glass.all.shine = Some(number()?),
            "--vivid" => a.config.glass.all.vivid = Some(number()?),
            "--tint-color" => a.config.glass.all.tint_color = Some(v.clone()),
            "--spot" => a.spot = *Spot::ALL.iter().find(|s| s.key() == v).ok_or("unknown place")?,
            "--opening" => a.opening = Some(number()?),
            "--merged" => a.config.bar.merge_titles = v == "on",
            "--widget" => a.widget = *Widget::ALL.iter().find(|s| s.key() == v).ok_or("unknown widget")?,
            // `ground=color,color=#ff5a5f,strength=0.8` for the same.
            "--dress" => {
                let sets = v.split(',').filter_map(|s| s.split_once('=')).map(|(k, v)| match v.parse::<f32>() {
                    Ok(n) => format!("{k} = {n:?}\n"),
                    Err(_) => format!("{k} = \"{v}\"\n"),
                });
                let src = format!("[widgets.looks.{}]\n{}", a.widget.key(), sets.collect::<String>());
                a.config.widgets.looks.extend(Config::parse(&src)?.widgets.looks);
            }
            "--widgets" => a.config.widgets.enabled = v == "on",
            "--query" => a.query = v.clone(),
            // One of the themes of the music.
            "--look" => {
                let l = LOOKS.iter().find(|l| l.name.eq_ignore_ascii_case(v)).ok_or("unknown look")?;
                let sets = l.sets.iter().filter_map(|(k, v)| Some((k, (*v)?)));
                let src = sets.fold(String::new(), |s, (k, v)| match v {
                    Set::Number(n) => format!("{s}music.{k} = {n:?}\n"),
                    Set::Text(t) => format!("{s}music.{k} = \"{t}\"\n"),
                });
                a.config.music = Config::parse(&src)?.music;
            }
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
                    "desktop" => Tab::Desktop,
                    "widgets" => Tab::Widgets,
                    "music" => Tab::Music,
                    "notices" => Tab::Notices,
                    "plugins" => Tab::Plugins,
                    "launcher" => Tab::Launcher,
                    "updates" => Tab::Updates,
                    "snow" => Tab::Snow,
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
    let mut model = demo(&mut p, a.lang)?;
    model.looks.clone_from(&a.config.widgets.looks);
    model.bar.merged = a.config.bar.merge_titles;
    model.bar.island = Some(crate::model::Isle {
        plain: (a.topped as u8 as f32, a.config.bar.height.unwrap_or(30.0)),
        ..crate::model::Isle::of(&a.config.bar)
    });
    if let Some(ms) = a.swapped {
        let at = std::time::Instant::now() - std::time::Duration::from_millis(ms);
        model.swap = Some(crate::model::Swap { at, from: Some(0), left: "Firefox".into() });
        let pictures: Vec<_> = model.dock.iter().filter_map(|i| i.icon).collect();
        let shown = model.playing.iter_mut().chain(&mut model.others);
        shown.zip(pictures).for_each(|(p, icon)| p.cover = Some(icon));
    }
    let (w, h) = ((a.size.0 * a.scale) as u32, (a.size.1 * a.scale) as u32);
    let sys = System { accent: Color::hex(0x3d8bff), ..Default::default() };
    let theme = Theme::resolve(&a.config, &sys);

    let night = Theme::resolve(
        &Config { appearance: Appearance::Dark, ..a.config.clone() },
        &System { accent: theme.accent, ..Default::default() },
    );
    let res = Backdrop::resolution((w, h));
    let load = |res| match &a.wallpaper {
        Some(path) => image::load(path, (w, h), res, Fit::Fill, [0; 3]),
        None => Ok(wallpaper(res.0, res.1)),
    };
    let backdrop = Backdrop::from_image(&p.gfx, &load(res)?, theme.frost)?;
    let canvas = p.gfx.texture(w, h, Some(&load((w, h))?.px), true)?;
    let rtv = canvas.rtv.clone().unwrap();

    if a.scene == "wallpaper" {
        return image::save_png(&image::read_back(&p.gfx, &canvas.tex)?, &a.out);
    }
    let fonts = [a.config.terminal.font.as_str(), "Cascadia Mono", "Consolas"];
    let cell = p.atlas.set_mono(&p.gfx, &fonts, a.config.terminal.size)?;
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

    if a.scene == "sum" {
        let sum = "1920 / 1080 * 27";
        (model.launcher.query, model.launcher.sum) = (sum.into(), oedess_core::sum::solve(sum));
    }
    if a.scene == "actions" {
        let q = match (a.query.as_str(), a.lang) {
            ("", Lang::Fr) => "éte",
            ("", _) => "shut",
            (q, _) => q,
        };
        let found = Tool::ALL.into_iter().filter(|t| t.score(&oedess_core::search::fold(q), a.lang).is_some());
        (model.launcher.query, model.launcher.found) = (q.into(), found.map(Hit::Tool).collect());
    }
    if a.scene == "found" {
        (model.launcher.query, model.launcher.found) = ("no".into(), [1, 2, 9].map(Hit::Program).into());
    }
    model.bar.counts = a.config.bar.enabled && a.config.bar.center.contains(&Module::Media);
    if a.query == "alone" {
        model.playing = None;
        model.others.clear();
    }
    if a.scene == "going" || matches!(a.query.as_str(), "going" | "alone") {
        model.timer = Some(Ticking { left: 7 * 60 + 24, total: 600, runs: true });
    }
    if matches!(a.scene.as_str(), "call" | "going") {
        let since = std::time::Instant::now().checked_sub(std::time::Duration::from_secs(754)).unwrap_or_else(std::time::Instant::now);
        let icon = model.dock.get(4).and_then(|i| i.icon);
        model.call = Some(Call { app: "Discord".into(), key: String::new(), icon, since, muted: a.topped, volume: Some(0.8) });
    }
    if a.scene == "arrange" {
        model.arranging = true;
    }
    if a.scene == "search" {
        let q = if a.query.is_empty() { "no" } else { &a.query };
        let fr = a.lang == Lang::Fr;
        let file = |en: (&str, &str, &str), other: (&str, &str, &str)| {
            let (name, folder, size) = if fr { other } else { en };
            Found { path: name.into(), name: name.into(), folder: false, about: format!("{folder} · {size}") }
        };
        let l = &mut model.launcher;
        let f = oedess_core::search::fold(q);
        l.found = (0..l.programs.len()).filter(|i| launcher::score(&l.programs[*i], &f).is_some()).map(Hit::Program).collect();
        l.found.extend(Tool::ALL.into_iter().filter(|t| t.score(&f, a.lang).is_some()).map(Hit::Tool));
        l.query = q.into();
        l.timer = oedess_core::timer::asked(&f);
        l.files = vec![
            file(("Notes of the meeting.docx", "Documents", "48 KB"), ("Notes de réunion.docx", "Documents", "48 Ko")),
            file(("notes.md", "Projects", "2 KB"), ("notes.md", "Projets", "2 Ko")),
            file(("November photos.zip", "Downloads", "214 MB"), ("Novembre, photos.zip", "Téléchargements", "214 Mo")),
        ];
        l.only = if a.tab == Tab::Glass { Only::Files } else { Only::All };
    }
    if a.scene == "locked" {
        model.bar.phones.iter_mut().for_each(|p| (p.room, p.battery) = (None, Some(12)));
        model.bar.phone_link = false;
    }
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
        desk.arrange(Widget::ALL, &model.files, &|_| Some(None), area);
        shot.surface(Rect::new(0.0, 0.0, a.size.0, a.size.1), Input::default(), |ui| desk.draw(ui, &model, Layer::Lying))?;
        if a.scene == "band" {
            let (from, to) = ((a.size.0 * 0.22, a.size.1 * 0.24), (a.size.0 * 0.56, a.size.1 * 0.72));
            desk.band = Some(Band::new(from, to));
            desk.advance(0.0, true, true);
            let life = a.opening.unwrap_or(1.0);
            desk.let_go(life);
            shot.surface(Rect::new(0.0, 0.0, a.size.0, a.size.1), Input::default(), |ui| desk.draw(ui, &model, Layer::Held))?;
        }
    }
    if a.scene == "snow" {
        demo_terminal(&mut shot, a, cell)?;
        // The dock stands in front of it all, and holds some too.
        shot.rehearse(at, &Input::default(), |ui| dock.draw(ui, size, room, true, &model))?;
        let glass = dock.rest_area(size).translate(at.x, at.y);
        let world = demo_snow(a.size, a.scale, glass, a.opening);
        let high = crate::views::snow::Heights::of(&world);
        shot.p.gfx.can_snow(true);
        high.send(&shot.p.gfx)?;
        let px = (a.size.0 * a.scale, a.size.1 * a.scale);
        let sky = Rect::new(0.0, 0.0, a.size.0, a.size.1);
        shot.surface(sky, Input::default(), |ui| crate::views::snow::draw(&mut ui.d, &world, &high, (0.0, 0.0), px))?;
    }
    shot.settle(at, Input { pointer, ..Default::default() }, |ui| dock.draw(ui, size, room, true, &model))?;

    // Popups
    if a.scene == "music" && a.config.bar.island_open != Island::Glass {
        shot.theme = &night;
    }
    let popup = |shot: &mut Shot, kind: PanelKind, x: f32| -> Result<f32> {
        let s = panel::size(kind, &model);
        if let Some(pill) = nodes.iter().find(|n| kind == PanelKind::Media && n.action == Some(Action::Panel(kind))).map(|n| n.rect) {
            let r = Rect::new(pill.center().0 - s.0 * 0.5, theme.bar_margin + 2.0 - crate::views::MARGIN, s.0, s.1);
            let from = (pill.w, theme.bar_height - 2.0 * theme.island_inset());
            shot.settle(r, Input::default(), |ui| panel::draw(ui, &mut Reveal::held(from, a.opening.unwrap_or(1.0)), s, kind, &model))?;
            return Ok(x);
        }
        let x = x.min(a.size.0 - s.0 + 2.0 * crate::views::MARGIN - 8.0);
        let r = Rect::new(x - crate::views::MARGIN, below - crate::views::MARGIN, s.0, s.1);
        let view = |ui: &mut Ui| panel::draw(ui, &mut Reveal::done(), s, kind, &model);
        // Caught on its way.
        if a.swapped.is_some() {
            shot.surface(r, Input::default(), view).map(drop)?
        } else {
            shot.settle(r, Input { pointer: a.over, ..Default::default() }, view)?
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
        "bubbles" => {
            let mut all: Vec<Bubble> = {
                let mut d = crate::gfx::Draw::new(&shot.p.gfx, &mut shot.p.atlas, &shot.p.icons, a.scale);
                model.notices.iter().map(|n| Bubble::new(&mut d, n.clone()).there()).collect()
            };
            let s = notices::size(&all);
            let r = Rect::new(a.size.0 - s.0 + crate::views::MARGIN - 8.0, below - crate::views::MARGIN, s.0, s.1);
            shot.settle(r, Input { pointer: a.over, ..Default::default() }, |ui| notices::draw(ui, &mut all))?;
        }
        "arrange" => {
            popup(&mut shot, PanelKind::Control, anchor(&Action::Panel(PanelKind::Control)))?;
        }
        s if PANELS.iter().any(|p| p.0 == s) => {
            let kind = PANELS.iter().find(|p| p.0 == s).unwrap().1;
            {
                popup(&mut shot, kind, anchor(&Action::Panel(kind)))?;
            }
        }
        s @ ("launcher" | "search" | "found" | "sum" | "actions" | "about") => {
            let kind = if s == "about" { PanelKind::About } else { PanelKind::Launcher };
            // Over the first favorite, whose star shows.
            let input = Input { pointer: a.over.or((s == "launcher").then_some((100.0, 150.0))), ..Default::default() };
            let s = panel::size(kind, &model);
            let r = Rect::new((a.size.0 - s.0) * 0.5, (a.size.1 - s.1) * 0.42, s.0, s.1);
            shot.settle(r, input, |ui| panel::draw(ui, &mut Reveal::done(), s, kind, &model))?;
        }
        "menu" | "window" => {
            let kind = if a.scene == "menu" { MenuKind::Edit } else { MenuKind::Window };
            let entries = menu::entries(
                kind,
                a.lang,
                Space { wide: a.size.0 > 2.0 * a.size.1, screens: 2, on_top: true, islands: true, twice: false, update: None },
            );
            let x = anchor(&Action::Menu(kind));
            let mut s = (0.0, 0.0);
            shot.surface(Rect::new(0.0, 0.0, 1.0, 1.0), Input::default(), |ui| s = menu::size(&mut ui.d, &entries, a.lang))?;
            let r = Rect::new(x - crate::views::MARGIN, below - crate::views::MARGIN, s.0, s.1);
            let input = Input { pointer: Some((90.0, 150.0)), ..Default::default() };
            shot.settle(r, input, |ui| menu::draw(ui, &mut Reveal::done(), s, &entries, None))?;
        }
        "power" => {
            if let Some(l) = &mut model.leaving {
                l.left = a.opening.map(|k| ((k * 30.0).round() as u32, 30));
            }
            if let Some(l) = &model.leaving {
                shot.theme = &night;
                let r = Rect::new(0.0, 0.0, a.size.0, a.size.1);
                shot.settle(r, Input::default(), |ui| power::draw(ui, &mut Reveal::done(), a.size, l))?;
            }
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
        "terminal" => demo_terminal(&mut shot, a, cell)?,
        "files" => {
            let s = (900.0, 500.0);
            let (folder, places) = (demo_folder(a.lang), demo_places(a.lang));
            // The faces of the applications of the dock stand for those of files.
            let face = |_: &Folder, i: &Item| model.dock[if i.folder { 1 } else { 5 + i.name.len() % 4 }].icon;
            let view = FilesView { folder: &folder, places: &places, icon: &face, today: Date::new(2026, 12, 26), local: |t| t, cut: &[] };
            let name = folder.title("");
            let tabs = Frame { tabs: vec![&name], glyph: Glyph::Folder, at: 0, kinds: false, zoomed: false, front: true };
            shot.settle(Rect::new((a.size.0 - s.0) * 0.5, (a.size.1 - s.1) * 0.42, s.0, s.1), Input::default(), |ui| {
                frame::ground(ui, s, false, 0.25);
                view.draw(ui, s);
                frame::strip(ui, &tabs, s.0);
            })?;
        }
        // The window of the music: its first page, a list, what plays, its settings, and how to begin.
        s if s.starts_with("songs") => {
            let s = (a.size.0.min(1180.0), a.size.1.min(760.0));
            let demo = music::demo(shot.p, &a.scene, a.lang);
            let own = &Theme::resolve(&a.config, &sys);
            let theme = demo.theme(&a.config, &sys);
            let mut shot = Shot { p: &mut *shot.p, theme: &theme, ..shot };
            shot.backdrop.blur(&shot.p.gfx, theme.window.frost, Rect::new(0.0, 0.0, 1.0, 1.0))?;
            let art = |c: &oedess_core::spotify::Cover, px: f32| {
                let n = if px <= 72.0 { 0 } else { 1 + (px > 380.0) as usize };
                Some(demo.covers[c.small.parse::<usize>().ok()?][n])
            };
            let view = MusicView {
                m: &demo.m,
                c: &a.config.music,
                glass: &a.config.glass,
                own,
                art: &art,
                now: 0.0,
                hour: 19,
                zoomed: false,
                front: true,
            };
            let r = Rect::new((a.size.0 - s.0) * 0.5, (a.size.1 - s.1) * 0.5, s.0, s.1);
            shot.settle(r, Input { pointer: a.over, ..Default::default() }, |ui| {
                view.ground(ui, s);
                view.draw(ui, s);
            })?;
        }
        // The window of the servers: a console, the files, one of them, and how to begin.
        s if s.starts_with("servers") => {
            let s = (a.size.0.min(1180.0), a.size.1.min(760.0));
            let l = board::layout(s, false);
            let m = servers::demo(&a.scene, board::grid(&l, cell, a.scale));
            let view = ServersView { m: &m, cell, zoomed: false, front: true, today: Date::new(2026, 12, 26), local: |t| t };
            let r = Rect::new((a.size.0 - s.0) * 0.5, (a.size.1 - s.1) * 0.5, s.0, s.1);
            shot.settle(r, Input { pointer: a.over, ..Default::default() }, |ui| {
                frame::ground(ui, s, false, 0.25);
                view.draw(ui, s);
            })?;
        }
        "tasks" => {
            let s = tasks::size();
            let mut v = TasksView { reveal: Reveal::done(), picked: Some("Studio".into()), armed: true, ..Default::default() };
            let r = Rect::new((a.size.0 - s.0) * 0.5, (a.size.1 - s.1) * 0.42, s.0, s.1);
            shot.settle(r, Input::default(), |ui| v.draw(ui, &model))?;
        }
        "settings" => {
            let s = settings::size();
            let mut v = SettingsView { reveal: Reveal::done(), tab: a.tab, spot: a.spot, widget: a.widget, ..Default::default() };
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
        let mut fades = self.rehearse(r, &input, &mut view)?;
        self.frame(r, &input, 0.0, &mut fades, view)?;
        Ok(())
    }

    /// The first half of that: nothing shows yet, but the view knows where everything goes.
    fn rehearse(&mut self, r: Rect, input: &Input, mut view: impl FnMut(&mut Ui)) -> Result<Fades> {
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
                input,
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
        Ok(fades)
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

const SESSION: &str = "\x1b[36mPS\x1b[0m C:\\Projects\\garden> \x1b[93mgit\x1b[0m status --short --branch
\x1b[32m## main\x1b[0m...\x1b[31morigin/main\x1b[0m [ahead 2]
 \x1b[31mM\x1b[0m src/seeds.rs
 \x1b[31mM\x1b[0m src/weather.rs
\x1b[31m??\x1b[0m notes/spring.md

\x1b[36mPS\x1b[0m C:\\Projects\\garden> \x1b[93mcargo\x1b[0m test
\x1b[1;32m   Compiling\x1b[0m garden v0.4.0
\x1b[1;32m    Finished\x1b[0m \x1b[34m`test`\x1b[0m profile in 1.84s

running 5 tests
test seeds::sorted_by_season ... \x1b[32mok\x1b[0m
test seeds::none_is_planted_twice ... \x1b[32mok\x1b[0m
test weather::frost_moves_the_date ... \x1b[32mok\x1b[0m
test weather::rain_saves_the_water ... \x1b[32mok\x1b[0m
test notes::accents_survive ... \x1b[32mok\x1b[0m

test result: \x1b[32mok\x1b[0m. 5 passed; 0 failed

\x1b[36mPS\x1b[0m C:\\Projects\\garden> ";

fn demo_folder(lang: Lang) -> Folder {
    let base = if lang == Lang::Fr { "C:\\Projets\\Jardin" } else { "C:\\Projects\\Garden" };
    let mut f = Folder::new(base.into());
    // Seconds since 1970 on the day of the demonstration, at noon.
    let noon = 1_798_286_400;
    let item = |(name, kb, days): (&'static str, u64, i64)| Item {
        name: say(name, lang).into(),
        folder: kb == 0,
        size: kb << 10,
        modified: noon - days * 86_400 - 1_000 * kb as i64 % 7_000,
        hidden: false,
    };
    f.items = [
        ("Photos", 0, 0),
        ("Plans", 0, 3),
        ("Invoices", 0, 12),
        ("Seeds.xlsx", 48, 0),
        ("Watering.docx", 31, 1),
        ("Greenhouse.pdf", 2_310, 4),
        ("Shed.png", 5_120, 9),
        ("Spring.md", 6, 0),
    ]
    .map(item)
    .into();
    f.state = State::Ready;
    f.arrange();
    f.picked.insert(4);
    f
}

fn demo_places(lang: Lang) -> Vec<Place> {
    let folder = |(s, glyph): (S, Glyph)| Place { label: s.get(lang).into(), path: s.get(Lang::En).into(), glyph, room: None };
    let mut all: Vec<Place> = [
        (S::Desktop, Glyph::Screen),
        (S::Downloads, Glyph::Download),
        (S::Documents, Glyph::Note),
        (S::Pictures, Glyph::Picture),
        (S::MusicFolder, Glyph::Music),
        (S::Videos, Glyph::Film),
    ]
    .map(folder)
    .into();
    all.extend([("C:", 781, 931), ("D:", 1223, 1863)].map(|(d, used, whole)| Place {
        label: d.into(),
        path: format!("{d}\\"),
        glyph: Glyph::Disk,
        room: Some((used << 30, whole << 30)),
    }));
    all
}

const TERMINAL: (f32, f32) = (880.0, 520.0);

fn demo_terminal(shot: &mut Shot, a: &Args, cell: (f32, f32)) -> Result<()> {
    let s = TERMINAL;
    let body = Rect::new(0.0, STRIP, s.0, s.1 - STRIP);
    let (cols, rows) = terminal::fits(terminal::inside(body), cell, a.scale);
    let mut term = Term::new(cols, rows, 100);
    term.feed(SESSION.replace('\n', "\r\n").as_bytes());
    let view = TerminalView { term: &term, first: term.top(), picked: None, cell, front: true };
    let tabs = Frame { tabs: vec!["PowerShell", "Ubuntu"], glyph: Glyph::Terminal, at: 0, kinds: true, zoomed: false, front: true };
    shot.settle(Rect::new((a.size.0 - s.0) * 0.5, (a.size.1 - s.1) * 0.42, s.0, s.1), Input::default(), |ui| {
        frame::ground(ui, s, false, a.config.terminal.opacity);
        view.draw(ui, body);
        frame::strip(ui, &tabs, s.0);
    })
}

/// It has snowed for a while, and somebody has had time to play. `dock`: where that is. `fall`: how long ago one of the snowmen was
/// knocked over, in seconds.
fn demo_snow(size: (f32, f32), scale: f32, dock: Rect, fall: Option<f32>) -> World {
    let (w, h) = (size.0 * scale, size.1 * scale);
    let weather = Sky { amount: 1.0, size: 1.0, wind: 0.25, depth: 0.6, unit: scale };
    let mut world = World::new(vec![Rect::new(0.0, 0.0, w, h)], weather, 9);
    let (tw, th) = (TERMINAL.0 * scale, TERMINAL.1 * scale);
    let (x, y) = ((w - tw) * 0.5, (h - th) * 0.42);
    let dock = dock.scale(scale);
    let flat = |id, x, y, w| Shelf { id, x, y, w, ground: false, low: Vec::new() };
    let mut shelves = World::grounds(world.rooms());
    let on = Shelf { low: vec![(dock.x, dock.right(), 0.5)], ..flat(2, dock.x + 9.0 * scale, dock.y, dock.w - 18.0 * scale) };
    shelves.extend([flat(1, x + 4.0 * scale, y, tw - 8.0 * scale), on]);
    world.place(&shelves, 0.01);
    let pass = |world: &mut World, seconds: f32| {
        for _ in 0..(seconds * 60.0) as u32 {
            world.step(1.0 / 60.0);
            world.place(&shelves, 1.0 / 60.0);
        }
    };
    world.cover(0.72);
    pass(&mut world, 14.0);
    // From the foot up.
    for (at, foot, sizes) in [(0.12, h, &[62.0, 44.0, 32.0][..]), (0.89, h, &[50.0, 36.0]), (0.40, y, &[31.0, 22.0])] {
        let mut top = foot - 24.0 * scale;
        for r in sizes {
            world.put(at * w, top - r * scale, r * scale);
            top -= 2.0 * r * scale;
            pass(&mut world, 1.3);
        }
    }
    for (x, foot, r) in [(0.215, h, 24.0), (0.238, h, 15.0), (0.805, h, 21.0), (0.69, y, 18.0)] {
        world.put(x * w, foot - 60.0 * scale, r * scale);
    }
    world.point(0.55 * w, 0.62 * h);
    pass(&mut world, 3.0);
    // Somebody has just thrown one at the window.
    world.throw(0.62 * w, y - 130.0 * scale, 24.0 * scale, (-1300.0 * scale, 1500.0 * scale));
    pass(&mut world, 0.20);
    if let Some(seconds) = fall {
        world.throw(w - 47.0 * scale, h - 150.0 * scale, 46.0 * scale, (-2600.0 * scale, 0.0));
        pass(&mut world, seconds);
    }
    world
}

/// The demonstration is written in English.
fn say(en: &'static str, lang: Lang) -> &'static str {
    if lang == Lang::En {
        return en;
    }
    match en {
        "File Explorer" => "Explorateur de fichiers",
        "Browser" => "Navigateur",
        "Music" => "Musique",
        "Colours" => "Couleurs",
        "Preferences" => "Réglages",
        "Apps" => "Applications",
        "Monitor" => "Moniteur",
        "Explorer" => "Explorateur",
        "Calendar" => "Agenda",
        "Calculator" => "Calculatrice",
        "Notebook" => "Carnet",
        "Mail" => "Courrier",
        "Drawing" => "Dessin",
        "Clock" => "Horloge",
        "Player" => "Lecteur",
        "Weather" => "Météo",
        "System" => "Paramètres",
        "Spreadsheet" => "Tableur",
        "Translator" => "Traduction",
        "Meetings" => "Visio",
        "Messages, 3 unread" => "Messages, 3 non lus",
        "Launcher" => "Lanceur",
        "Recycle Bin" => "Corbeille",
        "Sat 26 Dec" => "sam. 26 déc.",
        "Workshop" => "Atelier",
        "Workshop guests" => "Atelier invités",
        "Station" => "Gare",
        "Saturday 26 December" => "samedi 26 décembre",
        "December 2026" => "décembre 2026",
        "Sunday 27 December" => "dimanche 27 décembre",
        "Invoices" => "Factures",
        "Seeds.xlsx" => "Semis.xlsx",
        "Watering.docx" => "Arrosage.docx",
        "Greenhouse.pdf" => "Serre.pdf",
        "Shed.png" => "Cabane.png",
        "Spring.md" => "Printemps.md",
        "Holidays 2026" => "Vacances 2026",
        "Cover letter.docx" => "Lettre de motivation.docx",
        "Windows 11 Pro 25H2" => "Windows 11 Professionnel 25H2",
        "New release" => "Nouveauté",
        "Northern lights, live" => "Aurores boréales, en concert",
        "Copy finished" => "Copie terminée",
        "128 pictures are in Holidays 2026" => "128 images sont dans Vacances 2026",
        "The seedlings have arrived! Shall we plant them on Saturday morning, if it does not rain?" => {
            "Les semis sont arrivés ! On les plante samedi matin, s’il ne pleut pas ?"
        }
        "Team meeting" => "Point d’équipe",
        "Family dinner" => "Dîner en famille",
        "Mon" => "lun",
        "Tue" => "mar",
        "Wed" => "mer",
        "Thu" => "jeu",
        "Fri" => "ven",
        "Sat" => "sam",
        "Sun" => "dim",
        _ => en,
    }
}

/// The cover of a record that does not exist: a moon over the sea, or lights in the north.
pub(crate) fn cover(which: usize, side: usize) -> Vec<u8> {
    let mut px = Vec::with_capacity(side * side * 4);
    for i in 0..side * side {
        let (x, y) = ((i % side) as f32 / side as f32, (i / side) as f32 / side as f32);
        let c = if which > 1 {
            let pairs = [
                [0xffd84d, 0xd8436b],
                [0x0b3d3a, 0x7fe0c0],
                [0xf4efe6, 0xe4572e],
                [0x101828, 0x3d7bff],
                [0xffb1c8, 0x6a2c70],
                [0x1f2a14, 0xb7d968],
                [0x2b0f3a, 0xff7ac6],
                [0xe9f1f7, 0x274690],
            ];
            let [a, b] = pairs[which % pairs.len()].map(Color::hex);
            let far = ((x - 0.5).powi(2) + (y - 0.5).powi(2)).sqrt();
            let k = match which % 4 {
                0 => ((far * 34.0).sin() * 4.0 + 0.5).clamp(0.0, 1.0) * (1.0 - far),
                1 => ((x + y + (y * 9.0).sin() * 0.12) * 5.0).fract().powi(3),
                2 => ((0.30 - far) * 80.0).clamp(0.0, 1.0) * (0.55 + 0.45 * (y * 26.0).sin().signum()),
                _ => ((y - 0.5 - 0.2 * (x * 12.0).sin() * (1.0 - x)) * 40.0).clamp(0.0, 1.0),
            };
            a.mix(b, k)
        } else if which == 0 {
            let sky = Color::hex(0x2b2a6e).mix(Color::hex(0xf08a5d), (y / 0.62).powi(2).min(1.0));
            let moon = ((0.17 - ((x - 0.62).powi(2) + (y - 0.36).powi(2)).sqrt()) * 60.0).clamp(0.0, 1.0);
            let waves = (y * 130.0 + (x * 9.0).sin() * 2.0).sin() * 0.5 + 0.5;
            let path = (1.0 - ((x - 0.62) / (0.05 + (y - 0.62) * 0.5)).abs()).clamp(0.0, 1.0) * waves;
            let sea = Color::hex(0x7a3b69).mix(Color::hex(0x14163c), (y - 0.62) / 0.38).mix(Color::hex(0xffd9a0), path * 0.8);
            if y > 0.62 { sea } else { sky.mix(Color::hex(0xfff0cf), moon) }
        } else {
            let veil = (1.0 - ((y - 0.42 - 0.12 * (x * 7.0).sin()) / 0.30).abs()).clamp(0.0, 1.0);
            Color::hex(0x071326).mix(Color::hex(0x2fe0a0).mix(Color::hex(0x7a5cff), x), veil * veil)
        };
        px.extend([c.b, c.g, c.r, 1.0].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8));
    }
    px
}

fn demo(p: &mut Painter, lang: Lang) -> Result<Model> {
    let say = |en| say(en, lang);
    // name, glyph, tile colours (None: a free-standing shape), glyph colour, pinned, running
    type Demo = (&'static str, Glyph, Option<(u32, u32)>, u32, bool, bool);
    const APPS: [Demo; 11] = [
        ("File Explorer", Glyph::Folder, None, 0xf6c343, true, true),
        ("Browser", Glyph::Compass, Some((0x3aa0ff, 0x1657d8)), 0xffffff, true, true),
        ("Terminal", Glyph::Terminal, Some((0x2c313a, 0x14171c)), 0xe9eef5, true, true),
        ("Messages", Glyph::Bubble, Some((0x6c7bff, 0x4a55e8)), 0xffffff, true, true),
        ("Music", Glyph::Music, Some((0xff6a7e, 0xe8304f)), 0xffffff, true, false),
        ("Notes", Glyph::Note, Some((0xfafafa, 0xe8e8ea)), 0xd9962b, true, false),
        ("Studio", Glyph::Wave, Some((0x17c3a2, 0x078a78)), 0xffffff, true, false),
        ("Colours", Glyph::Palette, None, 0xb074ff, true, false),
        ("Preferences", Glyph::Gear, Some((0x9aa4b2, 0x616b7a)), 0xffffff, true, false),
        ("Apps", Glyph::Grid, Some((0xffa24a, 0xf0701c)), 0xffffff, false, true),
        ("Monitor", Glyph::Processor, None, 0x4bd07f, false, true),
    ];
    let mut dock = Vec::new();
    for (i, (name, glyph, tile, ink, pinned, running)) in APPS.into_iter().enumerate() {
        let name = say(name);
        let side = SIDE as u32;
        let tex = p.gfx.texture(side, side, None, true)?;
        let rtv = tex.rtv.clone().unwrap();
        let target =
            Target { rtv: &rtv, size: (SIDE as f32, SIDE as f32), origin: (0.0, 0.0), scale: 1.0, clear: true, backdrop: [0.0; 4] };
        let theme = Theme::resolve(&Config::default(), &System::default());
        let env = Env {
            backdrop: None,
            theme: &theme,
            lang,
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
    let covers = [0, 1].map(|i| p.icons.insert(&p.gfx, &cover(i, SIDE)).ok());
    let icon = |i: usize| dock[i].icon;
    let notices: Vec<Notice> = [
        (3, "Messages", "Camille", "The seedlings have arrived! Shall we plant them on Saturday morning, if it does not rain?", 0),
        (4, "Music", "New release", "Northern lights, live", 4),
        (0, "File Explorer", "Copy finished", "128 pictures are in Holidays 2026", 95),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (of, app, title, text, age))| Notice {
        id: i as u32,
        target: app.into(),
        app: say(app).into(),
        title: say(title).into(),
        text: say(text).into(),
        age,
        icon: icon(of),
    })
    .collect();
    let process = |i: usize, name: &'static str, cpu: f32, mb: u64| Process {
        name: say(name).into(),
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
            process(1, "Browser", 0.037, 0),
            process(6, "Studio", 0.024, 0),
            process(3, "Messages", 0.016, 0),
            process(2, "Terminal", 0.014, 0),
            process(0, "Explorer", 0.004, 0),
        ],
        mem_used: 11_210_000_000,
        mem_total: 64 << 30,
        by_memory: vec![
            process(1, "Browser", 0.0, 1430),
            process(6, "Studio", 0.0, 812),
            process(3, "Messages", 0.0, 550),
            process(4, "Music", 0.0, 359),
            process(0, "Explorer", 0.0, 238),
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
        "Calendar",
        "Calculator",
        "Notebook",
        "Mail",
        "Drawing",
        "Explorer",
        "Clock",
        "Journal",
        "Player",
        "Messages",
        "Weather",
        "Music",
        "Browser",
        "Notes",
        "System",
        "Photos",
        "Podcasts",
        "Studio",
        "Spreadsheet",
        "Terminal",
        "Translator",
        "Meetings",
    ];
    let programs: Vec<Program> = names
        .map(say)
        .iter()
        .map(|n| Program { name: (*n).into(), target: (*n).into(), key: String::new(), folded: n.to_lowercase() })
        .collect();
    let tray =
        [(3, "Messages, 3 unread", true), (4, "Music", true), (6, "G502 X – 67%", true), (0, "Explorer", false), (5, "System", false)];
    let tray = tray.map(|(i, tip, shown)| TrayIcon {
        level: oedess_core::icon::percentage(tip),
        key: i as u32,
        icon: icon(i),
        fine: true,
        tip: say(tip).into(),
        program: tip.to_lowercase(),
        shown,
    });
    let apps = dock.len();
    let program_icons = programs.iter().enumerate().filter_map(|(i, p)| Some((p.target.clone(), dock[i % apps].icon?))).collect();
    let mut launcher = dock[0].clone();
    (launcher.key, launcher.name, launcher.icon) = ("launcher".into(), say("Launcher").into(), None);
    (launcher.kind, launcher.pinned, launcher.running, launcher.active) = (ItemKind::Launcher, true, false, false);
    let faces: Vec<_> = dock.iter().map(|d| d.icon).collect();
    let dock_names: Vec<_> = dock.iter().map(|d| d.name.clone()).collect();
    dock.insert(0, launcher);
    dock.push(DockItem {
        key: "trash".into(),
        name: say("Recycle Bin").into(),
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
        looks: Default::default(),
        displays: vec![
            display(1, [-1920.0, 512.0, 0.0, 1592.0], Lit::Off),
            display(2, [0.0, 0.0, 3440.0, 1440.0], Lit::On),
            display(3, [3440.0, 0.0, 6000.0, 1440.0], Lit::Black),
        ],
        disable: false,
        prism: true,
        firefox: Some(oedess_core::firefox::State::Off),
        firefox_failed: false,
        discord: Some(crate::sys::discord::State::Off),
        discord_waits: None,
        steam: Some(crate::sys::steam::State::Off),
        steam_waits: None,
        motionless: true,
        dock,
        bar: Bar {
            on_top: true,
            merged: false,
            island: None,
            counts: false,
            app: "Terminal".into(),
            has_window: true,
            menus: Vec::new(),
            date: say("Sat 26 Dec").into(),
            time: "21:26".into(),
            link: Link::Wifi(3),
            battery: Some(Battery { level: 0.82, charging: false, plugged: false, left: Some(312), saver: false }),
            sound: Some(Sound { level: 0.6, muted: false }),
            input: if lang == Lang::Fr { "FR" } else { "EN" }.into(),
            pads: vec![
                Pad { name: "Xbox Series X|S".into(), seat: Some(1), charge: Charge::Level(3), radio: Some(1) },
                Pad { name: "DualSense".into(), seat: None, charge: Charge::Unknown, radio: None },
            ],
            phones: vec![Phone {
                id: "phone".into(),
                name: "Pixel 9".into(),
                battery: Some(64),
                charging: true,
                room: Some((143 << 30, 238 << 30)),
            }],
            phone_link: true,
            tray: tray.to_vec(),
            tray_room: 12,
        },
        tasks: stats.by_memory.clone(),
        stats,
        control: Control {
            wifi: Some(true),
            bluetooth: Some(true),
            brightness: Some(0.72),
            focus: Some(false),
            media: Some(Media { title: "Clair de lune".into(), artist: "Claude Debussy".into(), playing: true }),
        },
        tiles: Config::default().control.tiles,
        arranging: false,
        held: None,
        devices: [
            ("Studio headphones", DeviceKind::Headphones, true, Some(82)),
            ("Xbox Wireless Controller", DeviceKind::Pad, true, Some(66)),
            ("Kitchen speaker", DeviceKind::Speaker, false, None),
            ("MX Keys", DeviceKind::Keyboard, false, None),
        ]
        .map(|(n, kind, on, level)| Device { id: n.into(), radio: Some(1), name: say(n).into(), kind, on, level, waits: false })
        .to_vec(),
        timer: None,
        aim: 20,
        call: None,
        connection: Connection {
            name: say("Workshop").into(),
            adapter: "Wi-Fi 7 320MHz".into(),
            address: "192.168.1.24".into(),
            down: 4.2e6,
            up: 3.4e5,
            networks: [
                ("Workshop", 3, true, true),
                ("Workshop guests", 3, true, false),
                ("Studio 4", 2, true, false),
                ("Station", 1, false, false),
            ]
            .map(|(n, bars, secured, on)| Network { name: say(n).into(), bars, secured, connected: on, known: on })
            .to_vec(),
            denied: false,
            wireless: true,
        },
        traffic,
        calendar: Calendar {
            today: Date::new(2026, 12, 26),
            shown: Date::new(2026, 12, 26),
            first: 0,
            long: say("Saturday 26 December").into(),
            title: say("December 2026").into(),
            days: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].map(|d| say(d).into()).to_vec(),
            picked: Date::new(2026, 12, 27),
            picked_long: say("Sunday 27 December").into(),
            busy: vec![Date::new(2026, 12, 20), Date::new(2026, 12, 27), Date::new(2026, 12, 31)],
            list: oedess_core::ics::parse(
                &format!(
                    "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:20261227T093000\nDTEND:20261227T103000\nSUMMARY:{}\nLOCATION:{}\n\
                     END:VEVENT\nBEGIN:VEVENT\nDTSTART:20261227T190000\nDTEND:20261227T210000\nSUMMARY:{}\nEND:VEVENT\nEND:VCALENDAR",
                    say("Team meeting"),
                    say("Meetings"),
                    say("Family dinner")
                ),
                |m| m,
            ),
        },
        launcher: Launcher {
            found: (0..programs.len()).map(Hit::Program).collect(),
            buttons: true,
            commands: true,
            favorites: vec![2, 5, 9, 12],
            recent: vec![1, 14, 4, 17, 8, 0, 11, 3, 15],
            programs,
            icons: program_icons,
            loaded: true,
            finds: true,
            web: Engine::Google,
            ..Default::default()
        },
        about: About {
            computer: "OEDESS".into(),
            windows: say("Windows 11 Pro 25H2").into(),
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
            cover: covers[0],
            tone: Some(Color::hex(0xb4532a)),
            since: std::time::Instant::now(),
            volume: Some(0.7),
        }),
        others: vec![Playing {
            track: Track {
                title: "Northern lights, live".into(),
                artist: "YouTube".into(),
                source: "Firefox".into(),
                playing: true,
                position: 12.0,
                length: 240.0,
            },
            cover: covers[1],
            tone: None,
            since: std::time::Instant::now(),
            volume: None,
        }],
        swap: None,
        pulse: None,
        update: Update::Latest,
        snows: false,
        pulled: None,
        naming: None,
        agenda: Agenda { linked: true, failed: false },
        outlook: Outlook { offered: true, ..Default::default() },
        leaving: Some(Leaving {
            op: SystemOp::ShutDown,
            left: None,
            open: [1, 2, 3, 6].map(|i: usize| (dock_names[i].clone(), faces[i])).into(),
        }),
        weather: Some(Weather {
            city: "Paris".into(),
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
            .map(|(c, minutes, day, ahead)| WorldClock { name: c.name(lang), minutes, day, ahead })
            .into(),
        drives: vec![
            Drive { name: "C:".into(), free: 150 << 30, total: 931 << 30 },
            Drive { name: "D:".into(), free: 640 << 30, total: 1863 << 30 },
        ],
        flow,
        desk_icons: ["Invoices", "Holidays 2026", "Cover letter.docx", "Budget.xlsx", "Studio"]
            .map(say)
            .iter()
            .enumerate()
            .filter_map(|(i, f)| Some(((*f).to_owned(), faces[i % faces.len()]?)))
            .collect(),
        files: ["Invoices", "Holidays 2026", "Cover letter.docx", "Budget.xlsx", "Studio"]
            .map(say)
            .map(|f| DeskFile { path: f.into(), name: f.into(), folder: !f.contains('.') })
            .into(),
        picked: vec!["Budget.xlsx".into()],
        notices,
        notices_denied: false,
        dark: true,
        autostart: true,
        config_error: None,
    })
}

#[cfg(test)]
mod tests {
    use windows::Win32::Graphics::Direct3D11::*;

    use super::*;

    /// What the graphics card takes to draw `f`, in microseconds: the middle one of many.
    fn weigh(p: &mut Painter, mut f: impl FnMut(&mut Painter)) -> f64 {
        let query = |kind| {
            let mut q = None;
            unsafe { p.gfx.device.CreateQuery(&D3D11_QUERY_DESC { Query: kind, MiscFlags: 0 }, Some(&mut q)).unwrap() };
            q.unwrap()
        };
        let (whole, from, to): (ID3D11Query, ID3D11Query, ID3D11Query) =
            (query(D3D11_QUERY_TIMESTAMP_DISJOINT), query(D3D11_QUERY_TIMESTAMP), query(D3D11_QUERY_TIMESTAMP));
        let c = p.gfx.ctx.clone();
        fn read<T: Default>(c: &ID3D11DeviceContext, q: &ID3D11Query) -> T {
            let mut v = T::default();
            while unsafe { c.GetData(q, Some((&raw mut v).cast()), size_of::<T>() as u32, 0) }.is_err()
                || unsafe { c.GetData(q, None, 0, 0) } != Ok(())
            {
                std::thread::yield_now();
            }
            v
        }
        let mut all: Vec<f64> = (0..400)
            .filter_map(|_| unsafe {
                c.Begin(&whole);
                c.End(&from);
                f(p);
                c.End(&to);
                c.End(&whole);
                c.Flush();
                std::thread::sleep(std::time::Duration::from_micros(300));
                let (a, b): (u64, u64) = (read(&c, &from), read(&c, &to));
                let d: D3D11_QUERY_DATA_TIMESTAMP_DISJOINT = read(&c, &whole);
                (!d.Disjoint.as_bool() && b > a).then(|| (b - a) as f64 * 1e6 / d.Frequency as f64)
            })
            .collect();
        all.sort_by(f64::total_cmp);
        all[all.len() / 2]
    }

    /// `cargo test --profile quick what_the_glass_costs -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn what_the_glass_costs() {
        let mut p = Painter::new("Segoe UI", 1.0).unwrap();
        println!("{}", p.gfx.name);
        let model = demo(&mut p, Lang::En).unwrap();
        let (w, h) = (2560, 1440);
        let dress = |look: IconLook, hollow: f32| {
            let mut c = Config::default();
            c.dock.icons = Some(look);
            c.glass.hollow = hollow;
            Theme::resolve(&c, &System::default())
        };
        let res = Backdrop::resolution((w, h));
        let backdrop = Backdrop::from_image(&p.gfx, &wallpaper(res.0, res.1), dress(IconLook::Tile, 0.0).frost).unwrap();
        let canvas = p.gfx.texture(w, h, None, true).unwrap();
        let rtv = canvas.rtv.clone().unwrap();
        for (what, look, hollow, dock) in [
            ("dock, tiles", IconLook::Tile, 0.0, true),
            ("dock, pebbles", IconLook::Lens, 0.0, true),
            ("dock, hollow pebbles", IconLook::Lens, 0.5, true),
            ("control centre", IconLook::Tile, 0.0, false),
            ("control centre, hollow", IconLook::Tile, 0.5, false),
            ("control centre, very hollow", IconLook::Tile, 1.0, false),
        ] {
            let theme = dress(look, hollow);
            let mut view = DockView::default();
            view.sync(&model.dock, true);
            let size = if dock { view.size(&theme, model.dock.len(), w as f32) } else { panel::size(PanelKind::Control, &model) };
            let took = weigh(&mut p, |p| {
                let target = Target {
                    rtv: &rtv,
                    size,
                    origin: (0.0, 0.0),
                    scale: 1.0,
                    clear: true,
                    backdrop: [0.0, 0.0, 1.0 / w as f32, 1.0 / h as f32],
                };
                let env = Env {
                    backdrop: Some(&backdrop),
                    theme: &theme,
                    lang: Lang::En,
                    input: &Input::default(),
                    fades: &mut Fades::default(),
                    dt: 0.0,
                    still: true,
                    lamp: false,
                    picture: 1.0,
                };
                p.paint(&target, env, |ui| {
                    if dock {
                        view.draw(ui, size, w as f32, true, &model)
                    } else {
                        panel::draw(ui, &mut Reveal::done(), size, PanelKind::Control, &model)
                    }
                })
                .unwrap();
            });
            println!("{what}: {took:.0} µs");
        }
    }
}
