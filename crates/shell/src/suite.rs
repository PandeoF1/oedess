//! The process of the terminal, of the files and of the music.
//!
//! One graphics device, one loop and one set of letters for all of their windows. It is meant to cost nothing while nothing
//! happens: no timer, no animation left running, and no frame for a window that cannot be seen, be it minimised or behind a
//! game that fills the screen.

mod files;
mod music;
mod servers;
mod terminal;

use std::cell::RefCell;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use oedess_core::config::{Config, GlassMode, Motion};
use oedess_core::field::{Field, Go};
use oedess_core::geom::Rect;
use oedess_core::style::{System, Theme};
use oedess_core::text::{Lang, S};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};

use crate::access::Request;
use crate::behind::{self, Behind, WM_BEHIND};
use crate::gfx::Backdrop;
use crate::model::{Action, Do};
use crate::paint::Painter;
use crate::sys::clipboard;
use crate::sys::pictures::{Done, Job, Loader};
use crate::sys::pty::Shell;
use crate::sys::suite::{self as door, Kind};
use crate::sys::{config_dir, look, wallpaper};
use crate::ui::{Role, id};
use crate::views::files::Place;
use crate::views::frame::{self, Choice, Frame, Pop, STRIP};
use crate::views::music::MusicView;
use crate::views::terminal::cell_px;
use crate::window::*;
use files::{Icons, Pane, Reading};
use terminal::Session;

/// A terminal has something to say, or has ended.
const WM_PTY: u32 = WM_APP + 30;
/// A folder has been read, or the places have.
const WM_READ: u32 = WM_APP + 31;
/// Spotify has said something.
const WM_MUSIC: u32 = WM_APP + 41;
/// A panel or a console has.
const WM_SERVERS: u32 = WM_APP + 43;

/// Between two frames that nobody asked for: text that scrolls by faster than one can read.
const LAZY: Duration = Duration::from_millis(16);
/// Between two frames that answer to a hand.
const QUICK: Duration = Duration::from_millis(6);

/// The glass bends what is far and blurred: a quarter of the picture is plenty.
const SHRINK: u32 = 2;
/// The windows behind are looked at no more often than this: a film has fewer pictures.
const BEHIND: Duration = Duration::from_millis(32);

struct Wall {
    monitor: isize,
    rect: RECT,
    picture: Option<Backdrop>,
}

enum Tabs {
    Terminal(Vec<Session>),
    Files(Vec<Pane>),
    Music(Box<music::Player>),
    Servers(Box<servers::Board>),
}

impl Tabs {
    fn len(&self) -> usize {
        match self {
            Self::Terminal(v) => v.len(),
            Self::Files(v) => v.len(),
            Self::Music(_) | Self::Servers(_) => 1,
        }
    }

    fn kind(&self) -> Kind {
        match self {
            Self::Terminal(_) => Kind::Terminal,
            Self::Files(_) => Kind::Files,
            Self::Music(_) => Kind::Music,
            Self::Servers(_) => Kind::Servers,
        }
    }
}

/// What a question is about.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Doubt {
    CloseTab(usize),
    CloseWindow,
    /// Several lines at once: a shell runs each of them.
    Paste,
    /// A server is stopped at once, whatever it was doing.
    Kill,
    /// Files of a server go, for good.
    Delete,
    /// They take the place of others.
    Over,
    /// Changes to a file are given up.
    Drop,
    /// The key of the panel is forgotten.
    Leave,
}

struct Win {
    s: Surface,
    tabs: Tabs,
    at: usize,
    front: bool,
    zoomed: bool,
    hidden: bool,
    pop: Option<Pop>,
    doubt: Option<Doubt>,
    /// What waits to be pasted.
    clip: String,
    last: Instant,
    /// The next frame is not worth drawing before that.
    not_before: Option<Instant>,
    /// Something was done by hand since the last frame.
    quick: bool,
    /// What the pointer is on.
    over: Option<u64>,
    /// Where the left button went down, and how many times in a row.
    down: Option<(f32, f32)>,
    clicks: (u32, Instant, (f32, f32)),
    /// The next character belongs to a shortcut that has been dealt with.
    swallow: bool,
    title: String,
    closing: bool,
    /// It may show what is behind.
    clear: bool,
    /// The windows behind, when the glass shows them itself. Else Windows blurs them, or the wallpaper stands in.
    behind: Option<Behind>,
    /// When to list them again, and when to take their pictures.
    look_at: Option<Instant>,
    take_at: Option<Instant>,
    taken: Instant,
}

impl Win {
    fn id(&self) -> isize {
        self.s.hwnd.0 as isize
    }

    /// Wants a frame in answer to a hand.
    fn touch(&mut self) {
        (self.s.dirty, self.quick, self.s.touched) = (true, true, None);
    }

    fn pointer(&self) -> (f32, f32) {
        self.s.input.pointer.unwrap_or((-1.0, -1.0))
    }

    /// Everything under the tabs.
    fn body(&self) -> Rect {
        let (w, h) = self.s.size();
        Rect::new(0.0, STRIP, w, (h - STRIP).max(0.0))
    }
}

pub struct Suite {
    p: Painter,
    comp: Composition,
    host: HWND,
    cfg: Config,
    sys: System,
    theme: Theme,
    /// That of the music, when it is there.
    music: Option<Theme>,
    /// How much the wallpapers are blurred.
    frost: f32,
    lang: Lang,
    still: bool,
    /// Font size of the terminals, and size of a character.
    size: f32,
    cell: (f32, f32),
    walls: Vec<Wall>,
    wins: Vec<Win>,
    loader: Loader,
    icons: Icons,
    rest_at: Option<Instant>,
    reload_at: Option<Instant>,
    /// When to look whether a game has the screen: another window has just come to the front.
    front_at: Option<Instant>,
    /// Terminals that write without a pause, and when to read them next.
    floods: Vec<(usize, Instant)>,
    game: bool,
    /// They pose for their pictures, until then at the latest: whoever asked for it may be gone.
    pose: Option<Instant>,
    /// The windows behind cannot be captured here.
    blind: bool,
    shells: Vec<Shell>,
    places: Vec<Place>,
    cut: Vec<String>,
    next_id: usize,
    tx: Sender<Reading>,
    rx: Receiver<Reading>,
    buf: Vec<u8>,
    eco: bool,
}

thread_local!(static SUITE: RefCell<Option<Suite>> = const { RefCell::new(None) });

/// Runs between two messages. Does nothing when called from within itself, which Windows is fond of.
fn turn() {
    SUITE.with(|s| {
        if let Ok(mut s) = s.try_borrow_mut()
            && let Some(s) = s.as_mut()
        {
            s.events();
            s.timers();
            s.paint();
        }
    });
}

thread_local! {
    static ANOTHER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static STACK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

unsafe extern "system" fn another(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    ANOTHER.set(true);
    STACK.set(true);
}

/// The windows on the desktop are no longer the same ones, or not in the same order.
unsafe extern "system" fn stacked(_: HWINEVENTHOOK, _: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object == 0 && child == 0 && unsafe { GetAncestor(h, GA_ROOT) } == h {
        STACK.set(true);
    }
}

/// Whether the window in front has a whole screen for itself, and is not there to show a film.
fn playing() -> bool {
    const FILMS: [&str; 14] = [
        "firefox",
        "chrome",
        "msedge",
        "brave",
        "opera",
        "vivaldi",
        "zen",
        "vlc",
        "mpv",
        "mpc-hc64",
        "mpc-be64",
        "potplayermini64",
        "applicationframehost",
        "explorer",
    ];
    let h = unsafe { GetForegroundWindow() };
    let mut r = RECT::default();
    if h.is_invalid() || unsafe { GetWindowRect(h, &mut r) }.is_err() {
        return false;
    }
    let s = monitor_info(unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) }).rcMonitor;
    if r.left > s.left || r.top > s.top || r.right < s.right || r.bottom < s.bottom {
        return false;
    }
    // A maximised window goes past the edges too, but keeps its title bar.
    let framed = unsafe { GetWindowLongPtrW(h, GWL_STYLE) } as u32 & WS_CAPTION.0 == WS_CAPTION.0;
    if framed && unsafe { IsZoomed(h) }.as_bool() {
        return false;
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    let exe = crate::sys::apps::exe_of(pid).and_then(|p| Some(p.file_stem()?.to_str()?.to_lowercase()));
    // A program that hides its name is no film either: games that fear cheaters do.
    pid != std::process::id() && exe.is_none_or(|e| e != "oedess" && !FILMS.contains(&e.as_str()))
}

