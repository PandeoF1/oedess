//! The application: owns every surface, reacts to events, and sleeps the rest of the time.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use oedess_core::config::{self, Config, GlassMode, Module, Motion, Visibility};
use oedess_core::geom::Rect;
use oedess_core::style::{BarShape, System, Theme};
use oedess_core::text::{Lang, S};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmFlush, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::INFINITE;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{ABN_FULLSCREENAPP, ABN_POSCHANGED};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};

use crate::access::Request;
use crate::gfx::Backdrop;
use crate::gfx::icons::IconId;
use crate::live::Live;
use crate::model::*;
use crate::paint::Painter;
use crate::sys::apps::{self, Pin, Win, Windows};
use crate::sys::audio::Audio;
use crate::sys::pictures::{Done, Job, Loader};
use crate::sys::tray::Tray;
use crate::sys::{commands, config_dir, look, net, stats, taskbar, wallpaper};
use crate::ui::{Id, Input, Node};
use crate::views::bar::BarView;
use crate::views::dock::{DockView, Drag};
use crate::views::menu::{self, Entry};
use crate::views::settings::{self, SettingsView};
use crate::views::{MARGIN, Reveal, panel};
use crate::window::*;

const HOTKEY_DOCK: usize = 1;
const HOTKEY_BAR: usize = 2;

enum Content {
    Menu { entries: Vec<Entry>, armed: Option<usize> },
    Panel(PanelKind),
}

struct Popup {
    surface: Surface,
    content: Content,
    reveal: Reveal,
    /// The action that opened it; doing it again closes it.
    source: Action,
}

/// What the pointer is doing between a press and its release.
enum Gesture {
    None,
    Click {
        surface: isize,
        id: Id,
        right: bool,
        at: (f32, f32),
    },
    Slide {
        surface: isize,
        id: Id,
    },
    /// Moving the settings window: pointer and window positions at the start.
    Move {
        from: POINT,
        origin: (i32, i32),
    },
}

pub struct App {
    ctl: HWND,
    comp: Composition,
    p: Painter,
    cfg: Config,
    /// Text of the configuration file, comments included.
    cfg_src: String,
    sys: System,
    theme: Theme,
    lang: Lang,
    text_scale: f32,

    monitor: HMONITOR,
    screen: RECT,
    scale: f32,

    model: Model,
    windows: Windows,
    wins: Vec<Win>,
    /// Last application window that had the focus: the target of the menus.
    front: isize,
    pins: Vec<Pin>,
    /// Running applications that are not pinned, in order of appearance.
    extras: Vec<String>,
    icons: HashMap<String, Option<IconId>>,
    tray_icons: Vec<IconId>,
    /// Process name to icon key.
    process_keys: HashMap<String, String>,

    dock: Option<Surface>,
    dock_view: DockView,
    dock_strip: Option<taskbar::Strip>,
    bar: Option<Surface>,
    bar_strip: Option<taskbar::Strip>,
    popup: Option<Popup>,
    closing: Vec<Popup>,
    settings: Option<(Surface, SettingsView)>,
    gesture: Gesture,

    /// Tells us about full-screen applications, even with both fixtures off.
    watch: Option<taskbar::Strip>,
    /// The Explorer whose taskbar we keep hidden, and the hook that notices it coming back.
    explorer: (u32, HWINEVENTHOOK),
    /// When to check that a new Explorer has honoured our strips, and how often to insist.
    strips_at: Option<Instant>,
    strips_tries: u32,
    /// Our own `TaskbarCreated` broadcast is about to reach us.
    echo: bool,
    loader: Loader,
    audio: Option<Audio>,
    tray: Option<Tray>,
    live: Option<Live>,
    live_picture: Option<Backdrop>,
    /// Capture target that has not received its first picture yet.
    live_waiting: Option<Backdrop>,
    saver: bool,
    sampler: stats::Sampler,
    taskbar_state: Option<u32>,
    location_hook: HWINEVENTHOOK,
    folder: HANDLE,

    fullscreen: bool,
    last_frame: Instant,
    clock_at: Instant,
    sample_at: Instant,
    refresh_at: Option<Instant>,
    save_at: Option<Instant>,
    hide_at: Option<Instant>,
    trim_at: Option<Instant>,
    quit: bool,
}

unsafe extern "system" fn on_win_event(_: HWINEVENTHOOK, event: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    // Object 0 is the window itself; carets and pointers report here too.
    if object == 0 && child == 0 {
        push(Event::Message(WM_WINEVENT, event as usize, h.0 as isize));
    }
}