/// Body of the process: a first window, then whatever is asked for, until the last one is closed.
pub fn run(kind: Kind, folder: &str) -> Result<()> {
    unsafe {
        // Two copies started at once: the second one hands its request over to the first.
        let _mutex = CreateMutexW(None, false, w!("Local\\oedess-suite"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            for _ in 0..40 {
                if let Ok(h) = FindWindowW(w!("oedess.suite"), None)
                    && door::ask(h, kind, folder)
                {
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            return Ok(());
        }
    }
    let mut s = Suite::new()?;
    s.open(kind, folder)?;
    SUITE.set(Some(s));
    on_message(turn);
    while let Some((ms, watched)) = SUITE.with_borrow(|s| s.as_ref().filter(|s| !s.wins.is_empty()).map(Suite::sleep)) {
        let some = (!watched.is_empty()).then_some(&watched[..]);
        let r = unsafe { MsgWaitForMultipleObjectsEx(some, ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
        if let Some(h) = watched.get(r.0 as usize) {
            SUITE.with_borrow_mut(|s| s.as_mut().unwrap().changed(*h));
        }
        let mut m = MSG::default();
        while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            // One at a time: which keys are held is only true for the latest message.
            SUITE.with_borrow_mut(|s| s.as_mut().unwrap().events());
        }
        turn();
        if SUITE.with_borrow(|s| s.as_ref().unwrap().wins.iter().any(|w| w.s.moving && !w.hidden)) {
            next_frame();
        }
    }
    // The windows are gone. What remains is not worth the time it takes to put away, and must not be: once a program ends, the
    // graphics driver is already on its way out, and whoever still calls it falls.
    std::mem::forget(SUITE.take());
    std::process::exit(0);
}

impl Suite {
    fn new() -> Result<Self> {
        let comp = Composition::new()?;
        let host = host()?;
        let cfg = read_config();
        let p = Painter::new(&cfg.font, look::text_scale())?;
        let sys = look::system();
        let (tx, rx) = channel();
        let mut me = Self {
            theme: Theme::resolve(&cfg, &sys),
            music: None,
            frost: f32::NAN,
            lang: Lang::pick(&cfg.language, &look::language()),
            still: false,
            size: cfg.terminal.size,
            cell: (8.0, 16.0),
            p,
            comp,
            host,
            cfg,
            sys,
            walls: Vec::new(),
            wins: Vec::new(),
            loader: Loader::new(host, WM_LOADED),
            icons: Icons::default(),
            rest_at: None,
            reload_at: None,
            front_at: None,
            floods: Vec::new(),
            game: false,
            pose: None,
            blind: false,
            shells: Vec::new(),
            places: Vec::new(),
            cut: Vec::new(),
            next_id: 1,
            tx,
            rx,
            buf: Vec::new(),
            eco: false,
        };
        me.settle()?;
        unsafe {
            let e = EVENT_SYSTEM_FOREGROUND;
            SetWinEventHook(e, e, None, Some(another), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
            for (from, to) in [
                (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
                (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
                (EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE),
                (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
            ] {
                SetWinEventHook(from, to, None, Some(stacked), 0, 0, WINEVENT_OUTOFCONTEXT);
            }
        }
        Ok(me)
    }

    /// Draws what the settings say from now on.
    fn settle(&mut self) -> Result<()> {
        self.theme = Theme::resolve(&self.cfg, &self.sys);
        self.restyle();
        self.refrost();
        self.lang = Lang::pick(&self.cfg.language, &look::language());
        self.still = match self.cfg.motion.mode {
            Motion::Auto => !self.sys.animations,
            Motion::Full => false,
            _ => true,
        };
        self.set_font()?;
        for w in &mut self.wins {
            (w.s.dirty, w.s.stale) = (true, true);
            if let Some(b) = &mut w.behind {
                b.again();
            }
        }
        (0..self.wins.len()).for_each(|i| self.glaze(i));
        Ok(())
    }

    /// The wallpapers are blurred once for every window. The music has a say when it is alone.
    fn refrost(&mut self) {
        let alone = self.wins.iter().all(|w| w.tabs.kind() == Kind::Music) && !self.wins.is_empty();
        let frost = self.music.as_ref().filter(|_| alone).unwrap_or(&self.theme).window.frost;
        if frost == self.frost {
            return;
        }
        self.frost = frost;
        for b in self.walls.iter().filter_map(|w| w.picture.as_ref()) {
            if let Err(e) = b.blur(&self.p.gfx, frost, Rect::new(0.0, 0.0, 1.0, 1.0)) {
                crate::log(&format!("windows: {e}"));
            }
        }
        self.wins.iter_mut().for_each(|w| (w.s.dirty, w.s.stale) = (true, true));
    }

    fn set_font(&mut self) -> Result<()> {
        let fonts = [self.cfg.terminal.font.as_str(), "Cascadia Mono", "Consolas"];
        self.cell = self.p.atlas.set_mono(&self.p.gfx, &fonts, self.size)?;
        for i in 0..self.wins.len() {
            self.fit(i);
        }
        Ok(())
    }

    fn reload(&mut self) {
        let (cfg, sys) = (read_config(), look::system());
        if (&cfg, &sys) == (&self.cfg, &self.sys) {
            return;
        }
        if cfg.terminal.size != self.cfg.terminal.size {
            self.size = cfg.terminal.size;
        }
        if cfg.terminal.shell != self.cfg.terminal.shell {
            self.shells.clear();
        }
        (self.cfg, self.sys) = (cfg, sys);
        if let Err(e) = self.settle() {
            crate::log(&format!("windows: {e}"));
        }
    }

    // -- windows

    fn open(&mut self, kind: Kind, folder: &str) -> Result<()> {
        // One pair of ears, one window.
        if kind == Kind::Music && self.music_returns() || kind == Kind::Servers && self.servers_return() {
            return Ok(());
        }
        let mut p = POINT::default();
        let _ = unsafe { GetCursorPos(&mut p) };
        let monitor = unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST) };
        let area = monitor_info(monitor).rcWork;
        let (mut dx, mut dy) = (96, 96);
        let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) };
        let k = dx as f32 / 96.0;
        let (w, h) = remembered(kind).unwrap_or(match kind {
            Kind::Terminal => (960.0, 600.0),
            Kind::Files => (1040.0, 680.0),
            Kind::Music | Kind::Servers => (1180.0, 760.0),
        });
        let (room_w, room_h) = (area.right - area.left, area.bottom - area.top);
        let (w, h) = (((w * k) as i32).min(room_w - 40), ((h * k) as i32).min(room_h - 40));
        // Each a little lower than the one before.
        let step = (self.wins.len() % 6) as i32 * (30.0 * k) as i32;
        let x = (area.left + (room_w - w) / 2 + step).min(area.right - w);
        let y = (area.top + (room_h - h) / 2 + step).min(area.bottom - h);

        let mut s = Surface::new(&self.p.gfx, &self.comp, kind.name(self.lang), Level::App, [x, y, w, h], k)?;
        door::mark(s.hwnd, kind);
        dress(s.hwnd, kind);
        s.follow(false)?;
        if matches!(kind, Kind::Files | Kind::Servers) {
            s.accept_files();
        }
        let now = Instant::now();
        let tabs = match kind {
            Kind::Terminal => Tabs::Terminal(vec![]),
            Kind::Files => Tabs::Files(vec![]),
            Kind::Music => Tabs::Music(Box::new(music::Player::new(s.hwnd, self.host))),
            Kind::Servers => Tabs::Servers(Box::new(servers::Board::new(self.host))),
        };
        self.wins.push(Win {
            s,
            tabs,
            at: 0,
            front: true,
            zoomed: false,
            hidden: false,
            pop: None,
            doubt: None,
            clip: String::new(),
            last: now,
            not_before: None,
            quick: true,
            over: None,
            down: None,
            clicks: (0, now, (0.0, 0.0)),
            swallow: false,
            title: String::new(),
            closing: false,
            clear: false,
            behind: None,
            look_at: None,
            take_at: None,
            taken: now,
        });
        let i = self.wins.len() - 1;
        if kind == Kind::Music {
            self.music_begins(i);
            self.name(i);
        } else if kind == Kind::Servers {
            self.name(i);
        } else {
            self.new_tab(i, folder, None);
        }
        self.refrost();
        self.glaze(i);
        // The first frame is there when the window appears.
        self.draw(i)?;
        self.wins[i].s.show(true);
        Ok(())
    }

    /// Another tab, of the kind this window holds.
    fn new_tab(&mut self, i: usize, folder: &str, shell: Option<usize>) {
        let id = self.next_id;
        self.next_id += 1;
        let n = match &self.wins[i].tabs {
            Tabs::Terminal(v) => {
                let n = v.len();
                let session = self.session(i, id, folder, shell.unwrap_or(0));
                if let Tabs::Terminal(v) = &mut self.wins[i].tabs {
                    v.push(session);
                }
                n
            }
            Tabs::Files(v) => {
                let n = v.len();
                if self.places.is_empty() {
                    self.read_places();
                }
                if let Tabs::Files(v) = &mut self.wins[i].tabs {
                    v.push(Pane::new(id));
                }
                self.wins[i].at = n;
                self.go(i, folder.to_owned(), true);
                n
            }
            Tabs::Music(_) | Tabs::Servers(_) => return,
        };
        self.choose(i, n);
    }

    fn choose(&mut self, i: usize, n: usize) {
        let w = &mut self.wins[i];
        w.at = n.min(w.tabs.len().saturating_sub(1));
        w.touch();
        self.fit(i);
        self.name(i);
        self.catch_up(i);
    }

    fn close_tab(&mut self, i: usize, n: usize) {
        let w = &mut self.wins[i];
        if n >= w.tabs.len() {
            return;
        }
        match &mut w.tabs {
            Tabs::Terminal(v) => drop(v.remove(n)),
            Tabs::Files(v) => drop(v.remove(n)),
            Tabs::Music(_) | Tabs::Servers(_) => w.closing = true,
        }
        if w.closing || w.tabs.len() == 0 {
            w.closing = true;
        } else {
            let at = if w.at > n { w.at - 1 } else { w.at };
            self.choose(i, at);
        }
    }

    /// Whether closing this would stop something.
    fn busy(&self, i: usize, tab: Option<usize>) -> bool {
        match &self.wins[i].tabs {
            Tabs::Terminal(v) => v.iter().enumerate().any(|(n, s)| tab.is_none_or(|t| t == n) && s.busy()),
            Tabs::Files(_) | Tabs::Music(_) => false,
            Tabs::Servers(b) => b.busy(),
        }
    }

    fn doubt(&mut self, i: usize, d: Doubt) {
        let tab = if let Doubt::CloseTab(n) = d { Some(n) } else { None };
        // Asked twice from outside, by the dock for one: that is an answer.
        let always = !matches!(d, Doubt::CloseTab(_) | Doubt::CloseWindow);
        if (always || self.busy(i, tab)) && self.wins[i].doubt != Some(d) {
            let w = &mut self.wins[i];
            (w.doubt, w.pop) = (Some(d), None);
            w.touch();
            unsafe {
                if IsIconic(w.s.hwnd).as_bool() {
                    let _ = ShowWindow(w.s.hwnd, SW_RESTORE);
                }
                let _ = SetForegroundWindow(w.s.hwnd);
            }
            return;
        }
        self.wins[i].doubt = None;
        match d {
            Doubt::CloseTab(n) => self.close_tab(i, n),
            Doubt::CloseWindow => self.wins[i].closing = !self.music_hides(i),
            Doubt::Paste => self.paste_for_good(i),
            d => self.servers_sure(i, d),
        }
    }

    /// The name in the title and in the lists of windows.
    fn name(&mut self, i: usize) {
        let home = S::Computer.get(self.lang);
        let w = &mut self.wins[i];
        let title = match &w.tabs {
            Tabs::Terminal(v) => v.get(w.at).map(|s| s.title().to_owned()),
            Tabs::Files(v) => v.get(w.at).map(|p| p.folder.title(home)),
            Tabs::Music(p) => Some(p.title(self.lang)),
            Tabs::Servers(b) => Some(b.title()),
        };
        if let Some(t) = title.filter(|t| *t != w.title && !t.is_empty()) {
            let _ = unsafe { SetWindowTextW(w.s.hwnd, &HSTRING::from(&t)) };
            w.title = t;
        }
    }

    fn find(&self, h: isize) -> Option<usize> {
        self.wins.iter().position(|w| w.id() == h)
    }

    // -- events

    fn events(&mut self) {
        while let Some(e) = next_event() {
            self.event(e);
        }
        // Closed here, once nothing refers to them any more.
        if self.wins.iter().any(|w| w.closing) {
            for w in self.wins.iter().filter(|w| w.closing) {
                if !w.zoomed && !w.hidden {
                    remember(w.tabs.kind(), w.s.size());
                }
                door::unmark(w.s.hwnd);
            }
            self.wins.retain(|w| !w.closing);
            self.refrost();
        }
    }

    fn event(&mut self, e: Event) {
        let of = |h| self.find(h);
        match e {
            Event::Message(m, wp, lp) => self.message(m, wp, lp),
            Event::Move(h, x, y) => {
                if let Some(i) = of(h) {
                    self.moved(i, x, y);
                }
            }
            Event::Leave(h) => {
                if let Some(i) = of(h) {
                    let w = &mut self.wins[i];
                    w.s.input.pointer = None;
                    if w.over.take().is_some() {
                        w.touch();
                    }
                }
            }
            Event::Down(h, right) => {
                if let Some(i) = of(h) {
                    self.pressed(i, right);
                }
            }
            Event::Up(h, right) => {
                if let Some(i) = of(h) {
                    self.released(i, right);
                }
            }
            Event::Wheel(h, d) => {
                if let Some(i) = of(h) {
                    self.wheel(i, d);
                }
            }
            Event::Key(h, vk) => {
                if let Some(i) = of(h) {
                    self.wins[i].swallow = false;
                    self.key(i, VIRTUAL_KEY(vk));
                }
            }
            Event::Char(h, c) => {
                if let Some(i) = of(h)
                    && !std::mem::take(&mut self.wins[i].swallow)
                {
                    self.typed(i, c);
                }
            }
            Event::AltChar(h, c) => {
                if let Some(i) = of(h)
                    && self.wins[i].pop.is_none()
                {
                    self.send(i, &format!("\x1b{c}"));
                }
            }
            Event::Focus(h) | Event::Blur(h) => {
                if let Some(i) = of(h) {
                    let on = matches!(e, Event::Focus(_));
                    self.focused(i, on);
                }
            }
            Event::Placed(h, hidden) => {
                if let Some(i) = of(h) {
                    self.placed(i, hidden);
                }
            }
            Event::Close(h) => {
                if let Some(i) = of(h) {
                    self.doubt(i, Doubt::CloseWindow);
                }
            }
            Event::Access(h, r) => {
                if let Some(i) = of(h) {
                    self.assist(i, r);
                }
            }
            Event::Files(h, at, files) => {
                if let Some(i) = of(h) {
                    self.landed(i, at, files);
                }
            }
            Event::Dpi => {}
        }
    }

    fn message(&mut self, m: u32, wp: usize, lp: isize) {
        match m {
            WM_ASKED => {
                let text = unsafe { Box::from_raw(wp as *mut String) };
                let (kind, folder) = text.split_once('\t').unwrap_or((&text, ""));
                if let Some(k) = Kind::from(kind)
                    && let Err(e) = self.open(k, folder)
                {
                    crate::log(&format!("windows: {e}"));
                }
            }
            WM_BEHIND => {
                let now = Instant::now();
                if let Some(w) = self.wins.iter_mut().find(|w| w.id() as usize == wp && w.behind.is_some()) {
                    if lp == 0 {
                        // The first picture of a window is not a film.
                        let film = w.behind.as_ref().is_some_and(Behind::whole);
                        w.take_at.get_or_insert(if film { now.max(w.taken + BEHIND) } else { now });
                    } else {
                        w.look_at = Some(now + Duration::from_millis(50));
                    }
                }
            }
            WM_PTY if lp == 0 && self.flooded(wp) => {}
            WM_PTY => self.heard(wp, lp != 0),
            WM_READ => self.answers(),
            WM_MUSIC => self.music_told(),
            WM_SERVERS => self.servers_told(),
            WM_LOADED => self.loaded(),
            WM_SETTINGCHANGE if wp as u32 == SPI_SETDESKWALLPAPER.0 => {
                self.walls.clear();
                self.wins.iter_mut().for_each(|w| (w.s.dirty, w.s.stale) = (true, true));
                (0..self.wins.len()).for_each(|i| self.look(i));
            }
            WM_RELOAD => self.reload_at = Some(Instant::now() + Duration::from_millis(30)),
            WM_POSE => self.poses(wp != 0),
            WM_READY => {
                if let Some(i) = self.wins.iter().position(|w| w.id() == wp as isize) {
                    self.comes(i);
                }
                door::is_ready();
            }
            WM_LOOK => (0..self.wins.len()).for_each(|i| self.look(i)),
            WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
                // They come in bursts.
                self.reload_at = Some(Instant::now() + Duration::from_millis(250));
            }
            WM_DISPLAYCHANGE => {
                self.walls.clear();
                self.wins.iter_mut().for_each(|w| (w.s.dirty, w.s.stale) = (true, true));
            }
            WM_DEVICECHANGE if !self.places.is_empty() => self.read_places(),
            _ => {}
        }
    }

    fn poses(&mut self, on: bool) {
        self.pose = on.then(|| Instant::now() + Duration::from_secs(60));
        self.wins.iter_mut().filter(|w| w.behind.is_some()).for_each(|w| (w.s.dirty, w.s.stale, w.not_before) = (true, true, None));
    }

    /// It is about to be before all others: draws it with what will then be behind it.
    fn comes(&mut self, i: usize) {
        if self.wins[i].hidden || self.wins[i].front {
            return;
        }
        if std::mem::take(&mut self.game) {
            (0..self.wins.len()).for_each(|i| self.glaze(i));
        }
        let (area, own) = (self.seen(i).0, self.wins[i].s.screen_rect());
        let w = &mut self.wins[i];
        let Some(b) = &mut w.behind else { return };
        // What goes wrong here will again in a moment, where it is dealt with.
        if b.look(w.s.hwnd, own, area, true).is_err() {
            return;
        }
        let end = Instant::now() + Duration::from_millis(50);
        while !b.whole() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(2));
            b.take(&self.p.gfx);
        }
        if !b.some() || b.film {
            return;
        }
        // Nobody has seen it change yet.
        w.s.picture.jump(1.0);
        (w.s.stale, w.look_at, w.take_at) = (true, None, None);
        if let Err(e) = self.draw(i) {
            crate::log(&format!("windows: {e}"));
        }
        self.shine(i);
    }

    fn placed(&mut self, i: usize, hidden: bool) {
        let w = &mut self.wins[i];
        let was = w.hidden;
        (w.hidden, w.zoomed) = (hidden, unsafe { IsZoomed(w.s.hwnd) }.as_bool());
        if let Err(e) = w.s.follow(hidden) {
            crate::log(&format!("windows: {e}"));
        }
        w.quick = true;
        if modal() {
            // The right moment is now, see `app_proc`.
            w.not_before = None;
        }
        self.glaze(i);
        self.music_plays(i);
        if hidden {
            self.p.gfx.trim();
        } else {
            if was {
                self.catch_up(i);
            }
            // Programs draw everything again when the size changes: once is enough, at the end.
            if !modal() {
                self.fit(i);
            }
        }
    }

    fn focused(&mut self, i: usize, on: bool) {
        let w = &mut self.wins[i];
        w.front = on;
        w.touch();
        if on {
            // What hid it is behind it by now: that is to be seen at once, not when `paint` would have looked again. And whatever had
            // the screen for itself no longer has.
            (w.not_before, w.look_at) = (None, Some(Instant::now()));
        } else {
            (w.pop, w.down) = (None, None);
            (w.s.input.pressed, w.s.input.keyboard) = (None, false);
            self.servers_let_go(i);
        }
        if on && std::mem::take(&mut self.game) {
            (0..self.wins.len()).for_each(|i| self.glaze(i));
        }
        self.glaze(i);
        self.focus_told(i, on);
        let eco = !self.wins.iter().any(|w| w.front);
        if eco != self.eco {
            self.eco = eco;
            self.save_power(eco);
        }
    }

    /// While none of our windows is used, Windows may give us the slow cores: somebody else needs the fast ones.
    fn save_power(&self, on: bool) {
        let p = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: if on { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 },
        };
        let size = size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32;
        let _ = unsafe { SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, (&raw const p).cast(), size) };
    }

    /// Chooses what shows through the glass. The windows behind, that the system blurs, or the wallpaper, a picture that never
    /// changes: during a game, on battery, or with a small graphics card, whatever moves behind must not cost anything.
    fn glaze(&mut self, i: usize) {
        let mut power = SYSTEM_POWER_STATUS::default();
        let saving = unsafe { GetSystemPowerStatus(&mut power) }.is_ok() && power.SystemStatusFlag == 1;
        let small = self.p.gfx.memory < 1 << 30;
        let plain =
            self.p.gfx.software || saving || self.game || self.cfg.glass.mode == GlassMode::Solid || self.theme.window.tint.a >= 1.0;
        let clear = (self.wins[i].front || !small) && !self.wins[i].zoomed && !plain;
        let see = clear && !self.wins[i].hidden && !self.blind && self.cfg.glass.mode == GlassMode::Live;
        let w = &mut self.wins[i];
        w.clear = clear;
        if !see {
            (w.behind, w.look_at, w.take_at) = (None, None, None);
        } else {
            if w.behind.is_none() {
                match Behind::new(&self.p.gfx, self.host, w.id() as usize) {
                    Ok(b) => w.behind = Some(b),
                    Err(e) => crate::log(&format!("the windows behind: {e}")),
                }
            }
            w.look_at.get_or_insert(Instant::now() + Duration::from_millis(16));
        }
        self.shine(i);
    }

    /// Shows the pictures of the windows behind once there are some, and whatever Windows can do until then. When others come, what
    /// was seen last does better for a moment than a flash of the desktop.
    fn shine(&mut self, i: usize) {
        let seen = self.wins[i].behind.as_ref().is_some_and(|b| b.picture.is_some() && !b.film && b.area.right > b.area.left);
        let w = &mut self.wins[i];
        let clear = w.clear;
        let target = if clear && !seen { 0.0 } else { 1.0 };
        if w.s.picture.target != target {
            w.s.picture.target = target;
            w.s.dirty = true;
        }
    }

    /// The part of the desktop that shows through a window, as far as its glass reaches past its edges.
    fn seen(&self, i: usize) -> (RECT, u32) {
        let s = &self.wins[i].s;
        let (r, m) = (s.screen_rect(), monitor_info(unsafe { MonitorFromWindow(s.hwnd, MONITOR_DEFAULTTONEAREST) }).rcMonitor);
        let far = (100.0 * s.scale) as i32;
        let area = RECT {
            left: (r.left - far).max(m.left).min(r.left),
            top: (r.top - far).max(m.top).min(r.top),
            right: (r.right + far).min(m.right).max(r.right),
            bottom: (r.bottom + far).min(m.bottom).max(r.bottom),
        };
        (area, (m.right - m.left).min(m.bottom - m.top) as u32)
    }

    /// Where to look for windows. One that is being carried looks at the whole monitor: it takes a window a moment to show itself, and
    /// then it would already be behind the glass.
    fn sight(&self, i: usize) -> RECT {
        let area = self.seen(i).0;
        if !modal() {
            return area;
        }
        let m = monitor_info(unsafe { MonitorFromWindow(self.wins[i].s.hwnd, MONITOR_DEFAULTTONEAREST) }).rcMonitor;
        RECT { left: area.left.min(m.left), top: area.top.min(m.top), right: area.right.max(m.right), bottom: area.bottom.max(m.bottom) }
    }

    /// Lists the windows behind this one.
    fn look(&mut self, i: usize) {
        let area = self.sight(i);
        let own = self.wins[i].s.screen_rect();
        let w = &mut self.wins[i];
        let Some(b) = &mut w.behind else { return };
        b.wide = modal();
        let seen = b.look(w.s.hwnd, own, area, false);
        if seen.as_ref().is_err_and(|e| e.code() == RPC_E_CANTCALLOUT_ININPUTSYNCCALL) {
            // Somebody waits for an answer to a message, and until then nothing can be asked of others.
            w.look_at = Some(Instant::now() + Duration::from_millis(5));
            return;
        }
        if let Err(e) = seen {
            crate::log(&format!("the windows behind cannot be seen, Windows blurs instead: {e}"));
            self.blind = true;
            return (0..self.wins.len()).for_each(|i| self.glaze(i));
        }
        self.take(i);
    }

    /// Takes the latest pictures of the windows behind this one, and draws it again if they are others.
    fn take(&mut self, i: usize) {
        let (area, short) = self.seen(i);
        let open = self.wins[i].behind.as_ref().is_some_and(|b| b.open);
        let wall = open.then(|| self.wall(i));
        let Self { p, wins, walls, theme, music, .. } = self;
        let w = &mut wins[i];
        let theme = music.as_ref().filter(|_| w.tabs.kind() == Kind::Music).unwrap_or(theme);
        w.taken = Instant::now();
        let Some(b) = w.behind.as_mut().filter(|b| !b.resting) else { return };
        let wall = wall.map(|n| (walls[n].picture.as_ref(), walls[n].rect));
        // Without the wallpaper there would be a hole where it belongs.
        let changed = b.take(&p.gfx);
        let whole = b.some() && wall.is_none_or(|w| w.0.is_some());
        if b.film {
            return self.shine(i);
        }
        if let Some(t) = b.doubt() {
            w.look_at = Some(w.look_at.map_or(t, |l| l.min(t)));
        }
        if changed && whole {
            let wall = wall.and_then(|w| Some((w.0?, w.1)));
            if let Err(e) = b.compose(&p.gfx, wall, area, short, theme.window.frost) {
                crate::log(&format!("the windows behind: {e}"));
            }
            (w.s.dirty, w.s.stale) = (true, true);
            self.shine(i);
        }
    }

    /// The picture of the monitor a window is on. Read when it is first needed.
    fn wall(&mut self, i: usize) -> usize {
        let m = unsafe { MonitorFromWindow(self.wins[i].s.hwnd, MONITOR_DEFAULTTONEAREST) };
        let key = m.0 as isize;
        if let Some(n) = self.walls.iter().position(|w| w.monitor == key) {
            return n;
        }
        let rect = monitor_info(m).rcMonitor;
        let (w, h) = ((rect.right - rect.left) as u32, (rect.bottom - rect.top) as u32);
        let source = wallpaper::source(rect, ((w / SHRINK).max(1), (h / SHRINK).max(1)));
        self.loader.load(vec![Job::Wallpaper { source, screens: vec![key] }]);
        self.walls.push(Wall { monitor: key, rect, picture: None });
        self.walls.len() - 1
    }

    fn loaded(&mut self) {
        while let Ok(d) = self.loader.rx.try_recv() {
            match d {
                Done::Wallpaper { image, screens } => {
                    let frost = self.frost;
                    for w in self.walls.iter_mut().filter(|w| screens.contains(&w.monitor)) {
                        w.picture = Backdrop::from_image(&self.p.gfx, &image, frost).ok();
                    }
                    for w in &mut self.wins {
                        (w.s.dirty, w.s.stale) = (true, true);
                        if let Some(b) = &mut w.behind {
                            b.again();
                            w.take_at = Some(Instant::now());
                        }
                    }
                }
                Done::Icon { key, px } => {
                    let icon = self.p.icons.insert(&self.p.gfx, &px).ok();
                    self.icons.set(key, icon);
                    self.show_files();
                }
                Done::Missing { key, .. } => self.icons.set(key, None),
                _ => {}
            }
        }
        // The second process has nothing left to do.
        if self.rest_at.is_some() {
            self.rest_at = Some(Instant::now() + Duration::from_secs(4));
        }
    }

    /// Files are in sight whose pictures have changed.
    fn show_files(&mut self) {
        self.wins.iter_mut().filter(|w| w.tabs.kind() == Kind::Files).for_each(|w| w.s.dirty = true);
    }

    // -- pointer

    fn moved(&mut self, i: usize, x: i32, y: i32) {
        let w = &mut self.wins[i];
        let at = (x as f32 / w.s.scale, y as f32 / w.s.scale);
        w.s.input.pointer = Some(at);
        let over = w.s.nodes.iter().rev().find(|n| n.rect.contains(at.0, at.1)).map(|n| n.id);
        if over != w.over {
            w.over = over;
            w.touch();
        }
        // Until it is let go, wherever the hand is.
        sideways(w.s.input.pressed.or(over) == Some(crate::views::music::side_edge()));
        if w.pop.is_none() && w.doubt.is_none() {
            match w.tabs {
                Tabs::Terminal(_) => self.terminal_moved(i, at),
                Tabs::Files(_) => self.files_moved(i, at),
                Tabs::Music(_) => self.music_moved(i, at),
                Tabs::Servers(_) => self.servers_moved(i, at),
            }
        }
    }

    fn pressed(&mut self, i: usize, right: bool) {
        let w = &mut self.wins[i];
        let at = w.pointer();
        w.s.input.keyboard = false;
        w.touch();
        let (n, when, place) = w.clicks;
        let again = when.elapsed().as_millis() < unsafe { GetDoubleClickTime() } as u128
            && (place.0 - at.0).abs() < 5.0
            && (place.1 - at.1).abs() < 5.0;
        w.clicks = (if again { n + 1 } else { 1 }, Instant::now(), at);
        let hit = w.s.nodes.iter().rev().find(|n| n.rect.contains(at.0, at.1) && n.action.is_some()).map(|n| n.id);
        if w.pop.is_some() && hit.is_none() {
            w.pop = None;
            return;
        }
        w.s.input.pressed = hit;
        if w.pop.is_some() || w.doubt.is_some() {
            return;
        }
        if !right {
            w.down = Some(at);
        }
        match w.tabs {
            Tabs::Terminal(_) if hit.is_none() => self.terminal_pressed(i, at, right),
            Tabs::Files(_) => self.files_pressed(i, at, right),
            Tabs::Music(_) => self.music_pressed(i, at, right),
            Tabs::Servers(_) => self.servers_pressed(i, at, right),
            _ => {}
        }
    }

    fn released(&mut self, i: usize, right: bool) {
        let w = &mut self.wins[i];
        let at = w.pointer();
        let pressed = w.s.input.pressed.take();
        let down = w.down.take();
        w.touch();
        let hit = w.s.nodes.iter().rev().find(|n| Some(n.id) == pressed && n.rect.contains(at.0, at.1));
        let action = hit.and_then(|n| n.action.clone());
        let free = w.pop.is_none() && w.doubt.is_none();
        self.music_released(i);
        self.servers_released(i);
        match (action, right) {
            // Files answer when the button goes down.
            (Some(Action::Suite(Do::Pick(_))), _) if free => self.files_released(i, at),
            (Some(Action::Suite(d)), false) => self.act(i, d),
            _ if !free => {}
            _ => match self.wins[i].tabs {
                Tabs::Terminal(_) => self.terminal_released(i, at, right, down),
                Tabs::Files(_) => self.files_released(i, at),
                Tabs::Music(_) | Tabs::Servers(_) => {}
            },
        }
    }

    fn wheel(&mut self, i: usize, d: f32) {
        if self.wins[i].pop.is_some() || self.wins[i].doubt.is_some() {
            return;
        }
        match self.wins[i].tabs {
            Tabs::Terminal(_) => self.terminal_wheel(i, d),
            Tabs::Files(_) => self.files_wheel(i, d),
            Tabs::Music(_) => self.music_wheel(i, d),
            Tabs::Servers(_) => self.servers_wheel(i, d),
        }
    }

    fn assist(&mut self, i: usize, r: Request) {
        let w = &mut self.wins[i];
        w.touch();
        match r {
            Request::Click(n) => {
                if let Some(Action::Suite(d)) = w.s.nodes.iter().find(|x| x.id == n).and_then(|x| x.action.clone()) {
                    match d {
                        Do::Pick(n) => self.pick(i, n, false, false),
                        d => self.act(i, d),
                    }
                }
            }
            Request::Focus(n) => w.s.input.focus = Some(n),
            Request::Set(n, v) => drop(self.music_slides(i, n, |_| v)),
            Request::Step(n, d) => drop(self.music_slides(i, n, |v| v.value + (v.max - v.min) * 0.05 * d.signum())),
            Request::Menu(n) => {
                let at = w.s.nodes.iter().find(|x| x.id == n).map(|x| (x.rect.center(), x.alt.clone()));
                if let Some((at, Some(Action::Suite(d)))) = at {
                    w.s.input.pointer = Some(at);
                    self.act(i, d);
                }
            }
        }
    }

    // -- keyboard

    fn key(&mut self, i: usize, vk: VIRTUAL_KEY) {
        let m = Mods::now();
        let w = &mut self.wins[i];
        if w.pop.is_some() || w.doubt.is_some() {
            w.swallow = true;
            w.touch();
            match vk {
                VK_ESCAPE => (w.pop, w.doubt) = (None, None),
                VK_UP | VK_DOWN | VK_TAB | VK_LEFT | VK_RIGHT => {
                    let back = matches!(vk, VK_UP | VK_LEFT) || m.shift;
                    self.wander(i, back, |r| matches!(r, Role::MenuItem | Role::Button));
                }
                VK_RETURN => {
                    let focus = w.s.input.focus;
                    let node = w.s.nodes.iter().find(|n| Some(n.id) == focus);
                    match (node.and_then(|n| n.action.clone()), w.doubt) {
                        (Some(Action::Suite(d)), _) => self.act(i, d),
                        (_, Some(_)) => self.act(i, Do::Sure(true)),
                        _ => {}
                    }
                }
                _ => {}
            }
            return;
        }
        if m.ctrl && !m.alt {
            let n = w.tabs.len();
            let to = |step: usize| (w.at + step) % n.max(1);
            let d = match (vk, m.shift) {
                (VK_TAB, false) => Some(Do::Tab(to(1))),
                (VK_TAB, true) => Some(Do::Tab(to(n - 1))),
                (VK_T, true) => Some(Do::NewTab),
                (VK_W, true) => Some(Do::CloseTab(w.at)),
                _ => None,
            };
            if let Some(d) = d {
                w.swallow = true;
                return self.act(i, d);
            }
            if vk == VK_N && m.shift && w.tabs.kind() == Kind::Terminal {
                w.swallow = true;
                if let Err(e) = self.open(Kind::Terminal, "") {
                    crate::log(&format!("windows: {e}"));
                }
                return;
            }
        }
        match w.tabs {
            Tabs::Terminal(_) => self.terminal_key(i, vk, m),
            Tabs::Files(_) => self.files_key(i, vk, m),
            Tabs::Music(_) => self.music_key(i, vk, m),
            Tabs::Servers(_) => self.servers_key(i, vk, m),
        }
    }

    /// Moves the focus to the next control of these kinds.
    fn wander(&mut self, i: usize, back: bool, of: fn(Role) -> bool) {
        let input = &mut self.wins[i].s;
        let all: Vec<u64> = input.nodes.iter().filter(|n| of(n.role) && (n.action.is_some() || n.range.is_some())).map(|n| n.id).collect();
        if all.is_empty() {
            return;
        }
        let at = all.iter().position(|n| Some(*n) == input.input.focus);
        let next = match (at, back) {
            (None, false) => 0,
            (None, true) => all.len() - 1,
            (Some(n), false) => (n + 1) % all.len(),
            (Some(n), true) => (n + all.len() - 1) % all.len(),
        };
        (input.input.focus, input.input.keyboard) = (Some(all[next]), true);
    }

    fn typed(&mut self, i: usize, c: char) {
        if self.wins[i].pop.is_some() || self.wins[i].doubt.is_some() {
            return;
        }
        match self.wins[i].tabs {
            Tabs::Terminal(_) => self.terminal_typed(i, c),
            Tabs::Files(_) => self.files_typed(i, c),
            Tabs::Music(_) => self.music_typed(i, c),
            Tabs::Servers(_) => self.servers_typed(i, c),
        }
    }

    // -- actions

    fn act(&mut self, i: usize, d: Do) {
        let w = &mut self.wins[i];
        w.touch();
        w.pop = None;
        let h = w.s.hwnd;
        match d {
            Do::Tab(n) => self.choose(i, n),
            Do::CloseTab(n) => self.doubt(i, Doubt::CloseTab(n)),
            Do::NewTab => {
                let folder = self.here(i);
                self.new_tab(i, &folder, None);
            }
            Do::Shells => {
                self.know_shells();
                let choices = self.shells.iter().enumerate().map(|(n, s)| Choice::new(s.name.clone(), "", Do::Shell(n))).collect();
                let w = &mut self.wins[i];
                let at =
                    w.s.nodes.iter().find(|n| n.id == id("shells")).map_or((40.0, STRIP), |n| (n.rect.x - 20.0, n.rect.bottom() + 6.0));
                w.pop = Some(Pop { at, choices });
                w.s.input.focus = None;
            }
            Do::Shell(n) => self.new_tab(i, "", Some(n)),
            Do::Minimize => drop(unsafe { ShowWindow(h, SW_MINIMIZE) }),
            Do::Maximize => drop(unsafe { ShowWindow(h, if w.zoomed { SW_RESTORE } else { SW_MAXIMIZE }) }),
            Do::Close => self.doubt(i, Doubt::CloseWindow),
            Do::Sure(true) => {
                if let Some(d) = w.doubt {
                    self.doubt(i, d);
                }
            }
            Do::Sure(false) => w.doubt = None,
            Do::Music(t) => self.music_act(i, t),
            Do::Servers(w) => self.servers_act(i, w),
            d => match w.tabs {
                Tabs::Terminal(_) | Tabs::Music(_) | Tabs::Servers(_) => {}
                Tabs::Files(_) => self.files_act(i, d),
            },
        }
    }

    /// The folder a new tab starts in.
    fn here(&self, i: usize) -> String {
        match &self.wins[i].tabs {
            Tabs::Terminal(_) | Tabs::Music(_) | Tabs::Servers(_) => String::new(),
            Tabs::Files(v) => v.get(self.wins[i].at).map(|p| p.folder.path.clone()).unwrap_or_default(),
        }
    }

    // -- time

    /// How long there is nothing to do, and the folders to watch meanwhile.
    fn sleep(&self) -> (u32, Vec<HANDLE>) {
        let now = Instant::now();
        // What moves is drawn at each frame of the screen, whatever its pace: `next_frame` waits for it.
        let frames = self.wins.iter().filter(|w| w.s.dirty && !w.hidden);
        let frames = frames.map(|w| if w.s.moving { now } else { w.not_before.unwrap_or(now) });
        let next =
            frames.chain(self.pose).chain(self.rest_at).chain(self.reload_at).chain(self.front_at).chain(self.floods.iter().map(|f| f.1));
        let next = next
            .chain(self.wins.iter().flat_map(|w| w.look_at.into_iter().chain(w.take_at)))
            .chain(self.next_reading())
            .chain(self.music_next())
            .chain(self.servers_next())
            .min();
        let ms = next.map_or(INFINITE, |t| (t.saturating_duration_since(now).as_micros() as u32).div_ceil(1000));
        // Windows waits for 63 things at most, and for its own messages.
        (ms, self.watched().take(60).collect())
    }

    fn timers(&mut self) {
        let now = Instant::now();
        if self.pose.is_some_and(|t| t <= now) {
            self.poses(false);
        }
        if self.rest_at.is_some_and(|t| t <= now) {
            self.rest_at = None;
            self.loader.rest();
        }
        while let Some(n) = self.floods.iter().position(|f| f.1 <= now) {
            let (id, _) = self.floods.swap_remove(n);
            self.heard(id, false);
        }
        let (moved, stacked) = (behind::moved(), STACK.take());
        if stacked {
            // Maybe the one that covered ours.
            self.wins.iter_mut().filter(|w| !w.front).for_each(|w| w.not_before = None);
        }
        for w in self.wins.iter_mut().filter(|w| w.behind.is_some() && (moved || stacked)) {
            // Several windows may come or go at once.
            let soon = now + if moved { Duration::ZERO } else { Duration::from_millis(60) };
            w.look_at = Some(w.look_at.map_or(soon, |t| t.min(soon)));
        }
        for i in 0..self.wins.len() {
            if self.wins[i].look_at.is_some_and(|t| t <= now) {
                (self.wins[i].look_at, self.wins[i].take_at) = (None, None);
                self.look(i);
            } else if self.wins[i].take_at.is_some_and(|t| t <= now) {
                self.wins[i].take_at = None;
                self.take(i);
            }
        }
        if ANOTHER.take() {
            // Games take the screen a moment after they have come to the front.
            self.front_at = Some(now + Duration::from_millis(900));
        }
        if self.front_at.is_some_and(|t| t <= now) {
            self.front_at = None;
            let game = playing();
            if game != self.game {
                self.game = game;
                (0..self.wins.len()).for_each(|i| self.glaze(i));
            }
        }
        if self.reload_at.is_some_and(|t| t <= now) {
            self.reload_at = None;
            self.reload();
        }
        self.read_again(now);
        self.music_timers(now);
        self.servers_timers(now);
    }

    /// A window that has the whole screen for itself stands before this one.
    fn covered(&self, i: usize) -> bool {
        let w = &self.wins[i];
        if w.front {
            return false;
        }
        unsafe {
            let front = GetForegroundWindow();
            let mut r = RECT::default();
            if front.is_invalid() || GetWindowRect(front, &mut r).is_err() {
                return false;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(front, Some(&mut pid));
            let s = monitor_info(MonitorFromWindow(w.s.hwnd, MONITOR_DEFAULTTONEAREST)).rcMonitor;
            // The desktop itself fills the screen too, and covers nothing.
            let mut class = [0u16; 32];
            let n = windows::Win32::UI::WindowsAndMessaging::GetClassNameW(front, &mut class).max(0) as usize;
            let desktop = ["Progman", "WorkerW", "oedess"].contains(&String::from_utf16_lossy(&class[..n]).as_str());
            pid != std::process::id() && !desktop && r.left <= s.left && r.top <= s.top && r.right >= s.right && r.bottom >= s.bottom
        }
    }

    fn paint(&mut self) {
        for i in 0..self.wins.len() {
            let now = Instant::now();
            let w = &self.wins[i];
            if w.hidden || !w.s.dirty && !w.s.moving || w.closing {
                continue;
            }
            if w.not_before.is_some_and(|t| t > now) && !w.s.moving {
                continue;
            }
            if self.covered(i) {
                // Looked at again now and then: nobody says when a game goes away.
                (self.wins[i].not_before, self.wins[i].s.dirty) = (Some(now + Duration::from_millis(700)), true);
                self.wins[i].s.moving = false;
                continue;
            }
            if let Err(e) = self.draw(i) {
                crate::log(&format!("windows: {e}"));
                // The driver has been updated or has given up. What runs in the terminals must not pay for it.
                if let Err(e) = self.revive() {
                    crate::log(&format!("windows, again: {e}"));
                    self.wins[i].not_before = Some(now + Duration::from_secs(2));
                }
            }
        }
    }

    fn revive(&mut self) -> Result<()> {
        self.p = Painter::new(&self.cfg.font, look::text_scale())?;
        self.icons = Icons::default();
        for w in &mut self.wins {
            if let Tabs::Music(p) = &mut w.tabs {
                p.covers = music::Covers::default();
            }
        }
        self.walls.clear();
        for w in &mut self.wins {
            w.behind = None;
            w.s.revive(&self.p.gfx)?;
        }
        (0..self.wins.len()).for_each(|i| self.glaze(i));
        self.set_font()
    }

    fn draw(&mut self, i: usize) -> Result<()> {
        // Only when it shows: most windows live and die without ever needing it.
        let wall = (self.wins[i].s.picture.target > 0.0).then(|| self.wall(i));
        self.want_icons(i);
        let (area, short) = self.seen(i);
        // Before it is drawn there, not after: another window may have come into view.
        if self.wins[i].behind.as_ref().is_some_and(|b| !b.resting && !crate::behind::holds(&b.looked, &area)) {
            self.look(i);
        }
        let now = Instant::now();
        let dt = now.duration_since(self.wins[i].last).as_secs_f32().min(1.0 / 50.0);
        self.music_steps(i, dt);
        self.servers_steps(i, dt);
        let sliding = self.music_moves(i) || self.servers_move(i);
        let posing = self.pose.is_some();
        let Self { p, wins, walls, theme, music, lang, cfg, icons, places, cut, cell, still, .. } = self;
        let w = &mut wins[i];
        let own = &*theme;
        let theme = music.as_ref().filter(|_| w.tabs.kind() == Kind::Music).unwrap_or(theme);
        let known = wall.map(|n| &walls[n]);
        let body = w.body();
        let mut screen = known.map_or(w.s.screen_rect(), |w| w.rect);
        let mut backdrop = known.and_then(|w| w.picture.as_ref());
        if w.s.picture.target > 0.0
            && let Some(b) = w.behind.as_mut().filter(|b| b.picture.is_some() && !(posing && backdrop.is_some()))
        {
            // It may have moved since.
            let wall = known.and_then(|w| Some((w.picture.as_ref()?, w.rect)));
            if b.some() && !b.resting && (!b.open || wall.is_some()) {
                b.compose(&p.gfx, wall, area, short, theme.window.frost)?;
            }
            (screen, backdrop) = (b.area, b.picture.as_ref());
        }
        let env = SurfaceEnv { backdrop, theme, lang: *lang, dt, still: *still };
        w.last = now;
        let size = w.s.size();
        let kind = w.tabs.kind();
        let veil = if kind == Kind::Terminal { cfg.terminal.opacity } else { 0.25 };
        let home = S::Computer.get(*lang);
        let names: Vec<String> = match &w.tabs {
            Tabs::Terminal(v) => v.iter().map(|s| s.title().to_owned()).collect(),
            Tabs::Files(v) => v.iter().map(|p| p.folder.title(home)).collect(),
            Tabs::Music(_) | Tabs::Servers(_) => vec![],
        };
        let frame = Frame {
            tabs: names.iter().map(String::as_str).collect(),
            glyph: if kind == Kind::Terminal { crate::gfx::glyphs::Glyph::Terminal } else { crate::gfx::glyphs::Glyph::Folder },
            at: w.at,
            kinds: kind == Kind::Terminal,
            zoomed: w.zoomed,
            front: w.front,
        };
        let (zoomed, at, front) = (w.zoomed, w.at, w.front);
        let lines = w.clip.trim_end().lines().count().to_string();
        let (tabs, pop, doubt) = (&mut w.tabs, &w.pop, w.doubt);
        if let Tabs::Files(v) = tabs
            && let Some(p) = v.get_mut(at)
        {
            p.step(env.dt, *still);
        }
        let tabs = &*tabs;
        let scrolling = matches!(tabs, Tabs::Files(v) if v.get(at).is_some_and(|p| !p.folder.scroll.settled()));
        let song = |p: &music::Player, ui: &mut crate::ui::Ui, under: bool| {
            let art = |c: &oedess_core::spotify::Cover, px: f32| p.covers.find(c, px);
            let v = MusicView {
                m: &p.m,
                c: &cfg.music,
                glass: &cfg.glass,
                own,
                art: &art,
                now: crate::sys::spotify::now(),
                hour: look::hour(),
                zoomed,
                front,
            };
            if under { v.ground(ui, size) } else { v.draw(ui, size) }
        };
        w.s.paint_app(
            p,
            screen,
            env,
            |ui| match tabs {
                Tabs::Music(p) => song(p, ui, true),
                _ => frame::ground(ui, size, zoomed, veil),
            },
            |ui| {
                match tabs {
                    Tabs::Terminal(v) => {
                        if let Some(s) = v.get(at) {
                            s.view(*cell, front).draw(ui, body);
                        }
                    }
                    Tabs::Files(v) => {
                        if let Some(p) = v.get(at) {
                            p.view(icons, places, cut).draw(ui, size);
                        }
                    }
                    Tabs::Music(p) => song(p, ui, false),
                    Tabs::Servers(b) => Self::servers_view(b, *cell, zoomed, front).draw(ui, size),
                }
                if matches!(kind, Kind::Terminal | Kind::Files) {
                    frame::strip(ui, &frame, size.0);
                }
                if let Some(p) = pop {
                    frame::pop(ui, p, size);
                }
                if let Some(d) = doubt {
                    let (a, b, c) = match d {
                        Doubt::Paste => (S::PasteLines, S::PasteLinesHint, S::Paste),
                        _ => (S::StillBusy, S::StillBusyHint, S::CloseAnyway),
                    };
                    let (title, hint, yes) = match tabs {
                        Tabs::Servers(b) => b.question(d, ui.lang),
                        _ => (ui.tr(a).replace("{}", &lines), ui.tr(b), ui.tr(c)),
                    };
                    frame::question(ui, &title, hint, yes, d != Doubt::Paste, size);
                }
                ui.moving |= scrolling || sliding;
            },
        )?;
        w.s.title(STRIP);
        w.s.dirty = w.s.moving;
        w.not_before = Some(now + if std::mem::take(&mut w.quick) { QUICK } else { LAZY });
        self.music_drawn(i);
        Ok(())
    }
}

/// Which keys are held.
#[derive(Clone, Copy, Default)]
struct Mods {
    ctrl: bool,
    shift: bool,
    alt: bool,
}

impl Mods {
    fn now() -> Self {
        // Whoever runs the tests may be typing meanwhile.
        let held = |k: VIRTUAL_KEY| !cfg!(test) && unsafe { GetKeyState(k.0 as i32) } < 0;
        Self { ctrl: held(VK_CONTROL), shift: held(VK_SHIFT), alt: held(VK_MENU) }
    }

    /// As terminals count them.
    fn bits(self) -> u8 {
        self.shift as u8 | (self.alt as u8) << 1 | (self.ctrl as u8) << 2
    }
}

/// What a key does to a line being written. Returns whether it did something.
fn edit(f: &mut Field, vk: VIRTUAL_KEY, m: Mods) -> bool {
    match vk {
        VK_LEFT => f.go(Go::Left, m.shift),
        VK_RIGHT => f.go(Go::Right, m.shift),
        VK_HOME => f.go(Go::Start, m.shift),
        VK_END => f.go(Go::End, m.shift),
        VK_DELETE => f.delete(),
        VK_BACK if m.ctrl => f.backspace_word(),
        VK_BACK => f.backspace(),
        _ => return false,
    }
    true
}