fn hook(event: std::ops::RangeInclusive<u32>, pid: u32, thread: u32) -> HWINEVENTHOOK {
    unsafe {
        SetWinEventHook(
            *event.start(),
            *event.end(),
            None,
            Some(on_win_event),
            pid,
            thread,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    }
}

pub fn overlap(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

impl App {
    pub fn new() -> Result<Self> {
        let ctl = controller()?;
        let dir = config_dir();
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("config.toml");
        let cfg_src = std::fs::read_to_string(&path).unwrap_or_else(|_| {
            let example = include_str!("../../../config.example.toml").to_owned();
            let _ = std::fs::write(&path, &example);
            example
        });
        let (cfg, config_error) = match Config::parse(&cfg_src) {
            Ok(c) => (c, None),
            Err(e) => (Config::default(), Some(e)),
        };
        let sys = look::system();
        let theme = Theme::resolve(&cfg, &sys);
        let lang = Lang::pick(&cfg.language, &look::language());
        let text_scale = look::text_scale();
        let p = Painter::new(&cfg.font, text_scale)?;
        let folder = unsafe {
            FindFirstChangeNotificationW(&HSTRING::from(dir.as_path()), false, FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME)
        };
        let now = Instant::now();
        let mut me = Self {
            ctl,
            comp: Composition::new()?,
            p,
            cfg,
            cfg_src,
            sys,
            theme,
            lang,
            text_scale,
            monitor: HMONITOR::default(),
            screen: RECT::default(),
            scale: 1.0,
            model: Model { autostart: look::autostart(), config_error, ..Default::default() },
            windows: Windows::default(),
            wins: Vec::new(),
            front: 0,
            pins: Vec::new(),
            extras: Vec::new(),
            icons: HashMap::new(),
            tray_icons: Vec::new(),
            process_keys: HashMap::new(),
            dock: None,
            dock_view: DockView::default(),
            dock_strip: None,
            bar: None,
            bar_strip: None,
            popup: None,
            closing: Vec::new(),
            settings: None,
            gesture: Gesture::None,
            watch: Some(taskbar::Strip::new(ctl, true)),
            explorer: Default::default(),
            strips_at: None,
            strips_tries: 0,
            echo: false,
            loader: Loader::new(ctl, WM_LOADED),
            audio: Audio::new(ctl, WM_AUDIO).ok(),
            tray: None,
            live: None,
            live_picture: None,
            live_waiting: None,
            saver: false,
            sampler: stats::Sampler::default(),
            taskbar_state: None,
            location_hook: HWINEVENTHOOK::default(),
            folder: folder.unwrap_or(INVALID_HANDLE_VALUE),
            fullscreen: false,
            last_frame: now,
            clock_at: now,
            sample_at: now,
            refresh_at: None,
            save_at: None,
            hide_at: None,
            trim_at: Some(now + Duration::from_secs(3)),
            quit: false,
        };
        me.model.stats.cpu_name = stats::cpu_name();
        me.read_power();
        me.model.bar.link = net::link();
        me.model.bar.sound = me.audio.as_ref().and_then(Audio::state);
        net::watch(ctl, WM_NETWORK);
        unsafe {
            let _ = RegisterShellHookWindow(ctl);
            let mods = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
            // Taken by another program? Then the shortcut is simply not ours.
            let _ = RegisterHotKey(Some(ctl), HOTKEY_DOCK as i32, mods, b'D' as u32);
            let _ = RegisterHotKey(Some(ctl), HOTKEY_BAR as i32, mods, b'B' as u32);
        }
        for r in [
            EVENT_SYSTEM_FOREGROUND..=EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_MOVESIZEEND..=EVENT_SYSTEM_MOVESIZEEND,
            EVENT_SYSTEM_MINIMIZESTART..=EVENT_SYSTEM_MINIMIZEEND,
            EVENT_OBJECT_CLOAKED..=EVENT_OBJECT_UNCLOAKED,
        ] {
            hook(r, 0, 0);
        }
        me.follow_explorer();
        me.find_monitor();
        me.load_pins();
        me.refresh();
        me.configure(true)?;
        Ok(me)
    }

    /// Hooks the current Explorer. Returns true if it is not the one we knew.
    fn follow_explorer(&mut self) -> bool {
        let Some(h) = taskbar::main_bar() else { return false };
        let mut pid = 0;
        let thread = unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        if pid == self.explorer.0 {
            return false;
        }
        if !self.explorer.1.is_invalid() {
            let _ = unsafe { UnhookWinEvent(self.explorer.1) };
        }
        self.explorer = (pid, hook(EVENT_OBJECT_SHOW..=EVENT_OBJECT_SHOW, pid, thread));
        true
    }

    /// Explorer started over: its taskbar is back and the space we had reserved is forgotten.
    fn explorer_restarted(&mut self) -> Result<()> {
        if self.taskbar_state.is_some() {
            taskbar::rehide();
        }
        if let Some(t) = &self.tray {
            t.raise();
        }
        self.strips_tries = 5;
        self.renew_strips()
    }

    fn renew_strips(&mut self) -> Result<()> {
        if self.taskbar_state.is_some() {
            taskbar::give_space_back();
        }
        (self.watch, self.bar_strip, self.dock_strip) = (None, None, None);
        self.watch = Some(taskbar::Strip::new(self.ctl, true));
        // While it is starting, Explorer accepts strips and then forgets them.
        self.strips_at = Some(Instant::now() + Duration::from_secs(2));
        self.configure(false)
    }

    /// Is the free part of the screen exactly what our strips leave?
    fn space_is_right(&self) -> bool {
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = unsafe { GetMonitorInfoW(self.monitor, &mut i) };
        let taken = |s: &Option<taskbar::Strip>| s.as_ref().map_or(0, |s| s.thickness);
        i.rcWork.top - i.rcMonitor.top == taken(&self.bar_strip) && i.rcMonitor.bottom - i.rcWork.bottom == taken(&self.dock_strip)
    }

    // ---------------------------------------------------------------------------------------------------------- main loop

    pub fn run(mut self) -> Result<()> {
        loop {
            let mut m = MSG::default();
            while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            while let Some(e) = next_event() {
                self.event(e)?;
            }
            self.timers()?;
            if self.quit {
                break;
            }
            if self.frame()? {
                // Something is still moving: wait for the compositor, not for a guess.
                let _ = unsafe { DwmFlush() };
                continue;
            }
            self.sleep();
        }
        self.restore();
        Ok(())
    }

    /// Blocks until a message, a file change or the next deadline. This is where the program spends its life.
    fn sleep(&mut self) {
        let now = Instant::now();
        let sampling = self.samples().then_some(self.sample_at);
        let next = [Some(self.clock_at), sampling, self.refresh_at, self.save_at, self.hide_at, self.trim_at, self.strips_at]
            .into_iter()
            .flatten()
            .min();
        let ms = next.map_or(INFINITE, |t| (t.saturating_duration_since(now).as_millis() as u32).saturating_add(1));
        let handles = [self.folder];
        let handles = (self.folder != INVALID_HANDLE_VALUE).then_some(&handles[..]);
        let r = unsafe { MsgWaitForMultipleObjectsEx(handles, ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
        if handles.is_some() && r == WAIT_OBJECT_0 {
            let _ = unsafe { FindNextChangeNotification(self.folder) };
            self.reload_config();
        }
    }

    fn timers(&mut self) -> Result<()> {
        let now = Instant::now();
        let due = |t: Option<Instant>| t.is_some_and(|t| t <= now);
        if now >= self.clock_at {
            self.clock_at = now + Duration::from_millis(look::next_tick(&self.cfg.bar.time) + 5);
            let (d, t) = look::clock(&self.cfg.bar.date, &self.cfg.bar.time, &self.cfg.language);
            if (&d, &t) != (&self.model.bar.date, &self.model.bar.time) {
                (self.model.bar.date, self.model.bar.time) = (d, t);
                self.redraw_bar();
            }
            self.read_power();
            self.check_trash();
        }
        if now >= self.sample_at {
            self.sample();
        }
        if due(self.refresh_at) {
            self.refresh_at = None;
            self.refresh();
            // It normally says so itself, but only once it is completely up.
            if self.follow_explorer() {
                self.explorer_restarted()?;
            }
        }
        if due(self.strips_at) {
            self.strips_at = None;
            if self.taskbar_state.is_some() {
                taskbar::rehide();
            }
            if self.strips_tries > 0 && !self.space_is_right() {
                self.strips_tries -= 1;
                self.renew_strips()?;
            }
        }
        if due(self.save_at) {
            self.save_at = None;
            let _ = std::fs::write(config_dir().join("config.toml"), &self.cfg_src);
        }
        if due(self.hide_at) {
            self.hide_at = None;
            if self.cfg.dock.visibility == Visibility::AutoHide
                && !matches!(&self.popup, Some(p) if matches!(p.source, Action::DockMenu(_)))
            {
                self.dock_view.shown.target = 0.0;
                self.redraw_dock();
            }
        }
        if due(self.trim_at) {
            self.trim_at = None;
            self.p.gfx.trim();
        }
        Ok(())
    }

    /// Draws whatever changed. Returns true while something is moving.
    fn frame(&mut self) -> Result<bool> {
        let now = Instant::now();
        let real = now - self.last_frame;
        self.last_frame = now;
        // After a pause the clock has run without us: the first frame must not jump.
        let dt = if real > Duration::from_millis(100) { 1.0 / 60.0 } else { real.as_secs_f32() } * self.cfg.motion.speed;
        let still = match self.cfg.motion.mode {
            Motion::Auto => !self.sys.animations,
            Motion::Full => false,
            Motion::Reduced => true,
        };
        let env = || SurfaceEnv { theme: &self.theme, lang: self.lang, dt, still };
        let screen = self.screen;
        // In live mode the glass looks at the captured screen instead of the wallpaper.
        let swapped = self.live_picture.is_some();
        if swapped {
            std::mem::swap(&mut self.p.backdrop, &mut self.live_picture);
        }
        let mut moving = false;

        if let Some(s) = self.bar.as_mut().filter(|s| s.shown() && (s.dirty || s.moving)) {
            let k = self.scale;
            let h = self.theme.bar_height / ((screen.bottom - screen.top) as f32 / k);
            let lum = self.live_picture.as_ref().or(self.p.backdrop.as_ref()).map_or(0.1, |b| b.luminance(Rect::new(0.0, 0.0, 1.0, h)));
            let view = BarView {
                left: &self.cfg.bar.left,
                center: &self.cfg.bar.center,
                right: &self.cfg.bar.right,
                height: self.theme.bar_height,
                margin: self.theme.bar_margin,
                backdrop: lum,
                open: self.popup.as_ref().map(|p| p.source.clone()),
            };
            let w = s.size().0;
            let model = &self.model;
            s.paint(&mut self.p, screen, env(), |ui| view.draw(ui, w, model))?;
            moving |= s.moving;
        }

        if let Some(s) = self.dock.as_mut().filter(|s| s.shown() && (s.dirty || s.moving)) {
            let size = s.size();
            let screen_w = (screen.right - screen.left) as f32 / self.scale;
            let labels = self.cfg.dock.labels && self.popup.is_none();
            let view = &mut self.dock_view;
            s.paint(&mut self.p, screen, env(), |ui| view.draw(ui, size, screen_w, labels))?;
            moving |= s.moving;
            // Only the visible dock may catch the mouse; the rest of the surface is empty space over other windows.
            let hot = view.hot_area(size, false);
            let area = if view.shown.target == 0.0 {
                Rect::new(hot.x, size.1 - 2.0, hot.w, 2.0)
            } else if view.hovering() || s.moving || view.drag.is_some() {
                Rect::new(hot.x - 60.0, 0.0, hot.w + 120.0, size.1)
            } else if self.cfg.dock.visibility == Visibility::Always {
                // The strip around the dock is reserved: there is only wallpaper to click, so the shadow can be whole.
                hot.inset(-36.0)
            } else {
                hot.inset(-10.0)
            };
            s.clip(area);
        }

        if let Some((s, view)) = self.settings.as_mut().filter(|(s, _)| s.dirty || s.moving) {
            let (cfg, model) = (&self.cfg, &self.model);
            s.paint(&mut self.p, screen, env(), |ui| view.draw(ui, cfg, model))?;
            moving |= s.moving;
        }

        for p in self.popup.iter_mut().chain(&mut self.closing).filter(|p| p.surface.dirty || p.surface.moving) {
            let size = p.surface.size();
            let (reveal, content, model) = (&mut p.reveal, &p.content, &self.model);
            p.surface.paint(&mut self.p, screen, env(), |ui| match content {
                Content::Menu { entries, armed } => menu::draw(ui, reveal, size, entries, *armed),
                Content::Panel(kind) => panel::draw(ui, reveal, size, *kind, model),
            })?;
            moving |= p.surface.moving;
        }
        self.closing.retain(|p| !p.reveal.closed());
        if self.settings.as_ref().is_some_and(|(_, v)| v.reveal.closed()) {
            self.settings = None;
        }

        if swapped {
            std::mem::swap(&mut self.p.backdrop, &mut self.live_picture);
        }
        if moving {
            self.trim_at = Some(now + Duration::from_secs(5));
        }
        Ok(moving)
    }

    // ------------------------------------------------------------------------------------------------------ configuration

    fn find_monitor(&mut self) {
        unsafe {
            self.monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(self.monitor, &mut i);
            self.screen = i.rcMonitor;
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(self.monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            self.scale = x as f32 / 96.0;
        }
    }

    fn screen_size(&self) -> (i32, i32) {
        (self.screen.right - self.screen.left, self.screen.bottom - self.screen.top)
    }

    /// Brings every surface and service in line with the configuration. Safe to call at any time.
    fn configure(&mut self, wallpaper: bool) -> Result<()> {
        self.theme = Theme::resolve(&self.cfg, &self.sys);
        self.lang = Lang::pick(&self.cfg.language, &look::language());
        let (sw, sh) = self.screen_size();
        let k = self.scale;
        let to_px = |v: f32| (v * k).round() as i32;

        if wallpaper {
            let size = Backdrop::resolution((sw as u32, sh as u32));
            self.loader.load(vec![wallpaper::job(self.screen, size)]);
        } else if let Some(b) = &self.p.backdrop {
            b.blur(&self.p.gfx, self.theme.dock.frost, Rect::new(0.0, 0.0, 1.0, 1.0))?;
        }

        match (self.cfg.bar.hide_taskbar && (self.cfg.bar.enabled || self.cfg.dock.enabled), self.taskbar_state) {
            (true, None) => {
                let state = taskbar::hide();
                taskbar::start_guard(state);
                self.taskbar_state = Some(state);
            }
            (false, Some(state)) => {
                taskbar::show(state);
                self.taskbar_state = None;
            }
            _ => {}
        }

        // Menu bar
        if self.cfg.bar.enabled {
            let t = &self.theme;
            let below = if t.bar_shape == BarShape::Clear { 10.0 } else { 24.0 };
            let at = [self.screen.left, self.screen.top, sw, to_px(t.bar_height + t.bar_margin + below)];
            if self.bar.is_none() {
                self.bar = Some(Surface::new(&self.p.gfx, &self.comp, S::MenuBar.get(self.lang), Level::Fixture, at, k)?);
            }
            let s = self.bar.as_mut().unwrap();
            s.scale = k;
            s.place(at)?;
            s.clip(Rect::new(
                0.0,
                0.0,
                sw as f32 / k,
                t.bar_height + t.bar_margin + if t.bar_shape == BarShape::Clear { 0.0 } else { 14.0 },
            ));
            let strip = self.bar_strip.get_or_insert_with(|| taskbar::Strip::new(s.hwnd, true));
            strip.reserve(self.screen, to_px(t.bar_height + t.bar_margin));
        } else {
            self.bar_strip = None;
            self.bar = None;
        }

        // Dock
        if self.cfg.dock.enabled {
            if self.dock.is_none() {
                let at = [self.screen.left, self.screen.bottom - 1, 1, 1];
                self.dock = Some(Surface::new(&self.p.gfx, &self.comp, S::Dock.get(self.lang), Level::Fixture, at, k)?);
            }
            self.place_dock()?;
            let t = &self.theme;
            if self.cfg.dock.visibility == Visibility::Always {
                let strip = self.dock_strip.get_or_insert_with(|| taskbar::Strip::new(self.dock.as_ref().unwrap().hwnd, false));
                strip.reserve(self.screen, to_px(t.icon_size + 2.0 * t.dock_pad + 2.0 * t.dock_margin));
            } else {
                self.dock_strip = None;
            }
            self.dock_view.shown.target = (self.cfg.dock.visibility != Visibility::AutoHide) as u8 as f32;
        } else {
            self.dock_strip = None;
            self.dock = None;
        }

        // Notification icons
        let wanted = self.cfg.bar.enabled
            && [&self.cfg.bar.left, &self.cfg.bar.center, &self.cfg.bar.right].iter().any(|m| m.contains(&Module::Tray));
        if wanted != self.tray.is_some() {
            self.tray = if wanted { Tray::new(self.ctl, WM_TRAY).ok() } else { None };
            self.echo = self.tray.is_some();
        }

        // Live refraction, unless Windows is trying to save the battery.
        let live = self.cfg.glass.mode == GlassMode::Live && !self.saver && self.theme.dock.tint.a < 1.0;
        if live && self.live.is_none() {
            let b = Backdrop::blank(&self.p.gfx, sw as u32, sh as u32, self.p.backdrop.as_ref())?;
            match Live::start(&self.p.gfx, self.monitor, &b.sharp.tex, self.ctl) {
                Ok(l) => {
                    self.live = Some(l);
                    // Shown once the first picture has arrived.
                    self.live_picture = None;
                    self.live_waiting = Some(b);
                }
                Err(e) => crate::log(&format!("live glass unavailable, using hybrid: {e}")),
            }
        } else if !live {
            self.live = None;
            self.live_picture = None;
            self.live_waiting = None;
        }
        let on = self.live.is_some();
        for s in self.surfaces() {
            s.exclude_from_capture(on);
            s.dirty = true;
        }
        self.show_fixtures();
        self.covered();
        Ok(())
    }

    fn place_dock(&mut self) -> Result<()> {
        let k = self.scale;
        let screen = self.screen;
        let Some(s) = self.dock.as_mut() else { return Ok(()) };
        s.scale = k;
        let screen_w = (screen.right - screen.left) as f32 / k;
        let (w, h) = self.dock_view.size(&self.theme, self.model.dock.len().max(1), screen_w);
        let (w, h) = ((w * k).round() as i32, (h * k).round() as i32);
        s.place([screen.left + (screen.right - screen.left - w) / 2, screen.bottom - h, w, h])
    }

    fn surfaces(&mut self) -> impl Iterator<Item = &mut Surface> {
        self.bar
            .iter_mut()
            .chain(&mut self.dock)
            .chain(self.settings.iter_mut().map(|s| &mut s.0))
            .chain(self.popup.iter_mut().chain(&mut self.closing).map(|p| &mut p.surface))
    }

    fn show_fixtures(&mut self) {
        let hide = self.fullscreen;
        for s in self.bar.iter_mut().chain(&mut self.dock) {
            match (hide, s.shown()) {
                (true, true) => s.hide(),
                (false, false) => {
                    s.dirty = true;
                    s.show(false);
                }
                _ => {}
            }
        }
    }

    fn reload_config(&mut self) {
        let Ok(src) = std::fs::read_to_string(config_dir().join("config.toml")) else { return };
        if src == self.cfg_src || self.save_at.is_some() {
            return;
        }
        match Config::parse(&src) {
            Ok(c) => {
                self.cfg_src = src;
                self.model.config_error = None;
                self.apply(c);
            }
            Err(e) => self.model.config_error = Some(e),
        }
        self.redraw_settings();
    }

    fn apply(&mut self, c: Config) {
        let old = std::mem::replace(&mut self.cfg, c);
        if old.font != self.cfg.font {
            self.new_atlas();
        }
        if old.dock.pinned != self.cfg.dock.pinned {
            self.load_pins();
        }
        self.clock_at = Instant::now();
        self.refresh();
        if let Err(e) = self.configure(false) {
            crate::log(&format!("applying the configuration: {e}"));
        }
    }

    fn new_atlas(&mut self) {
        if let Ok(a) = crate::gfx::atlas::Atlas::new(&self.p.gfx, &self.cfg.font, self.text_scale) {
            self.p.atlas = a;
        }
    }

    /// Changes one setting, in memory now and on disk shortly after.
    fn set(&mut self, path: &str, v: Setting) {
        let v = match v {
            Setting::Text(s) => toml_edit::Value::from(s),
            // Two decimals are plenty, and keep the file readable.
            Setting::Number(n) => ((n as f64 * 100.0).round() / 100.0).into(),
            Setting::Flag(b) => b.into(),
        };
        self.edit(|src| config::edit(src, path, Some(v.clone())));
    }

    fn edit(&mut self, f: impl Fn(&str) -> std::result::Result<String, String>) {
        // A file that cannot be read is the user's to fix: never overwrite it.
        if self.model.config_error.is_some() {
            return;
        }
        match f(&self.cfg_src).and_then(|src| Ok((Config::parse(&src)?, src))) {
            Ok((c, src)) => {
                self.cfg_src = src;
                self.save_at = Some(Instant::now() + Duration::from_millis(350));
                self.apply(c);
            }
            Err(e) => crate::log(&format!("changing a setting: {e}")),
        }
    }

    // ---------------------------------------------------------------------------------------------------- windows and apps

    fn load_pins(&mut self) {
        let list = if self.cfg.dock.pinned.is_empty() { apps::import_pins() } else { self.cfg.dock.pinned.clone() };
        self.pins.clear();
        for pin in list.iter().filter_map(|e| apps::resolve(e)) {
            if self.pins.iter().any(|p| p.key == pin.key) {
                continue;
            }
            if let Some(n) = &pin.name {
                self.windows.set_name(&pin.key, n.clone());
            }
            self.pins.push(pin);
        }
    }

    fn save_pins(&mut self) {
        let list: toml_edit::Array = self.pins.iter().map(|p| p.target.as_str()).collect();
        self.cfg.dock.pinned = self.pins.iter().map(|p| p.target.clone()).collect();
        self.edit(|src| config::edit(src, "dock.pinned", Some(list.clone().into())));
    }

    /// Reads the list of windows again and derives the dock and the menu bar from it.
    fn refresh(&mut self) {
        self.wins = self.windows.list();
        let fg = unsafe { GetForegroundWindow() }.0 as isize;
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(HWND(fg as _), Some(&mut pid)) };
        let ours = pid == std::process::id();
        if !ours {
            if self.front != fg {
                self.follow(fg);
            }
            self.front = fg;
        }
        let front = self.wins.iter().find(|w| w.hwnd == self.front).map(|w| w.key.clone());

        let running = |k: &str| self.wins.iter().any(|w| w.key == k);
        self.extras.retain(|k| running(k) && !self.pins.iter().any(|p| p.key == *k));
        let mut jobs = Vec::new();
        for w in &self.wins {
            if !self.pins.iter().any(|p| p.key == w.key) && !self.extras.contains(&w.key) {
                self.extras.push(w.key.clone());
            }
        }
        let mut items = Vec::with_capacity(self.pins.len() + self.extras.len() + 1);
        let pins = self.pins.iter().map(|p| (&p.key, p.target.as_str(), true));
        for (key, target, pinned) in pins.chain(self.extras.iter().map(|k| (k, k.as_str(), false))) {
            let icon = *self.icons.entry(key.clone()).or_insert_with(|| {
                jobs.push(Job::Icon { key: key.clone(), target: target.to_owned() });
                None
            });
            items.push(DockItem {
                name: self.windows.name(key),
                icon,
                kind: ItemKind::App,
                pinned,
                running: running(key),
                active: front.as_deref() == Some(key),
                key: key.clone(),
            });
        }
        if self.cfg.dock.trash {
            items.push(DockItem {
                key: "trash".into(),
                name: S::Trash.get(self.lang).into(),
                icon: None,
                kind: ItemKind::Trash,
                pinned: true,
                running: self.model.dock.last().is_some_and(|i| i.kind == ItemKind::Trash && i.running),
                active: false,
            });
        }
        self.loader.load(jobs);
        self.model.dock = items;
        self.sync_dock();

        let app = front.as_ref().map_or_else(|| S::Desktop.get(self.lang).to_owned(), |k| self.windows.name(k));
        let input = look::input_language(self.front);
        let b = &mut self.model.bar;
        if (&b.app, b.has_window, &b.input) != (&app, front.is_some(), &input) {
            (b.app, b.has_window, b.input) = (app, front.is_some(), input);
            self.redraw_bar();
        }
        self.covered();
    }

    fn sync_dock(&mut self) {
        self.dock_view.sync(&self.model.dock, false);
        if let Err(e) = self.place_dock() {
            crate::log(&format!("resizing the dock: {e}"));
        }
        self.redraw_dock();
    }

    /// Watches the window in front move and resize. Only that one: a global hook would wake us for every window on the system.
    fn follow(&mut self, hwnd: isize) {
        unsafe {
            if !self.location_hook.is_invalid() {
                let _ = UnhookWinEvent(self.location_hook);
            }
            let mut pid = 0;
            let thread = GetWindowThreadProcessId(HWND(hwnd as _), Some(&mut pid));
            self.location_hook = if thread != 0 {
                hook(EVENT_OBJECT_LOCATIONCHANGE..=EVENT_OBJECT_LOCATIONCHANGE, pid, thread)
            } else {
                HWINEVENTHOOK::default()
            };
        }
    }

    /// Decides, for each surface, whether the glass shows the refracted wallpaper or lets the system blur a window.
    fn covered(&mut self) {
        let live = self.live_picture.is_some();
        // Windows stops blurring to save the battery, and never does without a graphics card. Glass that keeps showing the
        // blurred wallpaper beats a grey hole.
        let blur = !self.saver && !self.p.gfx.software;
        let mut rects: Vec<RECT> = Vec::new();
        if !live && blur {
            for w in &self.wins {
                let h = HWND(w.hwnd as _);
                let mut r = RECT::default();
                unsafe {
                    if IsIconic(h).as_bool() {
                        continue;
                    }
                    let size = size_of::<RECT>() as u32;
                    if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, (&mut r as *mut RECT).cast(), size).is_err() {
                        let _ = GetWindowRect(h, &mut r);
                    }
                }
                rects.push(r);
            }
        }
        let settings = self.settings.as_ref().map(|(s, _)| (s.hwnd, shrink(s.screen_rect(), MARGIN * self.scale)));
        let glass = self.dock_view.glass;
        let dock = self.dock.as_ref().map(|s| s.hwnd);
        let scale = self.scale;
        for s in self.surfaces() {
            let mut r = shrink(s.screen_rect(), MARGIN * scale * 0.9);
            if Some(s.hwnd) == dock {
                // The surface is much larger than the dock it holds.
                let g = glass.scale(scale);
                (r.left, r.top) = (s.pos.0 + g.x as i32, s.pos.1 + g.y as i32);
                (r.right, r.bottom) = (r.left + g.w as i32, r.top + g.h as i32);
            }
            let hidden = rects.iter().any(|w| overlap(w, &r)) || blur && settings.is_some_and(|(h, w)| h != s.hwnd && overlap(&w, &r));
            let target = if hidden { 0.0 } else { 1.0 };
            if s.picture.target != target {
                s.picture.target = target;
                if !s.shown() {
                    s.picture.jump(target);
                }
                s.dirty = true;
            }
        }
        let regions = self.live.is_some().then(|| {
            let o = (self.screen.left, self.screen.top);
            self.surfaces()
                .map(|s| s.screen_rect())
                .map(|r| RECT { left: r.left - o.0, top: r.top - o.1, right: r.right - o.0, bottom: r.bottom - o.1 })
                .collect::<Vec<_>>()
        });
        if let (Some(l), Some(r)) = (&self.live, regions) {
            l.watch(r);
        }
    }

    fn activate(&mut self, key: &str) {
        let mine: Vec<isize> = self.wins.iter().filter(|w| w.key == key).map(|w| w.hwnd).collect();
        match mine.iter().position(|h| *h == self.front) {
            // Already in front: tuck it away, or bring up the next of its windows.
            Some(_) if mine.len() == 1 => apps::minimize(mine[0]),
            Some(_) => apps::focus(*mine.last().unwrap()),
            None => match mine.first() {
                Some(h) => apps::focus(*h),
                None => self.launch(key),
            },
        }
    }

    fn launch(&mut self, key: &str) {
        let target = self.pins.iter().find(|p| p.key == key).map_or(key, |p| &p.target);
        apps::open(target);
        self.dock_view.launched(key);
        self.redraw_dock();
    }

    fn check_trash(&mut self) {
        let full = apps::trash_full();
        if let Some(i) = self.model.dock.last_mut().filter(|i| i.kind == ItemKind::Trash && i.running != full) {
            i.running = full;
            self.sync_dock();
        }
    }

    // ------------------------------------------------------------------------------------------------------------- figures

    fn panel(&self) -> Option<PanelKind> {
        match &self.popup {
            Some(Popup { content: Content::Panel(k), .. }) => Some(*k),
            _ => None,
        }
    }

    fn samples(&self) -> bool {
        let shown = |m| [&self.cfg.bar.left, &self.cfg.bar.center, &self.cfg.bar.right].iter().any(|l| l.contains(&m));
        let detail = matches!(self.panel(), Some(PanelKind::Cpu | PanelKind::Memory));
        detail || (self.bar.is_some() && !self.fullscreen && (shown(Module::Cpu) || shown(Module::Memory)))
    }

    fn sample(&mut self) {
        let detail = matches!(self.panel(), Some(PanelKind::Cpu | PanelKind::Memory));
        let every = if detail { 1.0 } else { self.cfg.monitor.interval };
        self.sample_at = Instant::now() + Duration::from_secs_f32(every);
        if !self.samples() {
            return;
        }
        let cores = self.sampler.cores();
        let load = cores.iter().sum::<f32>() / cores.len().max(1) as f32;
        let (used, total) = stats::memory();
        let s = &mut self.model.stats;
        s.cpu.push(load);
        s.cores = cores;
        s.mem.push(used as f32 / total as f32);
        (s.mem_used, s.mem_total) = (used, total);
        if detail {
            self.sample_processes();
            if let Some(p) = &mut self.popup {
                p.surface.dirty = true;
            }
        }
        self.redraw_bar();
    }

    fn sample_processes(&mut self) {
        let mut rows = self.sampler.processes();
        let mut jobs = Vec::new();
        let mut pick = |me: &mut Self, rows: &[stats::Row]| -> Vec<Process> {
            rows.iter()
                .take(panel::TOP)
                .map(|r| {
                    let key = me
                        .process_keys
                        .entry(r.name.clone())
                        .or_insert_with(|| apps::exe_of(r.pid).map(|p| apps::key_of(&p)).unwrap_or_default());
                    let icon = if key.is_empty() {
                        None
                    } else {
                        *me.icons.entry(key.clone()).or_insert_with(|| {
                            jobs.push(Job::Icon { key: key.clone(), target: key.clone() });
                            None
                        })
                    };
                    Process { name: r.name.clone(), icon, cpu: r.cpu, memory: r.memory }
                })
                .collect()
        };
        rows.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.memory.cmp(&a.memory)));
        let by_cpu = pick(self, &rows);
        rows.sort_by_key(|r| std::cmp::Reverse(r.memory));
        let by_memory = pick(self, &rows);
        (self.model.stats.by_cpu, self.model.stats.by_memory) = (by_cpu, by_memory);
        self.loader.load(jobs);
    }

    /// Lets go of everything that only an open panel needs.
    fn forget_processes(&mut self) {
        self.sampler.rest();
        self.model.stats.by_cpu.clear();
        self.model.stats.by_memory.clear();
        self.process_keys.clear();
        let dock = &self.model.dock;
        let icons = &mut self.p.icons;
        self.icons.retain(|k, id| {
            let keep = dock.iter().any(|i| i.key == *k);
            if let (false, Some(id)) = (keep, *id) {
                icons.remove(id);
            }
            keep
        });
    }

    fn read_power(&mut self) {
        let p = net::power();
        if p.battery != self.model.bar.battery {
            self.model.bar.battery = p.battery;
            self.redraw_bar();
        }
        if p.saver != self.saver {
            self.saver = p.saver;
            if self.bar.is_some() || self.dock.is_some() {
                let _ = self.configure(false);
            }
        }
    }

    fn read_tray(&mut self) {
        let Some(tray) = &self.tray else { return };
        let list: Vec<(String, Vec<u8>)> =
            tray.with_icons(|i| i.iter().filter(|i| i.visible()).map(|i| (i.tip.clone(), i.pixels.clone().unwrap())).collect());
        for id in self.tray_icons.drain(..) {
            self.p.icons.remove(id);
        }
        self.model.bar.tray.clear();
        for (tip, px) in list {
            let icon = self.p.icons.insert(&self.p.gfx, &px).ok();
            self.tray_icons.extend(icon);
            self.model.bar.tray.push(TrayIcon { icon, tip });
        }
    }

    // ------------------------------------------------------------------------------------------------------------- popups

    fn open(&mut self, source: Action, content: Content, anchor: Anchor) -> Result<()> {
        self.close_popup(false);
        let k = self.scale;
        let size = match &content {
            Content::Menu { entries, .. } => {
                let mut d = crate::gfx::Draw::new(&self.p.gfx, &mut self.p.atlas, &self.p.icons, k);
                menu::size(&mut d, entries, self.lang)
            }
            Content::Panel(kind) => panel::size(*kind, &self.model),
        };
        let (sw, sh) = (self.screen_size().0 as f32 / k, self.screen_size().1 as f32 / k);
        // Position of the pane; the surface around it is larger by the shadow margin.
        let (w, h) = (size.0 - 2.0 * MARGIN, size.1 - 2.0 * MARGIN);
        let (x, y, reveal) = match anchor {
            Anchor::Below(r) => (r.x, self.theme.bar_height + self.theme.bar_margin + 6.0, Reveal::default()),
            Anchor::Above(cx, y) => (cx - w * 0.5, y - h - 10.0, Reveal::rising()),
        };
        let (x, y) = (x.clamp(8.0, (sw - w - 8.0).max(8.0)), y.clamp(8.0, (sh - h - 8.0).max(8.0)));
        let px = |v: f32| (v * k).round() as i32;
        let at = [self.screen.left + px(x - MARGIN), self.screen.top + px(y - MARGIN), px(size.0), px(size.1)];
        let title = match &content {
            Content::Menu { .. } => "Menu",
            Content::Panel(PanelKind::Cpu) => S::Processor.get(self.lang),
            Content::Panel(PanelKind::Memory) => S::Memory.get(self.lang),
            Content::Panel(PanelKind::Volume) => S::Volume.get(self.lang),
            Content::Panel(PanelKind::Tray) => S::HiddenIcons.get(self.lang),
        };
        let surface = Surface::new(&self.p.gfx, &self.comp, title, Level::Popup, at, k)?;
        surface.exclude_from_capture(self.live.is_some());
        self.popup = Some(Popup { surface, content, reveal, source });
        self.covered();
        // First frame before showing the window: it must not flash empty.
        self.frame()?;
        if let Some(p) = &mut self.popup {
            p.surface.show(true);
        }
        self.redraw_bar();
        self.redraw_dock();
        Ok(())
    }

    /// `refocus`: give the keyboard back to the application the menu was opened from.
    fn close_popup(&mut self, refocus: bool) {
        let Some(mut p) = self.popup.take() else { return };
        p.reveal.close();
        p.surface.dirty = true;
        p.surface.input = Input::default();
        if refocus && self.front != 0 {
            let _ = unsafe { SetForegroundWindow(HWND(self.front as _)) };
        }
        let detail = matches!(p.content, Content::Panel(PanelKind::Cpu | PanelKind::Memory));
        self.closing.push(p);
        if detail {
            self.forget_processes();
            self.sample_at = self.sample_at.max(Instant::now() + Duration::from_secs(1));
        }
        self.trim_at = Some(Instant::now() + Duration::from_secs(2));
        if self.cfg.dock.visibility == Visibility::AutoHide {
            self.hide_at = Some(Instant::now() + Duration::from_millis(400));
        }
        self.redraw_bar();
        self.redraw_dock();
    }

    fn dock_menu(&mut self, key: &str) -> Vec<Entry> {
        let l = self.lang;
        if key == "trash" {
            let mut v = vec![Entry::new(S::OpenTrash.get(l), "", Action::OpenTrash)];
            if self.model.dock.last().is_some_and(|i| i.running) {
                v.push(Entry::new(S::EmptyTrash.get(l), "", Action::EmptyTrash).confirm());
            }
            return v;
        }
        let Some(item) = self.model.dock.iter().find(|i| i.key == key) else { return vec![] };
        let mut v: Vec<Entry> = self
            .wins
            .iter()
            .filter(|w| w.key == key)
            .take(12)
            .map(|w| Entry::new(apps::title(w.hwnd), "", Action::FocusWindow(w.hwnd)).checked(w.hwnd == self.front))
            .collect();
        let open = v.len();
        if open > 0 {
            v.push(Entry::rule());
        }
        v.push(Entry::new(if open > 0 { S::NewWindow } else { S::OpenTrash }.get(l), "", Action::Launch(key.into())));
        if !key.starts_with("shell:") {
            v.push(Entry::new(S::ShowInFolder.get(l), "", Action::ShowInFolder(key.into())));
        }
        v.push(Entry::rule());
        v.push(Entry::new(if item.pinned { S::Unpin } else { S::Pin }.get(l), "", Action::Pin(key.into(), !item.pinned)));
        if open > 0 {
            let s = if open > 1 { S::CloseAll } else { S::Close };
            v.push(Entry::new(s.get(l), "", Action::CloseApp(key.into())));
        }
        v
    }

    /// Place of the control that triggered `a`, in the coordinates of its surface.
    fn anchor(&self, a: &Action) -> Anchor {
        let find = |s: &Option<Surface>, f: &dyn Fn(&Node) -> bool| s.as_ref().and_then(|s| s.nodes.iter().find(|n| f(n)).map(|n| n.rect));
        if let Some(r) = find(&self.dock, &|n| n.alt.as_ref() == Some(a)) {
            let s = self.dock.as_ref().unwrap();
            let left = (s.pos.0 - self.screen.left) as f32 / self.scale;
            let top = (s.pos.1 - self.screen.top) as f32 / self.scale + self.dock_view.glass.y;
            return Anchor::Above(left + r.center().0, top);
        }
        Anchor::Below(find(&self.bar, &|n| n.action.as_ref() == Some(a)).unwrap_or(Rect::new(12.0, 0.0, 0.0, 0.0)))
    }

    fn open_settings(&mut self) -> Result<()> {
        if let Some((s, _)) = &self.settings {
            let _ = unsafe { SetForegroundWindow(s.hwnd) };
            return Ok(());
        }
        let k = self.scale;
        let (w, h) = settings::size();
        let (w, h) = ((w * k) as i32, (h * k) as i32);
        let (sw, sh) = self.screen_size();
        let at = [self.screen.left + (sw - w) / 2, self.screen.top + ((sh - h) as f32 * 0.42) as i32, w, h];
        let title = format!("oedess — {}", S::Settings.get(self.lang));
        let s = Surface::new(&self.p.gfx, &self.comp, &title, Level::Window, at, k)?;
        s.exclude_from_capture(self.live.is_some());
        self.settings = Some((s, SettingsView::default()));
        self.covered();
        self.frame()?;
        if let Some((s, _)) = &mut self.settings {
            s.show(true);
        }
        Ok(())
    }

    // ------------------------------------------------------------------------------------------------------------ actions

    fn act(&mut self, a: Action) -> Result<()> {
        match a {
            Action::Menu(_) | Action::Panel(_) | Action::DockMenu(_) => {
                if self.popup.as_ref().is_some_and(|p| p.source == a) {
                    self.close_popup(true);
                    return Ok(());
                }
                let anchor = self.anchor(&a);
                let content = match &a {
                    Action::Menu(k) => Content::Menu { entries: menu::entries(*k, self.lang), armed: None },
                    Action::DockMenu(key) => {
                        let entries = self.dock_menu(key);
                        if entries.is_empty() {
                            return Ok(());
                        }
                        Content::Menu { entries, armed: None }
                    }
                    Action::Panel(k) => {
                        match k {
                            PanelKind::Tray => self.read_tray(),
                            PanelKind::Memory if self.model.stats.modules.is_empty() => self.model.stats.modules = stats::modules(),
                            _ => {}
                        }
                        if matches!(k, PanelKind::Cpu | PanelKind::Memory) {
                            if self.model.stats.cores.is_empty() {
                                self.model.stats.cores = self.sampler.cores();
                            }
                            // Memory is known at once; processor shares need a second look, which comes quickly.
                            self.sample_processes();
                            self.sample_at = Instant::now() + Duration::from_millis(350);
                        }
                        Content::Panel(*k)
                    }
                    _ => unreachable!(),
                };
                return self.open(a, content, anchor);
            }
            // These keep the popup open.
            Action::Volume(v) => {
                if let Some(a) = &self.audio {
                    a.set(v);
                }
                return Ok(());
            }
            Action::ToggleMute => {
                if let Some(a) = &self.audio {
                    a.toggle_mute();
                }
                return Ok(());
            }
            Action::Set(path, v) => {
                self.set(path, v);
                return Ok(());
            }
            Action::ResetGlass => {
                self.edit(|src| {
                    ["glass.refraction", "glass.blur", "glass.tint", "glass.dispersion"]
                        .iter()
                        .try_fold(src.to_owned(), |s, k| config::edit(&s, k, None))
                });
                return Ok(());
            }
            Action::Tab(t) => {
                if let Some((s, v)) = &mut self.settings {
                    v.tab = t;
                    s.dirty = true;
                }
                return Ok(());
            }
            Action::Autostart(on) => {
                look::set_autostart(on);
                self.model.autostart = look::autostart();
                self.redraw_settings();
                return Ok(());
            }
            _ => {}
        }

        // Everything else ends the interaction with the popup.
        let refocus = matches!(a, Action::Keys(_) | Action::Window(_));
        self.close_popup(refocus);
        match a {
            Action::Activate(k) => self.activate(&k),
            Action::Launch(k) => self.launch(&k),
            Action::ShowInFolder(k) => {
                let _ = std::process::Command::new("explorer.exe").arg(format!("/select,{k}")).spawn();
            }
            Action::Pin(k, on) => {
                if on {
                    self.pins.extend(apps::resolve(&k));
                } else {
                    self.pins.retain(|p| p.key != k);
                }
                self.save_pins();
            }
            Action::CloseApp(k) => self.wins.iter().filter(|w| w.key == k).for_each(|w| apps::close(w.hwnd)),
            Action::FocusWindow(h) => apps::focus(h),
            Action::OpenTrash => apps::open("shell:RecycleBinFolder"),
            Action::EmptyTrash => {
                apps::empty_trash();
                self.clock_at = Instant::now() + Duration::from_secs(2);
            }
            Action::Keys(k) => commands::press(k),
            Action::Window(op) => commands::window(op, self.front),
            Action::System(op) => commands::system(op),
            Action::TrayClick(i, right) => {
                if let Some(t) = &self.tray {
                    t.click(i, right);
                }
            }
            Action::OpenConfig => {
                let path: PathBuf = config_dir().join("config.toml");
                let _ = std::process::Command::new("notepad.exe").arg(path).spawn();
            }
            Action::OpenSettings => self.open_settings()?,
            Action::CloseSettings => {
                if let Some((s, v)) = &mut self.settings {
                    v.reveal.close();
                    s.dirty = true;
                }
            }
            Action::Quit => self.quit = true,
            _ => {}
        }
        Ok(())
    }

    // ------------------------------------------------------------------------------------------------------------- events

    fn surface(&mut self, h: isize) -> Option<&mut Surface> {
        // Popups on their way out no longer listen.
        self.bar
            .iter_mut()
            .chain(&mut self.dock)
            .chain(self.settings.iter_mut().map(|s| &mut s.0))
            .chain(self.popup.iter_mut().map(|p| &mut p.surface))
            .find(|s| s.hwnd.0 as isize == h)
    }

    fn is_dock(&self, h: isize) -> bool {
        self.dock.as_ref().is_some_and(|s| s.hwnd.0 as isize == h)
    }

    fn event(&mut self, e: Event) -> Result<()> {
        match e {
            Event::Move(h, x, y) => self.pointer_moved(h, x, y)?,
            Event::Leave(h) => {
                if let Some(s) = self.surface(h) {
                    s.input.pointer = None;
                    s.dirty = true;
                }
                if self.is_dock(h) && self.cfg.dock.visibility == Visibility::AutoHide {
                    self.hide_at = Some(Instant::now() + Duration::from_millis(400));
                }
            }
            Event::Down(h, right) => self.pointer_down(h, right),
            Event::Up(h, right) => self.pointer_up(h, right)?,
            Event::Wheel(h, d) => {
                let over = self.surface(h).and_then(|s| {
                    let (x, y) = s.input.pointer?;
                    s.nodes.iter().find(|n| n.rect.contains(x, y)).map(|n| n.action.clone())
                });
                let volume = Some(Some(Action::Panel(PanelKind::Volume)));
                if (over == volume || self.panel() == Some(PanelKind::Volume))
                    && let Some(s) = self.model.bar.sound
                {
                    self.act(Action::Volume(s.level + d * 0.02))?;
                }
            }
            Event::Key(h, vk) => self.key(h, vk)?,
            Event::Blur(h) => {
                if self.popup.as_ref().is_some_and(|p| p.surface.hwnd.0 as isize == h) {
                    self.close_popup(false);
                } else if let Some(s) = self.surface(h) {
                    (s.input.focus, s.input.keyboard) = (None, false);
                    s.dirty = true;
                }
            }
            Event::Access(h, r) => self.assist(h, r)?,
            Event::Dpi => push(Event::Message(WM_DISPLAYCHANGE, 0, 0)),
            Event::Message(m, wp, lp) => self.message(m, wp, lp)?,
        }
        Ok(())
    }

    fn pointer_moved(&mut self, h: isize, x: i32, y: i32) -> Result<()> {
        if let Gesture::Move { from, origin } = self.gesture {
            let mut p = POINT::default();
            let _ = unsafe { GetCursorPos(&mut p) };
            if let Some((s, _)) = &mut self.settings {
                let (w, hh) = s.px;
                // Repainted at every step: the glass bends what it passes over.
                s.place([origin.0 + p.x - from.x, origin.1 + p.y - from.y, w as i32, hh as i32])?;
            }
            self.covered();
            return Ok(());
        }
        let Some(s) = self.surface(h) else { return Ok(()) };
        let at = (x as f32 / s.scale, y as f32 / s.scale);
        s.input.pointer = Some(at);
        s.input.keyboard = false;
        s.dirty = true;
        let hovered = s.nodes.iter().find(|n| n.rect.contains(at.0, at.1)).and_then(|n| n.action.clone());

        if self.is_dock(h) {
            self.hide_at = None;
            self.dock_view.shown.target = 1.0;
        }
        match self.gesture {
            Gesture::Slide { surface, id } if surface == h => self.slide(h, id, at.0)?,
            Gesture::Click { surface, right: false, at: from, id } if surface == h && self.is_dock(h) => {
                if let Some(d) = &mut self.dock_view.drag {
                    d.x = at.0;
                } else if (at.0 - from.0).hypot(at.1 - from.1) > 6.0 {
                    let node = self.dock.as_ref().and_then(|s| s.nodes.iter().find(|n| n.id == id));
                    if let Some(Node { action: Some(Action::Activate(key)), rect, .. }) = node {
                        self.dock_view.drag = Some(Drag { key: key.clone(), x: at.0, grab: rect.center().0 - from.0 });
                    }
                }
            }
            // With one menu open, sliding along the bar opens its neighbours.
            Gesture::None if matches!(&self.popup, Some(Popup { source: Action::Menu(_), .. })) => {
                if let Some(a @ Action::Menu(_)) = hovered
                    && self.popup.as_ref().is_some_and(|p| p.source != a)
                {
                    self.act(a)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn pointer_down(&mut self, h: isize, right: bool) {
        let popup = self.popup.as_ref().is_some_and(|p| p.surface.hwnd.0 as isize == h);
        let Some(s) = self.surface(h) else { return };
        let Some(at) = s.input.pointer else { return };
        s.dirty = true;
        let hit = s.nodes.iter().find(|n| (n.action.is_some() || n.range.is_some()) && n.rect.contains(at.0, at.1)).cloned();
        let size = s.size();
        let origin = s.pos;
        match hit {
            Some(n) => {
                s.input.pressed = Some(n.id);
                s.input.focus = Some(n.id);
                if n.range.is_some() && !right {
                    self.gesture = Gesture::Slide { surface: h, id: n.id };
                    let _ = self.slide(h, n.id, at.0);
                } else {
                    self.gesture = Gesture::Click { surface: h, id: n.id, right, at };
                }
            }
            None if popup => {
                // The transparent margin around a menu looks like the desktop: treat it as such.
                if !Rect::new(0.0, 0.0, size.0, size.1).inset(MARGIN).contains(at.0, at.1) {
                    self.close_popup(true);
                }
            }
            None if self.settings.as_ref().is_some_and(|(s, _)| s.hwnd.0 as isize == h) => {
                if at.1 < MARGIN + settings::GRIP {
                    let mut from = POINT::default();
                    let _ = unsafe { GetCursorPos(&mut from) };
                    self.gesture = Gesture::Move { from, origin };
                }
            }
            None => self.close_popup(false),
        }
    }

    fn pointer_up(&mut self, h: isize, right: bool) -> Result<()> {
        let gesture = std::mem::replace(&mut self.gesture, Gesture::None);
        let drag = self.dock_view.drag.is_some().then(|| self.dock_view.order_after_drop()).flatten();
        let dragged = self.dock_view.drag.take();
        let Some(s) = self.surface(h) else { return Ok(()) };
        s.input.pressed = None;
        s.dirty = true;
        let at = s.input.pointer.unwrap_or_default();
        if let (Some(order), Some(d)) = (drag, dragged) {
            self.drop_icon(&d.key, order, at.1);
            return Ok(());
        }
        if let Gesture::Click { surface, id, right: r, .. } = gesture
            && (surface, r) == (h, right)
            && let Some(n) = s.nodes.iter().find(|n| n.id == id && n.rect.contains(at.0, at.1)).cloned()
        {
            self.trigger(h, &n, right)?;
        }
        Ok(())
    }

    /// Clicks a control, whether with the mouse, the keyboard or a screen reader.
    fn trigger(&mut self, h: isize, n: &Node, alternate: bool) -> Result<()> {
        let Some(a) = (if alternate { n.alt.clone() } else { n.action.clone() }) else { return Ok(()) };
        // Entries that destroy something ask twice.
        if let Some(p) = self.popup.as_mut().filter(|p| p.surface.hwnd.0 as isize == h)
            && let Content::Menu { entries, armed } = &mut p.content
        {
            let i = entries.iter().position(|e| e.action.as_ref() == Some(&a));
            if i.is_some_and(|i| entries[i].confirm) && *armed != i {
                *armed = i;
                p.surface.dirty = true;
                return Ok(());
            }
        }
        self.act(a)
    }

    fn drop_icon(&mut self, key: &str, order: Vec<String>, y: f32) {
        let pinned = self.pins.iter().any(|p| p.key == key);
        if pinned && y < self.dock_view.glass.y - 60.0 {
            // Pulled out of the dock.
            self.pins.retain(|p| p.key != key);
        } else {
            let last_pin = order.iter().rposition(|k| k != key && self.pins.iter().any(|p| p.key == *k));
            let at = order.iter().position(|k| k == key);
            if !pinned && at < last_pin {
                // Dropped among the pinned ones: it wants to stay.
                self.pins.extend(apps::resolve(key));
            }
            self.pins.sort_by_key(|p| order.iter().position(|k| *k == p.key));
            self.extras.sort_by_key(|e| order.iter().position(|k| k == e));
        }
        self.save_pins();
    }

    fn slide(&mut self, h: isize, id: Id, x: f32) -> Result<()> {
        let Some(n) = self.surface(h).and_then(|s| s.nodes.iter().find(|n| n.id == id)) else { return Ok(()) };
        let Some((r, on)) = n.range else { return Ok(()) };
        // The node is 4 px larger than the track on each side, and the knob has a radius.
        let (left, width) = (n.rect.x + 13.0, n.rect.w - 26.0);
        self.act(on(r.min + ((x - left) / width).clamp(0.0, 1.0) * (r.max - r.min)))
    }

    fn key(&mut self, h: isize, vk: u16) -> Result<()> {
        let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        let Some(s) = self.surface(h) else { return Ok(()) };
        let usable: Vec<Node> = s.nodes.iter().filter(|n| n.action.is_some() || n.range.is_some()).cloned().collect();
        let at = s.input.focus.and_then(|f| usable.iter().position(|n| n.id == f));
        let mut go = |step: isize| {
            if !usable.is_empty() {
                let n = usable.len() as isize;
                let i = at.map_or(if step > 0 { 0 } else { n - 1 }, |i| (i as isize + step).rem_euclid(n));
                s.input.focus = Some(usable[i as usize].id);
            }
            s.input.keyboard = true;
            s.dirty = true;
        };
        match VIRTUAL_KEY(vk) {
            VK_TAB => go(if shift { -1 } else { 1 }),
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN => {
                let step = if matches!(VIRTUAL_KEY(vk), VK_RIGHT | VK_DOWN) { 1 } else { -1 };
                match at.and_then(|i| usable[i].range) {
                    Some((r, on)) if matches!(VIRTUAL_KEY(vk), VK_LEFT | VK_RIGHT) => {
                        s.input.keyboard = true;
                        let v = (r.value + step as f32 * (r.max - r.min) * 0.05).clamp(r.min, r.max);
                        self.act(on(v))?;
                    }
                    _ => go(step),
                }
            }
            VK_RETURN | VK_SPACE => {
                if let Some(i) = at {
                    self.trigger(h, &usable[i], false)?;
                    self.focus_first();
                }
            }
            VK_APPS | VK_F10 => {
                if let Some(i) = at {
                    self.trigger(h, &usable[i], true)?;
                    self.focus_first();
                }
            }
            VK_ESCAPE => {
                if self.popup.is_some() {
                    self.close_popup(true);
                } else if self.settings.as_ref().is_some_and(|(s, _)| s.hwnd.0 as isize == h) {
                    self.act(Action::CloseSettings)?;
                } else {
                    apps::focus(self.front);
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// A menu opened from the keyboard starts with its first entry selected.
    fn focus_first(&mut self) {
        if let Some(p) = &mut self.popup {
            p.surface.input.keyboard = true;
            p.surface.input.focus = p.surface.nodes.iter().find(|n| n.action.is_some() || n.range.is_some()).map(|n| n.id);
            p.surface.dirty = true;
        }
    }

    fn assist(&mut self, h: isize, r: Request) -> Result<()> {
        let (Request::Click(id) | Request::Menu(id) | Request::Focus(id) | Request::Set(id, _) | Request::Step(id, _)) = r;
        let Some(s) = self.surface(h) else { return Ok(()) };
        let Some(n) = s.nodes.iter().find(|n| n.id == id).cloned() else { return Ok(()) };
        match (r, n.range) {
            (Request::Click(_), _) => self.trigger(h, &n, false)?,
            (Request::Menu(_), _) => self.trigger(h, &n, true)?,
            (Request::Focus(_), _) => {
                (s.input.focus, s.input.keyboard, s.dirty) = (Some(id), true, true);
            }
            (Request::Set(_, v), Some((r, on))) => self.act(on(v.clamp(r.min, r.max)))?,
            (Request::Step(_, d), Some((r, on))) => self.act(on((r.value + d * (r.max - r.min) * 0.05).clamp(r.min, r.max)))?,
            _ => {}
        }
        Ok(())
    }

    fn focus_fixture(&mut self, dock: bool) {
        let s = if dock { &mut self.dock } else { &mut self.bar };
        let Some(s) = s else { return };
        s.input.keyboard = true;
        s.input.focus = s.nodes.iter().find(|n| n.action.is_some()).map(|n| n.id);
        s.dirty = true;
        let _ = unsafe { SetForegroundWindow(s.hwnd) };
        if dock {
            self.dock_view.shown.target = 1.0;
        }
    }

    fn message(&mut self, m: u32, wp: usize, lp: isize) -> Result<()> {
        thread_local! {
            static SHELL: u32 = unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) };
            static TASKBAR: u32 = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        }
        let soon = |t: &mut Option<Instant>, ms| {
            t.get_or_insert(Instant::now() + Duration::from_millis(ms));
        };
        match m {
            WM_CLOSE => self.quit = true,
            WM_LOADED => {
                while let Ok(d) = self.loader.rx.try_recv() {
                    match d {
                        Done::Icon { key, px } => {
                            let id = self.p.icons.insert(&self.p.gfx, &px)?;
                            for i in self.model.dock.iter_mut().filter(|i| i.key == key) {
                                i.icon = Some(id);
                            }
                            let names = &self.process_keys;
                            let st = &mut self.model.stats;
                            for p in st.by_cpu.iter_mut().chain(&mut st.by_memory).filter(|p| names.get(&p.name) == Some(&key)) {
                                p.icon = Some(id);
                            }
                            if let Some(Some(old)) = self.icons.insert(key, Some(id)) {
                                self.p.icons.remove(old);
                            }
                        }
                        Done::Wallpaper(img) => {
                            self.p.backdrop = Some(Backdrop::from_image(&self.p.gfx, &img, self.theme.dock.frost)?);
                            self.surfaces().for_each(|s| s.dirty = true);
                        }
                    }
                }
                self.sync_dock();
                if let Some(p) = &mut self.popup {
                    p.surface.dirty = true;
                }
            }
            WM_LIVE => {
                if let Some(l) = &self.live {
                    l.handled();
                }
                if let Some(b) = self.live_waiting.take() {
                    self.live_picture = Some(b);
                    self.covered();
                }
                if let Some(b) = &self.live_picture {
                    let (sw, sh) = ((self.screen.right - self.screen.left) as f32, (self.screen.bottom - self.screen.top) as f32);
                    let (ox, oy) = (self.screen.left, self.screen.top);
                    for s in self
                        .bar
                        .iter()
                        .chain(&self.dock)
                        .chain(self.settings.iter().map(|s| &s.0))
                        .chain(self.popup.iter().map(|p| &p.surface))
                    {
                        let area =
                            Rect::new((s.pos.0 - ox) as f32 / sw, (s.pos.1 - oy) as f32 / sh, s.px.0 as f32 / sw, s.px.1 as f32 / sh);
                        b.blur(&self.p.gfx, self.theme.dock.frost, area)?;
                    }
                }
                self.surfaces().for_each(|s| s.dirty = true);
            }
            WM_AUDIO => {
                if let Some(a) = &mut self.audio {
                    if wp != 0 {
                        a.reconnect();
                    }
                    self.model.bar.sound = a.state();
                    self.redraw_bar();
                    if let Some(p) = &mut self.popup {
                        p.surface.dirty = true;
                    }
                }
            }
            WM_NETWORK => {
                self.model.bar.link = net::link();
                self.redraw_bar();
            }
            WM_TRAY => {
                if self.panel() == Some(PanelKind::Tray) {
                    let n = self.model.bar.tray.len();
                    self.read_tray();
                    if self.model.bar.tray.len() != n {
                        self.close_popup(false);
                    }
                    if let Some(p) = &mut self.popup {
                        p.surface.dirty = true;
                    }
                }
            }
            WM_WINEVENT => {
                match wp as u32 {
                    EVENT_OBJECT_SHOW => {
                        if self.taskbar_state.is_some() {
                            taskbar::rehide();
                        }
                        return Ok(());
                    }
                    EVENT_SYSTEM_FOREGROUND => {
                        if let Some(t) = &self.tray {
                            t.raise();
                        }
                        self.refresh_at = Some(Instant::now());
                    }
                    EVENT_OBJECT_LOCATIONCHANGE if lp != self.front => return Ok(()),
                    _ => {}
                }
                soon(&mut self.refresh_at, 60);
            }
            WM_HOTKEY => self.focus_fixture(wp == HOTKEY_DOCK),
            WM_POWERBROADCAST => self.read_power(),
            WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
                let wallpaper = m == WM_SETTINGCHANGE && wp as u32 == SPI_SETDESKWALLPAPER.0;
                let sys = look::system();
                let text = look::text_scale();
                if wallpaper || sys != self.sys || text != self.text_scale {
                    if text != self.text_scale {
                        self.text_scale = text;
                        self.new_atlas();
                    }
                    self.sys = sys;
                    self.configure(wallpaper)?;
                }
            }
            WM_DISPLAYCHANGE => {
                self.close_popup(false);
                self.find_monitor();
                self.live = None;
                (self.live_picture, self.live_waiting) = (None, None);
                self.configure(true)?;
            }
            taskbar::NOTIFY => match wp as u32 {
                ABN_FULLSCREENAPP => {
                    self.fullscreen = lp != 0;
                    self.show_fixtures();
                }
                ABN_POSCHANGED if self.taskbar_state.is_some() => taskbar::rehide(),
                _ => {}
            },
            _ if m == SHELL.with(|s| *s) => match wp as u32 & 0x7fff {
                // Created, destroyed, activated, title changed, replaced, language.
                1 | 2 | 4 | 6 | 8 | 13 => soon(&mut self.refresh_at, 40),
                _ => {}
            },
            _ if m == TASKBAR.with(|t| *t) => {
                if !std::mem::take(&mut self.echo) {
                    self.follow_explorer();
                    self.explorer_restarted()?;
                }
            }
            // A second copy was started: that is how one reaches the settings when the menu bar is off.
            crate::OPEN_SETTINGS => self.open_settings()?,
            _ => {}
        }
        Ok(())
    }

    fn redraw_bar(&mut self) {
        if let Some(s) = &mut self.bar {
            s.dirty = true;
        }
    }

    fn redraw_dock(&mut self) {
        if let Some(s) = &mut self.dock {
            s.dirty = true;
        }
    }

    fn redraw_settings(&mut self) {
        if let Some((s, _)) = &mut self.settings {
            s.dirty = true;
        }
    }

    /// Leaves the desktop as we found it.
    pub fn restore(&mut self) {
        if self.save_at.take().is_some() {
            let _ = std::fs::write(config_dir().join("config.toml"), &self.cfg_src);
        }
        self.tray = None;
        self.live = None;
        (self.bar_strip, self.dock_strip) = (None, None);
        if let Some(state) = self.taskbar_state.take() {
            taskbar::show(state);
        }
    }
}

enum Anchor {
    /// Hangs from the menu bar, aligned with this control.
    Below(Rect),
    /// Sits on the dock: centre and top edge.
    Above(f32, f32),
}

fn shrink(r: RECT, by: f32) -> RECT {
    let d = by as i32;
    RECT { left: r.left + d, top: r.top + d, right: r.right - d, bottom: r.bottom - d }
}