/// A character for the same line, or one of its shortcuts.
fn write(f: &mut Field, c: char, owner: HWND) {
    match c {
        '\u{1}' => f.select_all(),
        '\u{3}' | '\u{18}' if !f.selected().is_empty() => {
            clipboard::set_text(owner, f.selected());
            if c == '\u{18}' {
                f.cut();
            }
        }
        '\u{16}' => {
            if let Some(t) = clipboard::text() {
                f.insert(t.lines().next().unwrap_or_default());
            }
        }
        c if !c.is_control() => f.insert(c.encode_utf8(&mut [0; 4])),
        _ => {}
    }
}

fn read_config() -> Config {
    let text = std::fs::read_to_string(config_dir().join("config.toml")).unwrap_or_default();
    // Being written, or written wrong: the dock says so.
    Config::parse(&text).unwrap_or_default()
}

fn monitor_info(m: HMONITOR) -> MONITORINFO {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetMonitorInfoW(m, &mut i) };
    i
}

/// Its own picture for the lists of windows.
fn dress(h: HWND, kind: Kind) {
    unsafe {
        let Ok(module) = windows::Win32::System::LibraryLoader::GetModuleHandleW(None) else { return };
        for (which, side) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
            let side = GetSystemMetrics(side);
            let name = windows::core::PCWSTR(kind.icon() as usize as _);
            if let Ok(i) = LoadImageW(Some(module.into()), name, IMAGE_ICON, side, side, LR_SHARED) {
                SendMessageW(h, WM_SETICON, Some(WPARAM(which as usize)), Some(LPARAM(i.0 as isize)));
            }
        }
    }
}

fn sizes_file() -> Option<std::path::PathBuf> {
    Some(crate::sys::local_dir().join("windows.txt"))
}

/// The size the last window of this kind had when it was closed.
fn remembered(kind: Kind) -> Option<(f32, f32)> {
    let text = std::fs::read_to_string(sizes_file()?).ok()?;
    let line = text.lines().find_map(|l| l.strip_prefix(kind.key())?.strip_prefix('='))?;
    let (w, h) = line.split_once('x')?;
    let ok = |v: &str| v.parse::<f32>().ok().filter(|v| (200.0..20_000.0).contains(v));
    Some((ok(w)?, ok(h)?))
}

fn remember(kind: Kind, (w, h): (f32, f32)) {
    let Some(file) = sizes_file() else { return };
    let old = std::fs::read_to_string(&file).unwrap_or_default();
    let others = old.lines().filter(|l| !l.starts_with(kind.key())).map(|l| format!("{l}\n"));
    let text: String = others.chain([format!("{}={}x{}\n", kind.key(), w.round(), h.round())]).collect();
    if text != old {
        let _ = file.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(file, text);
    }
}

/// How a cell is counted from a place in the window.
fn cell_at(at: (f32, f32), body: Rect, cell: (f32, f32), scale: f32) -> (i32, i32) {
    let r = crate::views::terminal::inside(body);
    let (w, h) = cell_px(cell, scale);
    (((at.0 - r.x) * scale / w).floor() as i32, ((at.1 - r.y) * scale / h).floor() as i32)
}
