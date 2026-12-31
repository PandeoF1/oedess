//! The application: owns every surface, reacts to events, and sleeps the rest of the time.

mod actions;
mod desk;
mod displays;
mod events;
mod goings;
mod notices;
mod panes;
mod popups;
mod power;
mod probe;
mod snow;
mod switch;
mod update;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use oedess_core::calendar::Date;
use oedess_core::config::{
    self, Appearance, City, Config, Confirm, DeskIcons, Edge, Glass, GlassMode, Island, Knob, Module, Motion, Screens, Spot, Switch,
    Upgrade, Visibility, Widget,
};
use oedess_core::field::{Field, Go};
use oedess_core::geom::Rect;
use oedess_core::ics;
use oedess_core::outlook::Trouble;
use oedess_core::recent;
use oedess_core::search;
use oedess_core::style::{BarShape, System, Theme};
use oedess_core::sum;
use oedess_core::text::{Lang, S};
use oedess_core::timer::{self, Timer};
use panes::Ground;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::INFINITE;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABN_FULLSCREENAPP, ABN_POSCHANGED};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};

use self::displays::Displays;
use self::probe::{Counts, Probe};
use self::switch::{Switching, Thumb};
use crate::access::Request;
use crate::gfx::Backdrop;
use crate::gfx::icons::IconId;
use crate::live::Live;
use crate::model::*;
use crate::paint::Painter;
use crate::screen::{Place, Screen, Sheet, contains, leads_on, overlap, places};
use crate::sys::apps::{self, Pin, Win, Windows};
use crate::sys::audio::{Audio, Voice, swell};
use crate::sys::desktop::{self, Places};
use crate::sys::files::{self, Work};
use crate::sys::finder::Finder;
use crate::sys::gpu::Gpu;
use crate::sys::helper::{Answer, Ask, Helper, Topic};
use crate::sys::pictures::{Done, Job, Loader, Source};
use crate::sys::player::{Note, Player};
use crate::sys::title::{self, TitleHook};
use crate::sys::tray::Tray;
use crate::sys::weather::{self, Forecast};
use crate::sys::winkey::{self, PHANTOM, WinKey};
use crate::sys::{
    about, agenda, bluetooth, caption, clipboard, commands, config_dir, discord, firefox, heat, helper, look, menus, net, outlook, pads,
    phone, pictures, prism, stats, steam, suite, taskbar, thermometer, wallpaper,
};
use crate::trace;
use crate::ui::{Id, Input, Node, Role, Ui};
use crate::views::bar::BarView;
use crate::views::desk::{Layer, Thing};
use crate::views::dock::{Drag, Landing};
use crate::views::menu::{self, Entry, Space};
use crate::views::probe::ProbeView;
use crate::views::settings::{self, SettingsView, Written};
use crate::views::switcher::Switcher;
use crate::views::tasks::{self, TasksView};
use crate::views::{MARGIN, Reveal, launcher, notices as view_notices, panel, power as view_power};
use crate::window::*;

/// Marks the pictures of the desktop among those the shell is asked for.
const DESK: &str = "desk:";
const HOTKEY_DOCK: usize = 1;
const HOTKEY_BAR: usize = 2;
const HOTKEY_LAUNCHER: usize = 3;
const HOTKEY_WINDOWS: usize = 4;
/// And 6, with Shift.
const HOTKEY_SWITCH: usize = 5;
const HOTKEY_ON_TOP: usize = 7;
const HOTKEY_LIGHTS: usize = 8;
const HOTKEY_TITLE: usize = 9;

enum Content {
    Menu {
        entries: Vec<Entry>,
        armed: Option<usize>,
    },
    Panel(PanelKind),
    Switch(Switcher, Vec<Thumb>),
    /// See `Model::leaving`.
    Power,
}

struct Popup {
    surface: Surface,
    /// Index of the monitor it is on.
    screen: usize,
    content: Content,
    reveal: Reveal,
    /// The action that opened it; doing it again closes it.
    source: Action,
    /// Opened by the pointer that stayed there: it closes when the pointer leaves.
    passing: bool,
}

#[derive(Clone, PartialEq)]
enum Moved {
    Piece(Module),
    /// The icons of a program.
    Program(String),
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
    /// Taking an icon out of the panel behind the arrows.
    Pull {
        surface: isize,
        program: String,
    },
    /// Taking a program from the launcher to the dock. `new`: it was not pinned there.
    Fetch {
        surface: isize,
        screen: usize,
        target: String,
        key: String,
        new: bool,
    },
    /// Moving something along the bar, by its own icon.
    Arrange {
        surface: isize,
        what: Moved,
    },
    /// Moving icons or a widget of the desktop.
    Carry {
        surface: isize,
        /// Where everything was before.
        was: desktop::Places,
    },
    /// Selecting icons with a rectangle. Those that were selected before stay so.
    Band {
        surface: isize,
        kept: Vec<String>,
    },
    /// Pulling the maximised window below down from the bar. `held`: where the pointer holds it, once it has come loose.
    Haul {
        window: isize,
        from: POINT,
        held: Option<(i32, i32)>,
        moved: Instant,
    },
    /// Moving a round button of the control centre. See `Model::held`.
    Tile {
        surface: isize,
    },
    /// Moving the settings window: pointer and window positions at the start.
    Move {
        from: POINT,
        origin: (i32, i32),
    },
}

/// How long the glass stands still for a screenshot.
const SHOT: Duration = Duration::from_secs(4);
/// The settings are read once nobody has touched the file for that long.
const SETTLED: Duration = Duration::from_millis(40);

pub struct App {
    ctl: HWND,
    comp: Composition,
    p: Painter,
    cfg: Config,
    /// Text of the configuration file, comments included.
    cfg_src: String,
    sys: System,
    theme: Theme,
    /// The same in the dark, for what is black whatever the theme.
    night: Theme,
    lang: Lang,
    text_scale: f32,

    /// The main one first. Never empty.
    screens: Vec<Screen>,
    /// The monitor being used: where the last click, or the window in front, was.
    at: usize,

    model: Model,
    windows: Windows,
    wins: Vec<Win>,
    /// Last application window that had the focus: the target of the menus.
    front: isize,
    pins: Vec<Pin>,
    /// Running applications that are not pinned, in order of appearance.
    extras: Vec<String>,
    icons: HashMap<String, Option<IconId>>,
    /// Process name to icon key.
    process_keys: HashMap<String, String>,

    popup: Option<Popup>,
    closing: Vec<Popup>,
    notices: notices::Notices,
    bubbles: Option<notices::Bubbles>,
    settings: Option<(Surface, SettingsView)>,
    tasks: Option<(Surface, TasksView)>,
    probe: Option<(Surface, ProbeView)>,
    probed: Option<Probe>,
    counts: Counts,
    displays: Displays,
    gesture: Gesture,

    /// The Explorer whose taskbar we keep hidden, and the hook that notices it coming back.
    explorer: (u32, HWINEVENTHOOK),
    /// When to check that a new Explorer has honoured our strips, and how often to insist.
    strips_at: Option<Instant>,
    strips_tries: u32,
    /// Explorer has just started: what it grants now may be forgotten by the time it is ready.
    strips_until: Option<Instant>,
    /// When that space last changed.
    strips_calm: Option<Instant>,
    /// Thickness of the bar, side and thickness of the dock, for each monitor, as last asked.
    strips: Vec<[u32; 3]>,
    /// Our own `TaskbarCreated` broadcast is about to reach us.
    echo: bool,
    loader: Loader,
    winkey: Option<WinKey>,
    /// When to go back before the hooks of others.
    winkey_at: Option<Instant>,
    title_hook: Option<TitleHook>,
    /// When to look for a way to read the temperature of the processor again.
    heat_at: Instant,
    /// Java, Python and the like whose window has given its own icon.
    dressed: HashSet<String>,
    audio: Option<Audio>,
    tray: Option<Tray>,
    helper: Option<Helper>,
    /// Looks for files while something is written in the launcher.
    finder: Option<Finder>,
    goings: goings::Goings,
    /// How long the call is said to have lasted.
    lasted: Option<u32>,
    /// Pictures already asked for while the launcher is open.
    asked: std::collections::HashSet<String>,
    /// Months between today and the calendar page on display.
    month: i32,
    /// Wheel movement that has not turned a page yet.
    wheel: f32,
    saver: bool,
    sampler: stats::Sampler,
    gpu: Option<Gpu>,
    /// Where the icons and the widgets of the desktop were put.
    places: Places,
    /// Files came or went.
    files_at: Option<Instant>,
    /// When to read the settings, and how many times that was tried.
    config_at: Option<(Instant, u8)>,
    /// Tells when that happens. Only while we show them.
    desktops: Vec<HANDLE>,
    /// Explorer's icons are hidden, by us.
    icons_hidden: bool,
    /// The last click on one of ours.
    picked_at: Option<(Instant, String)>,
    /// The file that has just been made, to be named as soon as it shows up.
    name_next: Option<String>,
    /// The one that is getting another name, to be selected again under that one.
    picked_later: Option<String>,
    /// Where the desktop was right-clicked: what is made there stays there.
    menu_place: Option<(f32, f32)>,
    /// Explorer, asked where its icons are.
    lying: Option<Receiver<Option<Vec<desktop::Lying>>>>,
    lying_asked: u8,
    player: Option<Player>,
    /// The progress of the track moves on once a second.
    beat_at: Instant,
    /// The sound of that player, and when to look for it again.
    voice: Option<Voice>,
    voice_of: String,
    switching: Option<Switching>,
    /// Our windows pose for the list of Alt+Tab.
    posing: bool,
    voice_at: Instant,
    /// When to listen to it again, and how loud it has been lately.
    pulse_at: Instant,
    loud: f32,
    /// The calendar of the user: where it is read, when to do it again, and what is in it.
    agenda_address: String,
    agenda_at: Option<Instant>,
    agenda: Option<Receiver<Option<Vec<ics::Event>>>>,
    events: Vec<ics::Event>,
    /// The same for the one of Microsoft. Nothing is asked before somebody has signed in.
    outlook: Option<outlook::Job>,
    outlook_at: Option<Instant>,
    outlook_read: Option<Instant>,
    meetings: Vec<ics::Event>,
    /// The day whose events are listed, if not today.
    day: Option<Date>,
    zones: Vec<look::Zone>,
    /// When the bytes of the network were last counted, and how many had come and gone.
    traffic_seen: Option<(Instant, u64, u64)>,
    /// The city asked about, when to ask again, and where the answer will come.
    weather_city: String,
    weather_at: Option<Instant>,
    weather: Option<Receiver<Option<Forecast>>>,
    /// When to look for controllers: they come and go in several steps.
    pads_at: Option<Instant>,
    phone_at: Option<Instant>,
    /// What stands behind the windows we open.
    panes: Vec<panes::Pane>,
    /// The windows behind cannot be captured here.
    blind: bool,
    /// They have been asked, and take their time.
    phones: Option<Receiver<Vec<Phone>>>,
    taskbar_state: Option<u32>,
    location_hook: HWINEVENTHOOK,
    folder: HANDLE,

    last_frame: Instant,
    clock_at: Instant,
    sample_at: Instant,
    refresh_at: Option<Instant>,
    tray_at: Option<Instant>,
    /// When to look at the keyboard layout again: some applications take their time to switch.
    layout_at: Option<Instant>,
    /// Until when the live picture stands still for a screenshot.
    shot_until: Option<Instant>,
    /// The windows of Steam that show what is behind them, and whether in the dark.
    cleared: Vec<(isize, bool)>,
    /// What moves in place of the wallpaper, and when that was looked up. See `wallpaper::films`.
    films: (Vec<RECT>, Instant),
    /// A window has gone inside another one: one of them may start.
    films_at: Option<Instant>,
    /// Our windows are left out of captures.
    hidden: bool,
    seen: Vec<(bool, Option<RECT>)>,
    /// When a notification icon was last clicked.
    tray_click: Option<Instant>,
    /// Windows that have come to the front, the last one first.
    recent: Vec<isize>,
    /// The programs used last, the latest first, and when to write that down.
    recents: Vec<recent::Recent>,
    recents_at: Option<Instant>,
    updates: update::Updates,
    snow: Option<snow::Snowing>,
    /// When what the full screen asks goes ahead by itself.
    leave_at: Option<Instant>,
    /// When Explorer, started again, can be told about the icons it has missed.
    icons_at: Option<Instant>,
    /// See `pass`.
    pass_at: Option<Instant>,
    passing: bool,
    /// When we last asked for the title bar of a window, and how many times in a row it did not last.
    captions: HashMap<isize, (Instant, u8)>,
    save_at: Option<Instant>,
    trim_at: Option<Instant>,
    /// How frosted the glass was when the wallpapers were blurred last.
    frosted: f32,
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

/// Does this window take a whole monitor for itself?
fn fills(h: HWND, screen: &RECT) -> bool {
    unsafe {
        // An animated wallpaper starts as a window like any other, then goes under the icons.
        if GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_CHILD.0 != 0 {
            return false;
        }
        // A maximised window covers everything too when nothing is reserved, but keeps its title bar.
        let framed = GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0 || caption::gone(h);
        // The frame may still be on its way when a window without one already has its new size.
        let mut r = RECT::default();
        let _ = GetWindowRect(h, &mut r);
        (contains(&visible_rect(h), screen) || !framed && contains(&r, screen)) && !(framed && IsZoomed(h).as_bool())
    }
}

/// Without the invisible border that resizable windows have.
fn visible_rect(h: HWND) -> RECT {
    let mut r = RECT::default();
    let size = size_of::<RECT>() as u32;
    unsafe {
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, (&mut r as *mut RECT).cast(), size).is_err() {
            let _ = GetWindowRect(h, &mut r);
        }
    }
    r
}

/// Overlays of recorders and graphics drivers cover everything and let every click through.
fn see_through(h: HWND) -> bool {
    unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0 }
}

/// The wallpaper itself, or the icons on it.
fn is_desktop(h: HWND) -> bool {
    matches!(class_of(h).as_str(), "Progman" | "WorkerW")
}

/// The Start menu of Windows. It belongs to a process that shows nothing else.
fn is_start(h: HWND) -> bool {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    let own = || apps::exe_of(pid).is_some_and(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("StartMenuExperienceHost.exe")));
    class_of(h) == "Windows.UI.Core.CoreWindow" && own()
}

fn class_of(h: HWND) -> String {
    let mut b = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut b) }.max(0) as usize;
    String::from_utf16_lossy(&b[..n])
}

/// Says so, once, if something keeps the loop from ever resting: nothing on the screen would tell.
struct Restless {
    since: Instant,
    times: u32,
    told: bool,
}

impl Restless {
    fn new() -> Self {
        Self { since: Instant::now(), times: 0, told: false }
    }

    fn again(&mut self, what: impl FnOnce() -> String) {
        self.times += 1;
        if self.times == 1 << 14 {
            if !self.told && self.since.elapsed() < Duration::from_secs(2) {
                self.told = true;
                crate::log(&format!("no rest: {}", what()));
            }
            (self.since, self.times) = (Instant::now(), 0);
        }
    }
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
        let cfg_src = match config::upgrade(&cfg_src) {
            Some(new) if std::fs::write(&path, &new).is_ok() => new,
            _ => cfg_src,
        };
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
            night: theme.clone(),
            theme,
            lang,
            text_scale,
            screens: Vec::new(),
            at: 0,
            model: Model { autostart: look::autostart(), config_error, aim: 20, ..Default::default() },
            windows: Windows::default(),
            wins: Vec::new(),
            front: 0,
            pins: Vec::new(),
            extras: Vec::new(),
            icons: HashMap::new(),
            process_keys: HashMap::new(),
            popup: None,
            closing: Vec::new(),
            notices: Default::default(),
            bubbles: None,
            settings: None,
            tasks: None,
            probe: None,
            probed: None,
            counts: Counts::default(),
            displays: Displays::default(),
            gesture: Gesture::None,
            explorer: Default::default(),
            strips_at: None,
            strips_tries: 0,
            strips_until: None,
            strips_calm: None,
            strips: Vec::new(),
            echo: false,
            loader: Loader::new(ctl, WM_LOADED),
            winkey: None,
            winkey_at: None,
            title_hook: None,
            heat_at: Instant::now(),
            dressed: HashSet::new(),
            audio: Audio::new(ctl, WM_AUDIO).ok(),
            tray: None,
            helper: None,
            finder: None,
            goings: Default::default(),
            lasted: None,
            asked: Default::default(),
            month: 0,
            wheel: 0.0,
            saver: false,
            sampler: stats::Sampler::default(),
            gpu: None,
            places: desktop::load_places(),
            files_at: None,
            config_at: None,
            desktops: Vec::new(),
            icons_hidden: false,
            picked_at: None,
            name_next: None,
            picked_later: None,
            menu_place: None,
            lying: None,
            lying_asked: 0,
            player: None,
            beat_at: now,
            voice: None,
            voice_of: String::new(),
            switching: None,
            posing: false,
            voice_at: now,
            pulse_at: now,
            loud: 0.0,
            agenda_address: String::new(),
            agenda_at: None,
            agenda: None,
            events: Vec::new(),
            outlook: None,
            outlook_at: outlook::known().then_some(now),
            outlook_read: None,
            meetings: Vec::new(),
            day: None,
            zones: Vec::new(),
            traffic_seen: None,
            weather_city: String::new(),
            weather_at: None,
            weather: None,
            pads_at: Some(now + Duration::from_secs(1)),
            phone_at: Some(now + Duration::from_secs(2)),
            phones: None,
            panes: Vec::new(),
            blind: false,
            taskbar_state: None,
            location_hook: HWINEVENTHOOK::default(),
            folder: folder.unwrap_or(INVALID_HANDLE_VALUE),
            last_frame: now,
            clock_at: now,
            sample_at: now,
            refresh_at: None,
            tray_at: None,
            layout_at: None,
            shot_until: None,
            films: (wallpaper::films(), now),
            cleared: Vec::new(),
            films_at: None,
            hidden: false,
            seen: Vec::new(),
            tray_click: None,
            captions: HashMap::new(),
            recent: Vec::new(),
            recents: std::fs::read_to_string(popups::recents_file()).map(|t| recent::read(&t)).unwrap_or_default(),
            recents_at: None,
            updates: Default::default(),
            snow: None,
            leave_at: None,
            icons_at: None,
            pass_at: None,
            passing: false,
            save_at: None,
            trim_at: Some(now + Duration::from_secs(3)),
            frosted: 0.0,
            quit: false,
        };
        me.model.outlook = Outlook { offered: outlook::offered(), on: outlook::known(), ..Default::default() };
        me.model.stats.cpu_name = stats::cpu_name();
        if !me.p.gfx.software {
            me.gpu = Gpu::open(me.p.gfx.luid, me.p.gfx.memory);
            me.model.stats.card = me.gpu.as_mut().map(Gpu::sample);
            me.model.stats.card_name = me.p.gfx.name.replace("NVIDIA ", "").replace("AMD ", "").replace("(R)", "").replace("(TM)", "");
        }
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
            let _ = RegisterHotKey(Some(ctl), HOTKEY_LAUNCHER as i32, mods, VK_SPACE.0 as u32);
            let _ = RegisterHotKey(Some(ctl), HOTKEY_ON_TOP as i32, mods, b'T' as u32);
            let _ = RegisterHotKey(Some(ctl), HOTKEY_TITLE as i32, MOD_NOREPEAT, PHANTOM.0 as u32);
            let _ = RegisterHotKey(Some(ctl), HOTKEY_LIGHTS as i32, mods, VK_F10.0 as u32);
            let _ = RegisterHotKey(Some(ctl), HOTKEY_WINDOWS as i32, MOD_WIN | MOD_NOREPEAT, PHANTOM.0 as u32);
            let _ = RegisterHotKey(Some(ctl), HOTKEY_SWITCH as i32, MOD_ALT | MOD_NOREPEAT, PHANTOM.0 as u32);
            let _ = RegisterHotKey(Some(ctl), HOTKEY_SWITCH as i32 + 1, MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, PHANTOM.0 as u32);
        }
        for r in [
            EVENT_SYSTEM_FOREGROUND..=EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_MOVESIZEEND..=EVENT_SYSTEM_MOVESIZEEND,
            EVENT_SYSTEM_MINIMIZESTART..=EVENT_SYSTEM_MINIMIZEEND,
            EVENT_OBJECT_CLOAKED..=EVENT_OBJECT_UNCLOAKED,
            EVENT_OBJECT_PARENTCHANGE..=EVENT_OBJECT_PARENTCHANGE,
        ] {
            hook(r, 0, 0);
        }
        me.follow_explorer();
        me.find_screens();
        suite::speak(me.lang);
        prism::enable(me.cfg.plugins.prism);
        me.model.prism = prism::present();
        me.model.firefox = firefox::present();
        me.model.discord = discord::present();
        me.model.steam = steam::present(me.shade());
        me.load_pins();
        me.refresh();
        me.configure(true)?;
        me.clear_others();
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
            self.icons_at = Some(Instant::now() + taskbar::STARTING + Duration::from_secs(1));
        }
        self.strips_tries = 8;
        self.strips_until = Some(Instant::now() + Duration::from_secs(30));
        self.renew_strips()
    }

    /// The space left to windows has changed, perhaps at our expense.
    fn check_strips(&mut self) {
        // An application that insists on the same place would otherwise start an endless argument.
        if self.strips_at.is_none() {
            if self.strips_calm.is_none_or(|t| t.elapsed() > Duration::from_secs(20)) {
                self.strips_tries = self.strips_tries.max(3);
            }
            self.strips_calm = Some(Instant::now());
            self.strips_at = Some(Instant::now() + Duration::from_millis(700));
        }
    }

    fn renew_strips(&mut self) -> Result<()> {
        if self.taskbar_state.is_some() {
            taskbar::rehide();
        }
        for s in &mut self.screens {
            (s.bar_strip, s.dock_strip) = (None, None);
        }
        // While it is starting, Explorer accepts strips and then forgets them.
        self.strips_at = Some(Instant::now() + Duration::from_secs(2));
        self.configure(false)
    }

    // ---------------------------------------------------------------------------------------------------------- main loop

    pub fn run(mut self) -> Result<()> {
        let (mut heard, mut rounds) = (Restless::new(), Restless::new());
        trace::start();
        loop {
            let mut m = MSG::default();
            // Not all of them, should they never end: the rest of us has to go on. What is left does not let it sleep.
            for _ in 0..256 {
                if !unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
                    break;
                }
                heard.again(|| format!("message {:#x} for a window of class {:?}", m.message, class_of(m.hwnd)));
                unsafe {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            while let Some(e) = next_event() {
                let _t = trace::span(|| match e {
                    Event::Message(WM_WINEVENT, what, _) => format!("window event {what:#x}"),
                    Event::Message(m, ..) => format!("message {m:#x}"),
                    _ => "input".into(),
                });
                self.event(e)?;
            }
            {
                let _t = trace::span(|| "timers".into());
                self.timers()?;
            }
            if self.quit {
                self.save_recents();
                self.end_goings();
                break;
            }
            let more = self.frame()?;
            rounds.again(|| {
                format!("more to draw: {more}, due: {:?}", self.next().map(|(i, t)| (i, t.checked_duration_since(Instant::now()))))
            });
            if more {
                next_frame();
                self.look_at_folders(0);
                continue;
            }
            self.sleep();
        }
        self.light_everything();
        self.restore();
        Ok(())
    }

    /// The next deadline, and which one of them it is.
    fn next(&self) -> Option<(usize, Instant)> {
        let sampling = self.samples().then_some(self.sample_at);
        let beat = self.beats().then_some(self.beat_at);
        [
            Some(self.clock_at),
            self.snow_next(),
            sampling,
            self.refresh_at,
            self.tray_at,
            self.layout_at,
            self.panes.iter().filter_map(panes::Pane::next).min(),
            self.pads_at,
            self.phone_at,
            self.files_at,
            self.weather_at,
            self.agenda_at,
            self.outlook_at,
            self.pulses().then_some(self.pulse_at),
            beat,
            self.shot_until,
            self.films_at,
            self.save_at,
            self.recents_at,
            self.leave_next(),
            self.goings_next(),
            self.updates.next,
            self.updates.away,
            self.updates.arrived,
            self.icons_at,
            self.pass_at,
            self.trim_at,
            self.winkey_at,
            self.strips_at,
            self.notices.next,
            self.notices.veiled,
            self.bubbles_next(),
            self.switching.as_ref().and_then(Switching::next),
            self.probed.as_ref().map(|p| p.at),
            self.config_at.map(|c| c.0),
        ]
        .into_iter()
        .chain(self.screens.iter().flat_map(|s| [s.hide_at, s.call_at, s.live_idle]))
        .enumerate()
        .filter_map(|(i, t)| Some((i, t?)))
        .min_by_key(|t| t.1)
    }

    /// Blocks until a message, a file change or the next deadline. This is where the program spends its life.
    fn sleep(&mut self) {
        let ms = self.next().map_or(INFINITE, |(_, t)| (t.saturating_duration_since(Instant::now()).as_millis() as u32).saturating_add(1));
        self.look_at_folders(ms);
    }

    /// `ms`: for how long, unless there is something to do before. With 0 it does not wait: while things move on the screen, for as
    /// long as it snows maybe, nobody sleeps.
    fn look_at_folders(&mut self, ms: u32) {
        let handles: Vec<HANDLE> =
            std::iter::once(self.folder).chain(self.desktops.iter().copied()).filter(|h| *h != INVALID_HANDLE_VALUE).collect();
        let some = (!handles.is_empty()).then_some(&handles[..]);
        let input = if ms == 0 { Default::default() } else { QS_ALLINPUT };
        let r = unsafe { MsgWaitForMultipleObjectsEx(some, ms, input, MWMO_INPUTAVAILABLE) };
        if let Some(h) = handles.get(r.0.wrapping_sub(WAIT_OBJECT_0.0) as usize) {
            let _ = unsafe { FindNextChangeNotification(*h) };
            if *h == self.folder {
                self.config_at = Some((Instant::now() + SETTLED, 0));
            } else {
                // A copy comes in many small steps.
                self.files_at = Some(Instant::now() + Duration::from_millis(250));
            }
        }
    }

    fn timers(&mut self) -> Result<()> {
        let now = Instant::now();
        let due = |t: Option<Instant>| t.is_some_and(|t| t <= now);
        self.switch_timers(now)?;
        self.probe_again()?;
        if let Some((_, tries)) = self.config_at.take_if(|c| c.0 <= now) {
            self.reload_config(tries);
        }
        if due(self.files_at) {
            self.files_at = None;
            self.read_files();
        }
        if due(self.weather_at) {
            self.ask_weather();
        }
        if due(self.agenda_at) {
            self.agenda_at = None;
            if !self.agenda_address.is_empty() {
                self.agenda = Some(agenda::ask(self.agenda_address.clone(), look::today(), self.ctl, WM_AGENDA));
            }
        }
        if due(self.outlook_at) {
            self.outlook_at = None;
            if self.outlook.is_none() {
                self.outlook = Some(outlook::ask(look::today(), self.ctl, WM_AGENDA));
            }
        }
        if self.pulses() {
            if now >= self.pulse_at {
                self.listen();
            }
        } else if self.model.pulse.take().is_some() {
            self.redraw_bar();
        }
        if now >= self.beat_at && self.beats() {
            self.beat_at = now + Duration::from_secs(1);
            self.screens.iter_mut().filter(|s| !s.widgets_covered).for_each(Screen::redraw_widgets);
            if self.tried() == Some(Widget::Media) {
                self.redraw_settings();
            }
            if self.panel() == Some(PanelKind::Media) {
                self.redraw_popup();
            }
        }
        if now >= self.clock_at {
            (self.model.clock, self.model.utc) = look::time();
            self.clock_at = now + Duration::from_millis(look::next_tick(&self.cfg.bar.time) + 5);
            let (d, t) = look::clock(&self.cfg.bar.date, &self.cfg.bar.time, &self.cfg.language);
            if (&d, &t) != (&self.model.bar.date, &self.model.bar.time) {
                (self.model.bar.date, self.model.bar.time) = (d, t);
                self.redraw_bar();
                self.redraw_desk();
                self.read_calendar();
                self.read_desk();
            }
            self.read_power();
            self.check_trash();
            if !self.model.bar.pads.is_empty() {
                // Their batteries.
                self.pads_at = Some(now);
            }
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
        if due(self.tray_at) {
            self.tray_at = None;
            self.read_tray();
        }
        if due(self.pads_at) {
            self.pads_at = None;
            let pads = pads::list();
            if pads != self.model.bar.pads {
                self.model.bar.pads = pads;
                self.redraw_bar();
                if self.panel() == Some(PanelKind::Pads) {
                    self.fit_popup()?;
                }
            }
        }
        if due(self.pass_at) {
            self.passed()?;
        }
        if due(self.icons_at) {
            self.icons_at = None;
            if let Some(t) = &self.tray {
                self.echo = true;
                t.ask_again();
            }
        }
        self.pane_timers();
        self.notice_timers()?;
        self.leave_timer()?;
        self.goings_timers()?;
        self.update_timers()?;
        // One question at a time.
        if due(self.phone_at) {
            self.phone_at = None;
            if self.phones.is_none() {
                self.model.bar.phone_link = phone::has_link();
                self.phones = Some(phone::ask(self.ctl, WM_PHONE));
            }
        }
        if due(self.layout_at) {
            self.layout_at = None;
            self.read_layout();
        }
        if due(self.shot_until) {
            self.shot_until = None;
            self.covered();
        }
        // Nobody says when one ends. It has kept us awake until then, and whatever wakes us up next will do.
        if due(self.films_at) || self.films.1.elapsed() > Duration::from_secs(2) {
            self.films_at = None;
            let films = wallpaper::films();
            let same = films == self.films.0;
            self.films = (films, now);
            if !same {
                self.covered();
                suite::look();
            }
        }
        for s in self.screens.iter_mut().filter(|s| due(s.live_idle)) {
            s.stop_live();
        }
        // The dock came or went, a menu has finished fading: what is under our glass is no longer the same.
        let docks = self.screens.iter().map(|s| (s.dock_seen(), s.dock_glass()));
        let seen: Vec<_> = docks.chain(self.closing.iter().map(|_| (true, None))).collect();
        if seen != self.seen {
            self.seen = seen;
            self.covered();
        }
        if due(self.strips_at) {
            self.strips_at = None;
            if self.taskbar_state.is_some() {
                taskbar::rehide();
            }
            let gone = self.taskbar_state.is_some();
            if gone && self.strips_tries > 0 && !self.screens.iter().all(Screen::space_is_right) {
                self.strips_tries -= 1;
                self.renew_strips()?;
            } else if self.strips_until.is_some_and(|t| t > now) {
                self.strips_at = Some(now + Duration::from_secs(3));
            }
        }
        if due(self.recents_at) {
            self.save_recents();
        }
        if due(self.save_at) {
            self.save_at = None;
            let _ = std::fs::write(config_dir().join("config.toml"), &self.cfg_src);
            // Told when the setting changed, the other windows have only found the old file.
            suite::reload();
        }
        for s in self.screens.iter_mut().filter(|s| due(s.call_at)) {
            s.call_at = None;
            if s.dock.as_ref().is_some_and(|d| d.input.pointer.is_some()) {
                s.dock_view.shown.target = 1.0;
                s.redraw_dock();
            }
        }
        let open = self.popup.as_ref().map(|p| (p.screen, matches!(p.source, Action::DockMenu(_) | Action::Panel(PanelKind::Launcher))));
        for (i, s) in self.screens.iter_mut().enumerate().filter(|(_, s)| due(s.hide_at)) {
            s.hide_at = None;
            // Leaving the dock, or closing what is open, starts the countdown again.
            let used = open.is_some_and(|(at, dock)| at == i && (dock || s.called))
                || s.bar.iter().chain(&s.dock).any(|f| f.input.pointer.is_some() || f.input.keyboard && f.input.focus.is_some());
            if !used {
                s.hide_dock(self.cfg.dock.visibility);
                if std::mem::take(&mut s.called) {
                    s.show_fixtures();
                }
            }
        }
        if due(self.winkey_at) {
            self.winkey_at = None;
            self.winkey.iter().for_each(WinKey::renew);
            // Again, for one that was slow to hear that it is no longer in front.
            self.clear_others();
        }
        if due(self.trim_at) {
            self.trim_at = None;
            // Not when it closes: it still has to fade away with its pictures on.
            if self.panel() != Some(PanelKind::Launcher) {
                self.forget_programs();
                self.loader.rest();
            }
            self.p.icons.shrink(&self.p.gfx);
            // A game needs this memory more than widgets it hides. Not for any large window: they would be late when it goes.
            for w in self.screens.iter_mut().filter(|s| s.fullscreen && s.widgets_covered).filter_map(|s| s.widgets.as_mut()) {
                match w.nap() {
                    Ok(true) => crate::log("the widgets gave their pictures back"),
                    Ok(false) => {}
                    Err(e) => crate::log(&format!("the widgets keep their memory: {e}")),
                }
            }
            self.p.gfx.trim();
        }
        Ok(())
    }

    /// Widgets are only copied for glass to look at while there is some above.
    fn hold_desktops(&mut self) {
        let windows = self.settings.iter().map(|s| &s.0).chain(self.tasks.iter().map(|t| &t.0)).chain(self.probe.iter().map(|t| &t.0));
        let mut over: Vec<usize> = windows.map(|s| home(&self.screens, &s.screen_rect())).collect();
        over.extend(self.popup.iter().chain(&self.closing).map(|p| p.screen));
        over.extend(self.bubbles.iter().map(|b| b.screen));
        for (i, s) in self.screens.iter_mut().enumerate() {
            let covered = s.widgets_covered;
            let wanted = s.widgets.as_ref().is_some_and(Surface::shown) && !covered && over.contains(&i);
            if let Some(w) = &mut s.widgets {
                w.hold(wanted);
            }
            if !wanted && s.scene.take().is_some() {
                self.panes.iter_mut().for_each(panes::Pane::again);
            }
        }
    }

    /// Draws whatever changed. Returns true while something is moving.
    fn frame(&mut self) -> Result<bool> {
        let now = Instant::now();
        let real = now - self.last_frame;
        self.last_frame = now;
        self.hold_desktops();
        if let (Some(i), Some(p)) = (&mut self.model.bar.island, &self.popup) {
            let solid = self.screens.get(p.screen).map_or(0.0, |s| s.bar_solid.target);
            i.plain = (solid, self.theme.bar_height + self.theme.bar_margin * 0.5);
        }
        // The diagnostics do not count themselves, or they would never see anything else.
        let probe = self.probe.as_ref().map(|p| p.0.hwnd);
        let drawn = self.surfaces().any(|s| Some(s.hwnd) != probe && s.shown() && (s.dirty || s.moving));
        // After a pause the clock has run without us: the first frame must not jump.
        let dt = if real > Duration::from_millis(100) { 1.0 / 60.0 } else { real.as_secs_f32() } * self.cfg.motion.speed;
        let still = match self.cfg.motion.mode {
            Motion::Auto => !self.sys.animations,
            Motion::Full => false,
            Motion::Reduced => true,
        };
        let (theme, lang) = (&self.theme, self.lang);
        // A function rather than a closure: each surface borrows the picture of its own monitor.
        fn env<'a>(theme: &'a Theme, lang: Lang, (dt, still): (f32, bool), backdrop: Option<&'a Backdrop>) -> SurfaceEnv<'a> {
            SurfaceEnv { backdrop, theme, lang, dt, still }
        }
        let pace = (dt, still);
        let mut moving = false;
        let (cfg, model) = (&self.cfg, &self.model);
        let open = self.popup.as_ref().map(|p| (p.screen, &p.source));

        // Monitors whose desktop has changed under some glass.
        let mut fresh = Vec::new();
        let banding = if let Gesture::Band { surface, .. } = self.gesture { surface } else { 0 };
        for (i, s) in self.screens.iter_mut().enumerate() {
            // Glass with a window behind it looks at the captured screen instead of the wallpaper.
            let (wallpaper, live) = (s.wallpaper.as_deref(), s.live_picture.as_ref());
            let pick = |s: &Surface| live.filter(|_| s.live).or(wallpaper);
            let screen = s.at.rect;
            let (alone, on, dock) = (s.alone(), Ground { at: screen, wall: wallpaper }, s.dock_glass());
            let (room, zone, height) = (s.dock_room(theme), s.zone(cfg.bar.ultrawide), s.size().1);
            let fill = &mut s.bar_solid;
            if let Some(s) = s.bar.as_mut().filter(|s| s.shown() && (s.dirty || s.moving)) {
                let picture = pick(s);
                let mut view = BarView {
                    solid: 0.0,
                    left: &cfg.bar.left,
                    center: &cfg.bar.center,
                    right: &cfg.bar.right,
                    height: theme.bar_height,
                    margin: theme.bar_margin,
                    zone,
                    backdrop: picture.map_or(0.1, |b| b.luminance(Rect::new(0.0, 0.0, 1.0, theme.bar_height / height))),
                    open: open.filter(|o| o.0 == i).map(|o| o.1.clone()),
                };
                let w = s.size().0;
                let (part, picture) = if alone {
                    panes::Pane::picture(&mut self.panes, s, panes::grown(s.screen_rect(), s.scale), on, &self.p.gfx, theme.frost)?
                } else {
                    (screen, picture)
                };
                s.paint(&mut self.p, part, env(theme, lang, pace, picture), |ui| {
                    if ui.still {
                        fill.jump(fill.target);
                    }
                    ui.moving |= fill.step(ui.dt);
                    view.solid = fill.value.clamp(0.0, 1.0);
                    view.draw(ui, w, model)
                })?;
                moving |= s.moving;
            }
            let view = &mut s.dock_view;
            if let Some(s) = s.dock.as_mut().filter(|s| s.shown() && (s.dirty || s.moving)) {
                let (part, picture) = match dock.filter(|_| alone) {
                    Some(r) => panes::Pane::picture(&mut self.panes, s, panes::grown(r, s.scale), on, &self.p.gfx, theme.frost)?,
                    None => (screen, pick(s)),
                };
                let size = s.size();
                let labels = cfg.dock.labels && open.is_none();
                s.paint(&mut self.p, part, env(theme, lang, pace, picture), |ui| view.draw(ui, size, room, labels, model))?;
                moving |= s.moving;
                // Only the visible dock may catch the mouse; the rest of the surface is empty space over other windows.
                s.clip_all(&view.catch_area(size, cfg.dock.visibility, s.moving));
            }
            let covered = s.widgets_covered;
            let held = s.widgets.as_ref().is_some_and(|w| w.hwnd.0 as isize == banding);
            let (had, pulled) = (s.desk.band.is_some(), s.desk.advance(dt, still, held));
            // The other monitors only have something to draw on as long as it is there. See `wake_desks`.
            if had
                && s.desk.band.is_none()
                && !s.at.primary
                && s.desk.empty()
                && let Some(w) = &mut s.widgets
            {
                w.wake(&self.p.gfx, false)?;
            }
            let whole = ((screen.right - screen.left) as f32, (screen.bottom - screen.top) as f32);
            let (view, scene) = (&s.desk, &mut s.scene);
            if let Some(s) = s.widgets.as_mut().filter(|s| !covered && (s.dirty || s.moving)) {
                let e = env(theme, lang, pace, wallpaper);
                let mut held = |ui: &mut Ui| view.draw(ui, model, Layer::Held);
                match view.floating().filter(|_| wallpaper.is_some() && s.picture.target > 0.0) {
                    Some(r) => s.paint_over(&mut self.p, screen, e, |ui| view.draw(ui, model, Layer::Lying), Some((r, &mut held)))?,
                    None => s.paint(&mut self.p, screen, e, |ui| {
                        view.draw(ui, model, Layer::Lying);
                        held(ui)
                    })?,
                }
                s.moving |= pulled;
                moving |= s.moving;
                if view.carry.is_some() || cfg.desktop.icons != DeskIcons::Windows {
                    s.clip_all(&[Rect::new(0.0, 0.0, s.size().0, s.size().1)]);
                } else {
                    s.clip_all(&view.region());
                }
                if let (Some(kept), Some(below)) = (&s.kept, wallpaper) {
                    if scene.is_none() {
                        *scene = Some(Backdrop::like(&self.p.gfx, below)?);
                    }
                    if let Some(b) = scene {
                        b.compose(&self.p.gfx, below, kept, whole, theme.frost, Rect::new(0.0, 0.0, 1.0, 1.0))?;
                    }
                    fresh.push(i);
                }
            }
        }
        if !fresh.is_empty() {
            self.panes.iter_mut().for_each(panes::Pane::again);
            for s in
                [self.settings.as_mut().map(|s| &mut s.0), self.tasks.as_mut().map(|t| &mut t.0), self.probe.as_mut().map(|t| &mut t.0)]
            {
                s.into_iter().for_each(|s| s.dirty = true);
            }
            for p in self.popup.iter_mut().chain(&mut self.closing).filter(|p| !p.surface.live && fresh.contains(&p.screen)) {
                p.surface.dirty = true;
            }
            for b in self.bubbles.iter_mut().filter(|b| !b.surface.live && fresh.contains(&b.screen)) {
                b.surface.dirty = true;
            }
        }

        let posing = self.posing;
        if let Some((s, view)) = self.settings.as_mut().filter(|(s, _)| s.dirty || s.moving) {
            let on = &self.screens[home(&self.screens, &s.screen_rect())];
            let (part, picture) = panes::Pane::posed(&mut self.panes, posing, s, Ground::of(on), &self.p.gfx, theme.frost)?;
            s.paint(&mut self.p, part, env(theme, lang, pace, picture), |ui| view.draw(ui, cfg, model))?;
            moving |= s.moving;
        }

        if let Some((s, view)) = self.tasks.as_mut().filter(|(s, _)| s.dirty || s.moving) {
            let on = &self.screens[home(&self.screens, &s.screen_rect())];
            let (part, picture) = panes::Pane::posed(&mut self.panes, posing, s, Ground::of(on), &self.p.gfx, theme.frost)?;
            s.paint(&mut self.p, part, env(theme, lang, pace, picture), |ui| view.draw(ui, model))?;
            moving |= s.moving;
        }

        if let Some((s, view)) = self.probe.as_mut().filter(|(s, _)| s.dirty || s.moving) {
            let on = &self.screens[home(&self.screens, &s.screen_rect())];
            let (part, picture) = panes::Pane::posed(&mut self.panes, posing, s, Ground::of(on), &self.p.gfx, theme.frost)?;
            s.paint(&mut self.p, part, env(theme, lang, pace, picture), |ui| view.draw(ui))?;
            moving |= s.moving;
        }

        for p in self.popup.iter_mut().chain(&mut self.closing).filter(|p| p.surface.dirty || p.surface.moving) {
            let size = p.surface.size();
            let (reveal, content) = (&mut p.reveal, &p.content);
            let on = &self.screens[p.screen];
            let (part, picture) = match on.live_picture.as_ref().filter(|_| p.surface.live) {
                Some(b) => (on.at.rect, Some(b)),
                None => {
                    let whole = p.surface.screen_rect();
                    panes::Pane::picture(&mut self.panes, &p.surface, whole, Ground::of(on), &self.p.gfx, theme.frost)?
                }
            };
            // Black, or the cover: white is written on both.
            let dark = matches!(content, Content::Panel(PanelKind::Media)) && model.bar.island.is_some_and(|i| i.open != Island::Glass);
            // The full screen is dark whatever the theme: it is the computer going out.
            let theme = if dark || matches!(content, Content::Power) { &self.night } else { theme };
            p.surface.paint(&mut self.p, part, env(theme, lang, pace, picture), |ui| match content {
                Content::Menu { entries, armed } => menu::draw(ui, reveal, size, entries, *armed),
                Content::Panel(kind) => panel::draw(ui, reveal, size, *kind, model),
                Content::Switch(list, _) => list.draw(ui, reveal),
                Content::Power => {
                    if let Some(l) = &model.leaving {
                        view_power::draw(ui, reveal, size, l);
                    }
                }
            })?;
            moving |= p.surface.moving;
        }
        if let Some(b) = self.bubbles.as_mut().filter(|b| b.surface.dirty || b.surface.moving) {
            let on = &self.screens[b.screen];
            let (part, picture) = match on.live_picture.as_ref().filter(|_| b.surface.live) {
                Some(l) => (on.at.rect, Some(l)),
                None => {
                    let whole = b.surface.screen_rect();
                    panes::Pane::picture(&mut self.panes, &b.surface, whole, Ground::of(on), &self.p.gfx, theme.frost)?
                }
            };
            let list = &mut b.list;
            b.surface.paint(&mut self.p, part, env(theme, lang, pace, picture), |ui| view_notices::draw(ui, list))?;
            moving |= b.surface.moving;
        }
        self.closing.retain(|p| !p.reveal.closed());
        if self.settings.as_ref().is_some_and(|(_, v)| v.reveal.closed()) {
            self.settings = None;
            self.feed();
        }
        if self.tasks.as_ref().is_some_and(|(_, v)| v.reveal.closed()) {
            self.tasks = None;
            self.model.tasks = Vec::new();
            self.forget_processes();
        }
        if self.probe.as_ref().is_some_and(|(_, v)| v.reveal.closed()) {
            (self.probe, self.probed) = (None, None);
        }
        if drawn {
            let took = now.elapsed().as_secs_f32();
            self.counts.frames += 1;
            self.counts.busy += took;
            self.counts.worst = self.counts.worst.max(took);
        }

        if moving {
            self.trim_at = Some(now + Duration::from_secs(5));
        }
        Ok(moving | self.let_it_snow()?)
    }

    // ------------------------------------------------------------------------------------------------------ configuration

    /// Matches the list of screens with the monitors that are really there. Returns true if anything changed.
    fn find_screens(&mut self) -> bool {
        let mut now = places();
        if now.is_empty() {
            // For a moment, while they are being plugged or when everybody has gone to sleep, there may be none at all.
            if !self.screens.is_empty() {
                return false;
            }
            let rect = RECT { right: 1280, bottom: 720, ..Default::default() };
            now.push(Place { monitor: 0, rect, scale: 1.0, primary: true });
        }
        if self.screens.iter().map(|s| s.at).eq(now.iter().copied()) {
            return false;
        }
        let mut old = std::mem::take(&mut self.screens);
        for at in now {
            // Keep the surfaces of a monitor that only moved or changed its resolution.
            let mut s = match old.iter().position(|o| o.at.monitor == at.monitor) {
                Some(i) => old.swap_remove(i),
                None => Screen::new(at),
            };
            s.at = at;
            s.id = crate::sys::displays::identity(at.monitor);
            s.stop_live();
            self.screens.push(s);
        }
        helper::warm(self.screens.iter().map(|s| s.at.monitor).collect());
        self.at = 0;
        true
    }

    /// The monitor that holds the window in front.
    fn here(&self) -> usize {
        let h = HWND(self.front as _);
        if unsafe { IsWindow(Some(h)) }.as_bool() { home(&self.screens, &visible_rect(h)) } else { 0 }
    }

    /// The monitor a surface of ours is on.
    fn screen_of(&self, h: isize) -> Option<usize> {
        let is = |s: &Surface| s.hwnd.0 as isize == h;
        if let Some(p) = self.popup.as_ref().filter(|p| is(&p.surface)) {
            return Some(p.screen);
        }
        let windows = self.settings.iter().map(|s| &s.0).chain(self.tasks.iter().map(|t| &t.0)).chain(self.probe.iter().map(|t| &t.0));
        if let Some(s) = windows.into_iter().find(|s| is(s)) {
            return Some(home(&self.screens, &s.screen_rect()));
        }
        self.screens.iter().position(|s| [&s.bar, &s.dock, &s.widgets].into_iter().flatten().any(is))
    }

    /// Whether it is somewhere to be seen: on the desktop, or on the page of the settings where one is trying it.
    fn widget(&self, w: Widget) -> bool {
        self.cfg.widgets.enabled && self.cfg.widgets.items.contains(&w) || self.tried() == Some(w)
    }

    fn tried(&self) -> Option<Widget> {
        self.settings.as_ref().filter(|(_, v)| v.tab == Tab::Widgets).map(|(_, v)| v.widget)
    }

    fn load(&mut self, jobs: Vec<Job>) {
        if !jobs.is_empty() {
            self.loader.load(jobs);
            self.trim_at.get_or_insert(Instant::now() + Duration::from_secs(3));
        }
    }

    /// After a change of the settings. Most of them have nothing to do with it.
    fn blur_again(&mut self) -> Result<()> {
        let frost = self.theme.frost;
        if std::mem::replace(&mut self.frosted, frost) == frost {
            return Ok(());
        }
        let mut done: Vec<*const Backdrop> = Vec::new();
        for s in &self.screens {
            // Monitors that show the same picture share it.
            if let Some(b) = s.wallpaper.as_ref().filter(|b| !done.contains(&Rc::as_ptr(b))) {
                done.push(Rc::as_ptr(b));
                b.blur(&self.p.gfx, frost, Rect::new(0.0, 0.0, 1.0, 1.0))?;
            }
            // Behind it, maybe nothing moves: no new picture would come to show the difference.
            if let Some(b) = &s.live_picture {
                for a in &s.live_areas {
                    b.blur(&self.p.gfx, frost, s.share(a))?;
                }
            }
        }
        Ok(())
    }

    fn load_wallpapers(&mut self) {
        self.frosted = self.theme.frost;
        let mut wanted: Vec<(Source, Vec<isize>)> = Vec::new();
        for s in &self.screens {
            let (w, h) = s.size_px();
            let source = wallpaper::source(s.at.rect, Backdrop::resolution((w as u32, h as u32)));
            match wanted.iter_mut().find(|w| w.0 == source) {
                Some(w) => w.1.push(s.at.monitor),
                None => wanted.push((source, vec![s.at.monitor])),
            }
        }
        self.load(wanted.into_iter().map(|(source, screens)| Job::Wallpaper { source, screens }).collect());
    }

    /// Brings every surface and service in line with the configuration. Safe to call at any time.
    fn resolve_theme(&mut self) {
        self.theme = Theme::resolve(&self.cfg, &self.sys);
        self.night = Theme::resolve(&Config { appearance: Appearance::Dark, ..self.cfg.clone() }, &self.sys);
    }

    /// What our theme for Steam takes from ours.
    fn shade(&self) -> steam::Shade {
        steam::Shade { dark: self.theme.dark, accent: self.theme.accent }
    }

    fn configure(&mut self, wallpaper: bool) -> Result<()> {
        self.resolve_theme();
        self.model.bar.island = self.cfg.bar.center.contains(&Module::Media).then(|| Isle::of(&self.cfg.bar));
        self.model.bar.counts = self.cfg.bar.enabled && self.model.bar.island.is_some();
        self.lang = Lang::pick(&self.cfg.language, &look::language());
        if suite::language() != self.lang {
            suite::speak(self.lang);
            self.windows.forget();
        }
        // The other windows of ours look the same.
        suite::reload();
        self.refresh_at = Some(Instant::now());
        self.model.dark = self.theme.dark;
        if self.model.steam == Some(steam::State::On) {
            self.model.steam = steam::present(self.shade());
        }
        self.watch_updates();
        self.watch_goings();
        self.model.tiles.clone_from(&self.cfg.control.tiles);
        (self.model.launcher.finds, self.model.launcher.web) = (self.cfg.launcher.files, self.cfg.launcher.web);
        self.model.looks.clone_from(&self.cfg.widgets.looks);
        (self.model.launcher.buttons, self.model.launcher.commands) = (self.cfg.launcher.buttons, self.cfg.launcher.commands);
        self.read_calendar();
        if self.widget(Widget::System) {
            self.model.about.disk = about::disk();
        }
        if wallpaper {
            self.load_wallpapers();
        } else {
            self.blur_again()?;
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

        let (t, cfg, gfx) = (&self.theme, &self.cfg, &self.p.gfx);
        for s in &mut self.screens {
            let on = |w: Screens| w == Screens::All || s.at.primary;
            let (bar, dock, desk) = (cfg.bar.enabled && on(cfg.bar.screens), cfg.dock.enabled && on(cfg.dock.screens), s.at.primary);
            let (r, k) = (s.at.rect, s.at.scale);
            let sw = r.right - r.left;

            // Menu bar
            if bar {
                let below = if t.bar_shape == BarShape::Clear { 10.0 } else { 24.0 };
                let at = [r.left, r.top, sw, s.px(t.bar_height + t.bar_margin + below)];
                if s.bar.is_none() {
                    s.bar = Some(Surface::new(gfx, &self.comp, S::MenuBar.get(self.lang), Level::Fixture, at, k)?);
                }
                let thick = s.px(t.bar_height + t.bar_margin);
                let b = s.bar.as_mut().unwrap();
                b.scale = k;
                b.place(at)?;
                let foot = if t.bar_shape == BarShape::Clear { 0.0 } else { 14.0 };
                b.clip(Rect::new(0.0, 0.0, sw as f32 / k, t.bar_height + t.bar_margin + foot));
                s.bar_strip.get_or_insert_with(|| taskbar::Strip::new(b.hwnd, ABE_TOP)).reserve(r, thick);
            } else {
                (s.bar_strip, s.bar) = (None, None);
            }

            // Dock
            if dock {
                if s.dock.is_none() {
                    let at = [r.left, r.bottom - 1, 1, 1];
                    let d = Surface::new(gfx, &self.comp, S::Dock.get(self.lang), Level::Fixture, at, k)?;
                    d.accept_files();
                    s.dock = Some(d);
                    s.dock_view.sync(&self.model.dock, true);
                }
                s.place_dock(t, self.model.dock.len())?;
                let edge = match t.dock_edge {
                    Edge::Bottom => ABE_BOTTOM,
                    Edge::Left => ABE_LEFT,
                    Edge::Right => ABE_RIGHT,
                };
                if s.dock_strip.as_ref().is_some_and(|s| s.edge() != edge) {
                    s.dock_strip = None;
                }
                if cfg.dock.visibility == Visibility::Always {
                    let thick = s.px(dock_thickness(t));
                    let hwnd = s.dock.as_ref().unwrap().hwnd;
                    s.dock_strip.get_or_insert_with(|| taskbar::Strip::new(hwnd, edge)).reserve(r, thick);
                } else {
                    s.dock_strip = None;
                }
                s.dock_view.shown.target = !s.hides(cfg.dock.visibility) as u8 as f32;
            } else {
                (s.dock_strip, s.dock) = (None, None);
            }

            // Desktop
            // Once Explorer shows nothing any more, the whole desktop is ours, on every monitor.
            let ours = cfg.desktop.icons != DeskIcons::Windows;
            if ours || desk && cfg.widgets.enabled {
                // A window that covers all of a monitor passes for a game: Wallpaper Engine and its kind would stand still for it. This one
                // covers neither the monitor nor what the dock leaves of it, whichever edge that is on.
                let at = [r.left, r.top, sw - SHY, r.bottom - r.top - SHY];
                let level = if desk { Level::Desktop } else { Level::Bare };
                if desk && s.widgets.as_ref().is_some_and(Surface::bare) {
                    s.widgets = None;
                }
                if s.widgets.is_none() {
                    let w = Surface::new(gfx, &self.comp, S::WidgetsLabel.get(self.lang), level, at, k)?;
                    if ours {
                        w.accept_files();
                    }
                    w.raise(false);
                    s.widgets = Some(w);
                }
                let w = s.widgets.as_mut().unwrap();
                w.scale = k;
                w.place(at)?;
            } else {
                s.widgets = None;
            }
        }
        self.watch_desktop();
        self.watch_notices();
        self.watch_snow()?;
        self.arrange_desk();
        self.feed();
        // Now and then Explorer loses a strip that replaces another one. Look again in a moment.
        let thick = |s: &Option<taskbar::Strip>| s.as_ref().map_or(0, |s| s.thickness as u32);
        let strips =
            self.screens.iter().map(|s| [thick(&s.bar_strip), s.dock_strip.as_ref().map_or(0, |s| s.edge()), thick(&s.dock_strip)]);
        let strips: Vec<_> = strips.collect();
        if strips != self.strips {
            self.strips = strips;
            self.strips_tries = 3;
            self.strips_at = Some(Instant::now() + Duration::from_millis(700));
        }

        let (tap, shots) = (self.cfg.launcher.windows_key, self.may_live() && self.cfg.glass.screenshots);
        self.model.motionless = !self.sys.animations;
        self.model.stats.heat_shown = [self.cfg.monitor.cpu_temperature, self.cfg.monitor.gpu_temperature];
        let switch = self.cfg.apps.switcher;
        let folders = self.cfg.apps.files;
        winkey::listen(self.ctl, tap, shots, switch, folders);
        let any = tap || shots || switch || folders;
        if any != self.winkey.is_some() {
            self.winkey = if any { WinKey::start() } else { None };
        }

        self.watch_titles();

        // Notification icons
        let wanted = self.cfg.bar.enabled
            && [&self.cfg.bar.left, &self.cfg.bar.center, &self.cfg.bar.right].iter().any(|m| m.contains(&Module::Tray));
        if wanted != self.tray.is_some() {
            self.tray = if wanted { Tray::new(self.ctl, WM_TRAY).ok() } else { None };
            self.echo = self.tray.is_some();
            for id in self.model.bar.tray.drain(..).filter_map(|t| t.icon) {
                self.p.icons.remove(id);
            }
        }
        self.read_tray();

        self.blind = false;
        self.panes_again();
        for s in &mut self.screens {
            s.live_failed = false;
        }
        let hidden = self.hidden;
        for s in self.surfaces() {
            s.exclude_from_capture(hidden);
            s.dirty = true;
        }
        self.screens.iter_mut().for_each(Screen::show_fixtures);
        self.covered();
        Ok(())
    }

    /// Whether windows behind our glass may be refracted, rather than blurred by the system.
    fn may_live(&self) -> bool {
        // Without a graphics card, or while saving the battery, it would cost more than it is worth.
        let able = !self.p.gfx.software || std::env::var_os("OEDESS_LIVE").is_some();
        self.cfg.glass.mode == GlassMode::Live && !self.saver && self.theme.dock.tint.a < 1.0 && able
    }

    /// With our theme on, Firefox, Discord and Steam stay made of glass behind other windows. The last one has to be made so first.
    fn clear_others(&mut self) {
        self.clear_steam();
        let ours = [
            (self.model.firefox == Some(firefox::State::On), "\\firefox.exe"),
            (self.model.discord == Some(discord::State::On), "\\discord.exe"),
            (self.model.steam == Some(steam::State::On), steam::KEY),
        ];
        if !ours.iter().any(|o| o.0) || self.saver {
            return;
        }
        let front = unsafe { GetForegroundWindow() }.0 as isize;
        let behind = self.wins.iter().filter(|w| w.hwnd != front && ours.iter().any(|o| o.0 && w.key.ends_with(o.1)));
        behind.for_each(|w| firefox::keep_clear(w.hwnd));
    }

    fn clear_steam(&mut self) {
        let all: Vec<isize> = self.wins.iter().filter(|w| w.key.ends_with(steam::KEY)).map(|w| w.hwnd).collect();
        self.cleared.retain(|c| all.contains(&c.0));
        let dark = self.theme.dark;
        let new: Vec<isize> = all.into_iter().filter(|w| !self.cleared.contains(&(*w, dark))).collect();
        if new.is_empty() {
            return;
        }
        // Our theme may have been chosen over there since.
        self.model.steam = steam::present(self.shade());
        if self.model.steam == Some(steam::State::On) {
            for w in new {
                steam::clear(w, dark);
                self.cleared.retain(|c| c.0 != w);
                self.cleared.push((w, dark));
            }
        }
    }

    /// A screenshot is being taken. Our glass must be on it: the live picture freezes while we are visible to captures.
    fn photograph(&mut self) {
        self.shot_until = Some(Instant::now() + SHOT);
        self.covered();
    }

    /// Something of ours opens. The screenshot was taken well before: it would only get the grey blur of the system.
    fn photographed(&mut self) {
        if self.shot_until.is_some_and(|t| t.saturating_duration_since(Instant::now()) + Duration::from_millis(700) < SHOT) {
            self.shot_until = None;
        }
    }

    fn surfaces(&mut self) -> impl Iterator<Item = &mut Surface> {
        self.screens
            .iter_mut()
            .flat_map(Screen::fixtures)
            .chain(self.settings.iter_mut().map(|s| &mut s.0))
            .chain(self.tasks.iter_mut().map(|t| &mut t.0))
            .chain(self.probe.iter_mut().map(|t| &mut t.0))
            .chain(self.popup.iter_mut().chain(&mut self.closing).map(|p| &mut p.surface))
            .chain(self.bubbles.iter_mut().map(|b| &mut b.surface))
    }

    fn read_calendar(&mut self) {
        let c = &mut self.model.calendar;
        *c = look::calendar(&self.cfg.language, self.month, self.day);
        let all = || self.events.iter().chain(&self.meetings);
        if all().next().is_some() {
            c.busy = c.shown.page(c.first).filter(|d| all().any(|e| e.on(*d))).collect();
            c.list = ics::on(all(), c.picked).into_iter().cloned().collect();
        }
    }

    /// Many programs empty a file before they write it, and let nobody read it meanwhile. Windows speaks of the first of these steps,
    /// and not always of the last one.
    fn reload_config(&mut self, tries: u8) {
        let src = std::fs::read_to_string(config_dir().join("config.toml"));
        if src.as_ref().map_or(true, String::is_empty) && tries < 8 {
            self.config_at = Some((Instant::now() + 3 * SETTLED, tries + 1));
            return;
        }
        let Ok(src) = src else { return };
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
        let _t = trace::span(|| "settings".into());
        let old = std::mem::replace(&mut self.cfg, c);
        if old.font != self.cfg.font {
            self.new_atlas();
        }
        if old.dock.pinned != self.cfg.dock.pinned {
            self.load_pins();
        }
        if old.plugins != self.cfg.plugins {
            prism::enable(self.cfg.plugins.prism);
            self.windows.forget();
        }
        if !self.cfg.launcher.recent {
            self.forget_recents();
        }
        self.model.disable = self.cfg.displays.disable;
        self.model.tiles.clone_from(&self.cfg.control.tiles);
        // A slider moves these sixty times a second, and nothing has to be put anywhere else for them.
        let rest = |c: &Config| Config {
            snow: Default::default(),
            control: Default::default(),
            power: Default::default(),
            updates: Default::default(),
            glass: Glass { mode: c.glass.mode, screenshots: c.glass.screenshots, ..Default::default() },
            ..c.clone()
        };
        if rest(&old) == rest(&self.cfg) {
            if old.glass != self.cfg.glass {
                self.resolve_theme();
                // The other windows of ours look the same.
                suite::reload();
                if let Err(e) = self.blur_again() {
                    crate::log(&format!("the glass: {e}"));
                }
                self.panes_again();
                self.surfaces().for_each(|s| s.dirty = true);
            }
            self.watch_updates();
            if let Err(e) = self.watch_snow() {
                crate::log(&format!("it cannot snow: {e}"));
            }
            self.redraw_settings();
            return;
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
            Setting::Whole(n) => i64::from(n).into(),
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
                // Not put off by the next one: the terminals and folders follow a slider while it moves.
                self.save_at.get_or_insert(Instant::now() + Duration::from_millis(350));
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
        // The settings have nothing new to tell the dock, which would only find out when some window changes.
        self.refresh();
    }

    /// Writes the arrangement of the bar down.
    fn save_bar(&mut self) {
        let list = |l: &[Module]| -> toml_edit::Value { l.iter().map(|m| m.key()).collect::<toml_edit::Array>().into() };
        let b = &self.cfg.bar;
        let order: toml_edit::Array = b.order.iter().map(String::as_str).collect();
        let all = [
            ("bar.left", list(&b.left)),
            ("bar.center", list(&b.center)),
            ("bar.right", list(&b.right)),
            ("bar.order", order.into()),
            ("version", (config::VERSION as i64).into()),
        ];
        self.edit(|src| all.iter().try_fold(src.to_owned(), |s, (path, v)| config::edit(&s, path, Some(v.clone()))));
    }

    // ------------------------------------------------------------------------------------------------------------- desktop

    /// Takes the icons over from Explorer, or gives them back.
    fn watch_desktop(&mut self) {
        let hide = self.cfg.desktop.icons != DeskIcons::Windows;
        if hide {
            desktop::hide_explorers();
        } else if self.icons_hidden {
            desktop::show_explorers();
        }
        self.icons_hidden = hide;
        let wanted = self.cfg.desktop.icons == DeskIcons::Own;
        if wanted == !self.desktops.is_empty() {
            return;
        }
        if wanted {
            let what = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME;
            let watch = |f: &PathBuf| unsafe { FindFirstChangeNotificationW(&HSTRING::from(f.as_path()), false, what) }.ok();
            self.desktops = desktop::folders().iter().filter_map(watch).collect();
            self.files_at = Some(Instant::now());
        } else {
            for h in self.desktops.drain(..) {
                let _ = unsafe { FindCloseChangeNotification(h) };
            }
            self.model.files.clear();
            self.model.picked.clear();
            self.model.naming = None;
            for (_, id) in self.model.desk_icons.drain() {
                self.p.icons.remove(id);
            }
        }
    }

    fn read_files(&mut self) {
        let files = desktop::files();
        if files == self.model.files && (self.lying_asked == 0 || self.places.taken) {
            return;
        }
        let gone: Vec<String> = self.model.desk_icons.keys().filter(|k| !files.iter().any(|f| f.path == **k)).cloned().collect();
        for k in gone {
            if let Some(id) = self.model.desk_icons.remove(&k) {
                self.p.icons.remove(id);
            }
        }
        let new = files.iter().filter(|f| !self.model.files.contains(f));
        let jobs = new.map(|f| Job::Icon { key: format!("{DESK}{}", f.path), target: f.path.clone() }).collect();
        self.model.files = files;
        let there = |p: &String| self.model.files.iter().any(|f| f.path == *p);
        self.model.picked.retain(there);
        if self.model.naming.as_ref().is_some_and(|n| !there(&n.0)) {
            self.model.naming = None;
        }
        let named = self.name_next.take_if(|n| there(n));
        self.model.picked.extend(self.picked_later.take_if(|n| there(n)));
        self.load(jobs);
        self.arrange_desk();
        if let Some(path) = named {
            self.model.picked = vec![path];
            self.name_file();
        }
    }

    fn arrange_desk(&mut self) {
        let whole = self.cfg.desktop.icons != DeskIcons::Windows;
        // On which monitor each file is, and where. Those of a monitor that is not there come to the main one meanwhile.
        let main = self.screens.iter().position(|s| s.at.primary).unwrap_or(0);
        let put = |(k, p): (&String, &desktop::Put)| match desk::home_of(&self.screens, p) {
            Some(i) if self.screens[i].widgets.is_some() => (k.clone(), (i, p.at)),
            _ => (k.clone(), (main, None)),
        };
        let homes: HashMap<String, (usize, Option<(f32, f32)>)> = self.places.of.iter().map(put).collect();
        for (n, s) in self.screens.iter_mut().enumerate().filter(|(_, s)| s.widgets.is_some()) {
            let area = s.free_area(&self.theme);
            let items: &[Widget] = if self.cfg.widgets.enabled && s.at.primary { &self.cfg.widgets.items } else { &[] };
            let here = |key: &str| {
                let (i, at) = homes.get(key).copied().unwrap_or((main, None));
                (i == n).then_some(at)
            };
            s.desk.arrange(items, &self.model.files, &here, area);
            // Before it is ever shown: it covers the whole monitor, and would take clicks that are not for us.
            if let Some(w) = &mut s.widgets {
                let (sw, sh) = w.size();
                w.clip_all(&if whole { vec![Rect::new(0.0, 0.0, sw, sh)] } else { s.desk.region() });
            }
            s.redraw_widgets();
        }
        self.wake_desks();
        // Where they were before us, once. While Windows starts, Explorer may have nothing to say yet.
        let due = !self.places.taken && self.lying.is_none() && self.lying_asked < 5;
        if due && self.screens.len() > 1 && !self.model.files.is_empty() {
            self.lying_asked += 1;
            self.lying = Some(desktop::ask_explorer(self.ctl, WM_EXPLORER));
        }
    }

    /// Goes and gets what the widgets show, and nothing that none of them does.
    fn feed(&mut self) {
        let media = |m: &[Module]| m.contains(&Module::Media);
        let b = &self.cfg.bar;
        let wanted = b.enabled && (media(&b.left) || media(&b.center) || media(&b.right)) || self.widget(Widget::Media);
        if wanted != self.player.is_some() {
            self.player = wanted.then(|| Player::start(self.ctl, WM_PLAYER));
            if !wanted {
                let gone = self.model.playing.take().into_iter().chain(self.model.others.drain(..));
                gone.filter_map(|p| p.cover).for_each(|id| self.p.icons.remove(id));
            }
        }
        let address = self.cfg.calendar.address.trim();
        if address != self.agenda_address {
            self.agenda_address = address.to_owned();
            (self.agenda, self.events, self.model.agenda) = (None, Vec::new(), Agenda { linked: !address.is_empty(), failed: false });
            self.agenda_at = self.model.agenda.linked.then(Instant::now);
            self.read_calendar();
        }
        let world = self.widget(Widget::World);
        self.zones = look::zones(if world { &self.cfg.widgets.cities[..self.cfg.widgets.cities.len().min(4)] } else { &[] });
        self.read_desk();
        let city = if self.widget(Widget::Weather) || self.widget(Widget::Sun) { self.cfg.weather.city.trim() } else { "" };
        if city != self.weather_city {
            self.weather_city = city.to_owned();
            (self.model.weather, self.model.weather_failed, self.weather) = (None, false, None);
            self.weather_at = (!city.is_empty()).then(Instant::now);
        }
    }

    /// What the widgets show and that changes slowly.
    fn read_desk(&mut self) {
        self.model.world = look::world(&self.zones, self.lang);
        if self.widget(Widget::System) {
            self.model.about.disk = about::disk();
        }
        self.model.drives = if self.widget(Widget::Disks) { about::drives() } else { Vec::new() };
    }

    /// How much went through the network since the last sample.
    fn read_traffic(&mut self) {
        if !self.widget(Widget::Network) {
            self.traffic_seen = None;
            return;
        }
        let now = Instant::now();
        let Some(d) = net::details() else { return };
        if let Some((at, received, sent)) = self.traffic_seen.replace((now, d.received, d.sent)) {
            let t = (now - at).as_secs_f32().max(0.1);
            let s = &mut self.model.flow;
            (s.down, s.up) = (d.received.saturating_sub(received) as f32 / t, d.sent.saturating_sub(sent) as f32 / t);
            s.past.push(s.down + s.up);
        }
    }

    /// Whether the progress of a track is on display.
    fn beats(&self) -> bool {
        let card = self.widget(Widget::Media) && self.screens.iter().any(|s| s.widgets.is_some() && !s.widgets_covered);
        self.model.playing.as_ref().is_some_and(|p| p.track.playing && p.track.length >= 1.0)
            && (card || self.tried() == Some(Widget::Media) || self.panel() == Some(PanelKind::Media))
    }

    fn ask_weather(&mut self) {
        self.weather_at = None;
        if !self.weather_city.is_empty() {
            let language = if self.lang == Lang::Fr { "fr" } else { "en" };
            self.weather = Some(weather::ask(self.weather_city.clone(), language, self.ctl, WM_WEATHER));
        }
    }

    fn phones_came(&mut self) -> Result<()> {
        let Some(mut phones) = self.phones.as_ref().and_then(|r| r.try_recv().ok()) else { return Ok(()) };
        for p in &mut phones {
            let before = self.model.bar.phones.iter().find(|b| b.id == p.id).map(|b| (b.battery, b.charging));
            p.charging = oedess_core::phone::charges(p.battery, before);
        }
        self.phones = None;
        // Its battery. Without a phone there is nothing to ask until Windows says that something was plugged in.
        if !phones.is_empty() && self.phone_at.is_none() {
            self.phone_at = Some(Instant::now() + Duration::from_secs(5 * 60));
        }
        if phones != self.model.bar.phones {
            self.model.bar.phones = phones;
            self.redraw_bar();
            if self.panel() == Some(PanelKind::Phone) {
                self.fit_popup()?;
            }
        }
        Ok(())
    }

    fn agenda_came(&mut self) -> Result<()> {
        let Some(answer) = self.agenda.as_ref().and_then(|r| r.try_recv().ok()) else { return Ok(()) };
        self.agenda = None;
        self.model.agenda.failed = answer.is_none();
        self.agenda_at = Some(Instant::now() + Duration::from_secs(if answer.is_some() { 20 * 60 } else { 5 * 60 }));
        // Without news, what was known an hour ago still stands.
        if let Some(events) = answer {
            self.events = events;
        }
        self.agenda_changed()
    }

    /// Signs in to Microsoft in the browser, or forgets that it was ever done.
    fn sign_in(&mut self, on: bool) -> Result<()> {
        // Given up first: nothing may be written after it has been forgotten.
        (self.outlook, self.outlook_at) = (None, None);
        if on {
            self.outlook = outlook::connect(self.lang, look::today(), self.ctl, WM_AGENDA);
            let failed = self.outlook.is_none().then_some(Trouble::Failed);
            (self.model.outlook.asking, self.model.outlook.trouble) = (self.outlook.is_some(), failed);
        } else {
            outlook::forget();
            (self.meetings, self.outlook_read) = (Vec::new(), None);
            self.model.outlook = Outlook { offered: self.model.outlook.offered, ..Default::default() };
        }
        self.agenda_changed()
    }

    fn outlook_came(&mut self) -> Result<()> {
        let Some(answer) = self.outlook.as_ref().and_then(outlook::Job::answer) else { return Ok(()) };
        self.outlook = None;
        let trouble = answer.as_ref().err().copied();
        match answer {
            Ok(meetings) => (self.meetings, self.outlook_read) = (meetings, Some(Instant::now())),
            Err(Trouble::Again) => {
                outlook::forget();
                self.meetings = Vec::new();
            }
            // What was known an hour ago still stands.
            Err(_) => {}
        }
        let on = outlook::known();
        let wait = match trouble {
            None => 15,
            Some(Trouble::Offline) => 5,
            Some(_) => 60,
        };
        self.outlook_at = on.then(|| Instant::now() + Duration::from_secs(wait * 60));
        let o = &mut self.model.outlook;
        (o.asking, o.on, o.trouble) = (false, on, trouble);
        self.agenda_changed()
    }

    fn agenda_changed(&mut self) -> Result<()> {
        self.read_calendar();
        self.redraw_desk();
        self.redraw_settings();
        if self.panel() == Some(PanelKind::Calendar) {
            self.fit_popup()?;
        }
        Ok(())
    }

    /// Whether the bars of the pill follow the music: only while somebody can see them.
    fn pulses(&self) -> bool {
        let b = &self.cfg.bar;
        b.enabled
            && b.center.contains(&Module::Media)
            && b.island_sound
            && self.cfg.motion.mode != Motion::Reduced
            && !(self.cfg.motion.mode == Motion::Auto && self.model.motionless)
            && !self.saver
            && self.model.playing.as_ref().is_some_and(|p| p.track.playing)
            && self.screens.iter().any(|s| s.bar.as_ref().is_some_and(Surface::shown))
    }

    /// Finds the sound of the player again: it may have started since, or moved to another output.
    fn find_voice(&mut self) {
        self.voice_at = Instant::now() + Duration::from_secs(4);
        let Some(p) = &mut self.model.playing else {
            self.voice = None;
            return;
        };
        // Measured against the music that was playing before, a quiet video would seem to make no sound at all.
        if self.voice_of != p.track.source {
            self.voice_of.clone_from(&p.track.source);
            (self.loud, self.model.pulse) = (0.0, None);
        }
        self.voice = self.audio.as_ref().and_then(|a| a.voice(&p.track.source));
        p.volume = self.voice.as_ref().and_then(Voice::volume);
    }

    /// How loud the music is at this very moment, measured against its own loudest.
    fn listen(&mut self) {
        let now = Instant::now();
        self.pulse_at = now + Duration::from_millis(66);
        if self.voice.is_none() {
            if now < self.voice_at {
                self.pulse_at = self.voice_at;
                return;
            }
            self.find_voice();
        }
        let Some(v) = &self.voice else { return };
        let peak = v.peak();
        // Silence may only mean that the player has started a new stream.
        if peak == 0.0 && now >= self.voice_at {
            self.find_voice();
        }
        let height = swell(peak, &mut self.loud);
        let [a, b, _] = self.model.pulse.unwrap_or_default();
        // Up at once, down gently.
        let new = [height.max(a * 0.72), a, b];
        let step = |p: &[f32; 3]| p.map(|v| (v * 11.0) as i32);
        if self.model.pulse.as_ref().map(step) != Some(step(&new)) {
            self.redraw_bar();
        }
        self.model.pulse = Some(new);
        if self.panel() == Some(PanelKind::Media) && self.model.bar.island.is_some() {
            self.redraw_popup();
        }
    }

    fn weather_came(&mut self) {
        let Some(answer) = self.weather.as_ref().and_then(|r| r.try_recv().ok()) else { return };
        self.weather = None;
        let minutes = if answer.is_some() { 30 } else { 5 };
        self.weather_at = Some(Instant::now() + Duration::from_secs(60 * minutes));
        self.model.weather_failed = answer.is_none();
        // Without news, yesterday's forecast is still better than none.
        if let Some(f) = answer {
            let Forecast { city, now, code, daylight, high, low, hours, sun, offset } = f;
            let hours = hours.into_iter().map(|(hour, code, daylight, heat)| Hour { hour, code, daylight, heat }).collect();
            self.model.weather = Some(Weather { city, now, code, daylight, high, low, hours, sun, offset });
        }
        self.redraw_desk();
    }

    /// The player announced something.
    fn track_came(&mut self) -> Result<()> {
        let news: Vec<_> = self.player.iter().flat_map(|p| p.news.try_iter()).collect();
        for n in news {
            let name = |p: &Playing| p.track.source.clone();
            let (left, waiting) = (self.model.playing.as_ref().map(name), self.model.others.iter().map(name).collect::<Vec<_>>());
            let mut old: Vec<Playing> = self.model.playing.take().into_iter().chain(self.model.others.drain(..)).collect();
            for (track, cover) in n {
                let before = old.iter_mut().find(|p| p.track.source == track.source);
                let (kept, mut tone) = before.map_or((None, None), |p| (p.cover.take(), p.tone));
                let cover = match cover {
                    None => kept,
                    Some(px) => {
                        if let Some(id) = kept {
                            self.p.icons.remove(id);
                        }
                        tone = px.as_ref().and_then(|px| oedess_core::icon::tone(px));
                        px.and_then(|px| self.p.icons.insert(&self.p.gfx, &px).ok())
                    }
                };
                self.model.others.push(Playing { track, cover, tone, since: Instant::now(), volume: None });
            }
            old.into_iter().filter_map(|p| p.cover).for_each(|id| self.p.icons.remove(id));
            if !self.model.others.is_empty() {
                self.model.playing = Some(self.model.others.remove(0));
            }
            if let (Some(left), Some(now)) = (left, self.model.playing.as_ref().map(name))
                && left != now
            {
                self.model.swap = Some(Swap { at: Instant::now(), from: waiting.iter().position(|s| *s == now), left });
            }
        }
        self.find_voice();
        self.redraw_bar();
        self.redraw_desk();
        // Players come and go: the list of the others with them.
        if matches!(self.panel(), Some(PanelKind::Media | PanelKind::Control)) { self.fit_popup() } else { Ok(()) }
    }

    /// Reads the list of windows again and derives the dock and the menu bar from it.
    fn refresh(&mut self) {
        let _t = trace::span(|| "refresh".into());
        self.wins = self.windows.list();
        self.clear_steam();
        if self.tray.as_ref().is_some_and(Tray::reap) {
            self.read_tray();
        }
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
        self.in_front(front.as_deref());

        // The icon of a program that runs others says nothing. It may take its window a moment to have one.
        let wins = &self.wins;
        self.dressed.retain(|k| wins.iter().any(|w| w.key == *k));
        let bare = self.wins.iter().filter(|w| apps::is_host(&w.key) && !self.dressed.contains(&w.key));
        let found: Vec<_> = bare.filter_map(|w| Some((w.key.clone(), pictures::of_window(HWND(w.hwnd as _))?))).collect();
        let dressed = !found.is_empty();
        for (key, px) in found {
            if self.dressed.insert(key.clone()) && self.icon_found(key, &px).is_err() {
                return;
            }
        }

        let running = |k: &str| self.wins.iter().any(|w| w.key == k);
        self.extras.retain(|k| running(k) && !self.pins.iter().any(|p| p.key == *k));
        let mut jobs = Vec::new();
        for w in &self.wins {
            if !self.pins.iter().any(|p| p.key == w.key) && !self.extras.contains(&w.key) {
                self.extras.push(w.key.clone());
            }
        }
        let mut items = Vec::with_capacity(self.pins.len() + self.extras.len() + 2);
        if self.cfg.dock.launcher {
            items.push(DockItem {
                key: "launcher".into(),
                name: S::Launcher.get(self.lang).into(),
                icon: None,
                kind: ItemKind::Launcher,
                pinned: true,
                running: false,
                active: false,
            });
        }
        let hosts: Vec<String> = self.pins.iter().map(|p| &p.key).chain(&self.extras).filter(|k| apps::is_host(k)).cloned().collect();
        let hosts: HashMap<String, String> = hosts.into_iter().map(|k| (k.clone(), self.label(&k))).collect();
        let running = |k: &str| self.wins.iter().any(|w| w.key == k);
        let pins = self.pins.iter().map(|p| (&p.key, p.target.as_str(), true));
        for (key, target, pinned) in pins.chain(self.extras.iter().map(|k| (k, k.as_str(), false))) {
            let icon = *self.icons.entry(key.clone()).or_insert_with(|| {
                jobs.push(Job::Icon { key: key.clone(), target: target.to_owned() });
                None
            });
            items.push(DockItem {
                name: hosts.get(key).cloned().unwrap_or_else(|| self.windows.name(key)),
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
        self.load(jobs);
        // Mostly it is the same: this is also where the title of a window that counts its messages leads to.
        if dressed || items != self.model.dock {
            self.model.dock = items;
            self.sync_dock();
        }

        let app = match &front {
            Some(k) => self.label(k),
            None => S::Desktop.get(self.lang).to_owned(),
        };
        let input = look::input_language(self.front);
        let menus = if self.cfg.bar.app_menus && front.is_some() { menus::titles(self.front) } else { Vec::new() };
        self.merge_titles();
        let on_top = front.is_some() && commands::is_on_top(self.front);
        let merged = front.is_some() && caption::gone(HWND(self.front as _));
        if (self.model.bar.on_top, self.model.bar.merged) != (on_top, merged) {
            (self.model.bar.on_top, self.model.bar.merged) = (on_top, merged);
            self.redraw_bar();
        }
        let b = &mut self.model.bar;
        if (&b.app, b.has_window, &b.input, &b.menus) != (&app, front.is_some(), &input, &menus) {
            (b.app, b.has_window, b.input, b.menus) = (app, front.is_some(), input, menus);
            self.redraw_bar();
        }
        self.make_way(HWND(fg as _), ours);
        self.watch_titles();
        self.covered();
    }

    /// Takes the title bars that our bar replaces, and gives back those it no longer does.
    fn merge_titles(&mut self) {
        let b = &self.cfg.bar;
        let shown = b.merge_titles && [&b.left, &b.center, &b.right].iter().any(|l| l.contains(&Module::App));
        if !shown && self.captions.is_empty() {
            return;
        }
        let mut jobs = Vec::new();
        for w in &self.wins {
            let h = HWND(w.hwnd as _);
            let under = shown && self.screens[home(&self.screens, &visible_rect(h))].bar_strip.is_some();
            match caption::due(h, under) {
                Some(true) => {
                    // Some put it back at once, or do not let us: they may keep it.
                    let (at, n) = self.captions.entry(w.hwnd).or_insert((Instant::now(), 0));
                    if at.elapsed() > Duration::from_secs(3) {
                        *n = 0;
                    }
                    if *n < 3 {
                        (*at, *n) = (Instant::now(), *n + 1);
                        jobs.push((w.hwnd, true));
                    }
                }
                Some(false) => jobs.push((w.hwnd, false)),
                // Taken before we started, perhaps.
                None if caption::gone(h) => drop(self.captions.entry(w.hwnd).or_insert((Instant::now(), 0))),
                None => {}
            }
        }
        if !jobs.is_empty() {
            caption::settle(jobs);
            self.refresh_at = Some(Instant::now() + Duration::from_millis(150));
        }
        self.captions.retain(|h, _| self.wins.iter().any(|w| w.hwnd == *h) && (shown || caption::gone(HWND(*h as _))));
    }

    /// Not while a game or a film fills the screen in use: it would be asked about every movement for nothing.
    fn watch_titles(&mut self) {
        let wanted = self.cfg.apps.title_menu && !self.screens.get(self.here()).is_some_and(|s| s.fullscreen);
        if wanted != self.title_hook.is_some() {
            self.title_hook = if wanted { TitleHook::start() } else { None };
        }
    }

    fn sync_dock(&mut self) {
        for s in self.screens.iter_mut().filter(|s| s.dock.is_some()) {
            s.dock_view.sync(&self.model.dock, false);
            if let Err(e) = s.place_dock(&self.theme, self.model.dock.len()) {
                crate::log(&format!("resizing the dock: {e}"));
            }
            s.redraw_dock();
        }
    }

    /// Leaves each monitor to the application that fills it, and brings the widgets up when the desktop is being shown.
    fn make_way(&mut self, front: HWND, ours: bool) {
        let _t = trace::span(|| "make way".into());
        // Working on our own icons is no reason to take them away.
        let still = ours && self.screens.iter().any(|s| s.widgets_raised) && (self.is_desk(front.0 as isize) || self.popup.is_some());
        let desktop = !ours && is_desktop(front) || still;
        // Games may have no title, and are then missing from our list. Alt+Tab, the Start menu and other parts of Windows
        // cover the whole screen too, but only for a moment, and are not applications.
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(front, Some(&mut pid)) };
        let shell = pid == self.explorer.0 || class_of(front) == "Windows.UI.Core.CoreWindow";
        let asks = !ours && !desktop && !shell && !front.is_invalid();
        // Windows is asked once where each of them is.
        let up = self.wins.iter().map(|w| HWND(w.hwnd as _)).filter(|h| !unsafe { IsIconic(*h) }.as_bool() && !see_through(*h));
        let up: Vec<(HWND, RECT)> = up.map(|h| (h, visible_rect(h))).collect();
        let rects: Vec<RECT> = up.iter().map(|w| w.1).collect();
        let v = self.cfg.dock.visibility;
        let menu = self.popup.as_ref().filter(|p| matches!(p.source, Action::DockMenu(_))).map(|p| p.screen);
        for (i, s) in self.screens.iter_mut().enumerate() {
            let r = s.at.rect;
            let mut full = asks && fills(front, &r);
            for (h, at) in &up {
                if full || !overlap(at, &r) {
                    continue;
                }
                full = fills(*h, &r);
                // The first ordinary window decides. Small ones that float above all others do not count.
                if unsafe { GetWindowLongPtrW(*h, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 == 0 {
                    break;
                }
            }
            if s.fullscreen != full {
                s.fullscreen = full;
                s.called = false;
                if full {
                    self.trim_at = Some(Instant::now() + Duration::from_secs(5));
                }
                s.show_fixtures();
            }
            let solid = (self.cfg.bar.solid && s.is_topped(&self.theme, &rects)) as u8 as f32;
            if s.bar_solid.target != solid {
                s.bar_solid.target = solid;
                s.redraw_bar();
            }
            let crowded = full || s.dock_rect().is_some_and(|d| rects.iter().any(|w| overlap(w, &d)));
            if v == Visibility::Smart && s.crowded != crowded {
                s.crowded = crowded;
                if !crowded {
                    s.dock_view.shown.target = 1.0;
                    s.redraw_dock();
                } else if s.dock_view.hovering() || menu == Some(i) {
                    s.hide_at = Some(Instant::now() + Duration::from_millis(400));
                } else {
                    s.hide_dock(v);
                }
            }
            if let Some(w) = &s.widgets {
                let raised = desktop && !rects.iter().any(|w| overlap(w, &r));
                if s.widgets_raised != raised {
                    s.widgets_raised = raised;
                    w.raise(raised);
                    if raised {
                        // It covers the monitor: not our own bar and dock, nor the snow.
                        s.sheet.iter().for_each(Sheet::to_front);
                        s.to_front();
                    }
                }
            }
        }
    }

    /// The window in front has just moved. Going full screen must not wait for the next full look at the desktop.
    fn glance(&mut self) {
        let h = HWND(self.front as _);
        let r = visible_rect(h);
        let s = &self.screens[home(&self.screens, &r)];
        let blocks = self.cfg.dock.visibility == Visibility::Smart && !s.crowded && s.dock_rect().is_some_and(|d| overlap(&r, &d));
        if blocks || fills(h, &s.at.rect) != s.fullscreen {
            self.make_way(h, false);
        }
    }

    /// Brings the bar and the dock of a monitor back, even over a full-screen application.
    fn call(&mut self, i: usize) {
        let v = self.cfg.dock.visibility;
        let Some(s) = self.screens.get_mut(i) else { return };
        s.hide_at = None;
        if s.dark {
            return;
        }
        if s.fullscreen && !s.called {
            s.called = true;
            s.dock_view.shown.jump(0.0);
            s.show_fixtures();
        }
        if s.called || s.hides(v) {
            s.dock_view.shown.target = 1.0;
            s.redraw_dock();
        }
    }

    /// The dock, or the bar, has just lost the pointer, the keyboard or its menu.
    fn leave(&mut self, i: usize) {
        let v = self.cfg.dock.visibility;
        let Some(s) = self.screens.get_mut(i) else { return };
        s.call_at = None;
        if s.called || s.hides(v) {
            s.hide_at = Some(Instant::now() + Duration::from_millis(400));
        }
    }

    /// Puts a picture in the dock and wherever else the application appears.
    fn icon_found(&mut self, key: String, px: &[u8]) -> Result<()> {
        let id = self.p.icons.insert(&self.p.gfx, px)?;
        // Finding it took more memory than keeping it.
        self.trim_at = Some(Instant::now() + Duration::from_secs(5));
        for i in self.model.dock.iter_mut().filter(|i| i.key == key) {
            i.icon = Some(id);
        }
        let names = &self.process_keys;
        let st = &mut self.model.stats;
        for p in st.by_cpu.iter_mut().chain(&mut st.by_memory).chain(&mut self.model.tasks).filter(|p| names.get(&p.name) == Some(&key)) {
            p.icon = Some(id);
        }
        for n in self.model.notices.iter_mut().filter(|n| n.target == key) {
            n.icon = Some(id);
        }
        if let Some(c) = self.model.call.as_mut().filter(|c| c.key == key) {
            c.icon = Some(id);
        }
        if let Some(b) = &mut self.bubbles {
            b.list.iter_mut().filter(|b| b.notice.target == key).for_each(|b| b.notice.icon = Some(id));
            b.surface.dirty = true;
        }
        if let Some(Some(old)) = self.icons.insert(key, Some(id)) {
            self.p.icons.remove(old);
        }
        Ok(())
    }

    /// Name shown for an application.
    fn label(&mut self, key: &str) -> String {
        // Minecraft is only "OpenJDK Platform binary" to Windows: its window knows better.
        let window = apps::is_host(key).then(|| self.wins.iter().find(|w| w.key == key)).flatten();
        let title = window.map(|w| apps::title(w.hwnd)).unwrap_or_default();
        match title.split(" - ").next().map(str::trim) {
            Some(t) if !t.is_empty() => t.to_owned(),
            _ => self.windows.name(key),
        }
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
        let _t = trace::span(|| "covered".into());
        // Windows stops blurring to save the battery, and never does without a graphics card. Glass that keeps showing the
        // blurred wallpaper beats a grey hole.
        let blur = !self.saver && !self.p.gfx.software;
        let may_live = self.may_live();
        let up = self.wins.iter().map(|w| HWND(w.hwnd as _)).filter(|h| !unsafe { IsIconic(*h) }.as_bool());
        let rects: Vec<RECT> = if blur || may_live || self.cfg.widgets.enabled { up.map(visible_rect).collect() } else { Vec::new() };
        let windows = self.settings.iter().map(|s| &s.0).chain(self.tasks.iter().map(|t| &t.0)).chain(self.probe.iter().map(|t| &t.0));
        let windows: Vec<_> = windows.map(|s| (s.hwnd, shrink(s.screen_rect(), MARGIN * s.scale))).collect();
        let films = &self.films.0;
        let film = |r: &RECT| films.iter().any(|f| overlap(f, r));
        // While a screenshot is taken the picture stands still, and new glass makes do with the blur of the system.
        let shot = self.shot_until.is_some();
        // The rectangle to watch, if a window is behind this glass and the live picture is worth having.
        // `seen`: what the picture holds. Elsewhere it is black, or a memory: glass that has just appeared lets Windows blur
        // until it is in the picture. Glass that moves keeps looking at what there is.
        // `alone`: it looks at what is behind by itself, see `glaze`. The place is still watched, for the day when that works again.
        let judge = |s: &mut Surface, r: RECT, (seen, at): (&[RECT], RECT), reach: f32, alone: bool| {
            let inside =
                RECT { left: r.left.max(at.left), top: r.top.max(at.top), right: r.right.min(at.right), bottom: r.bottom.min(at.bottom) };
            let ready = !seen.is_empty() && (s.live || seen.iter().any(|a| contains(a, &inside)));
            let behind = film(&r) || rects.iter().any(|w| overlap(w, &r)) || windows.iter().any(|(h, w)| *h != s.hwnd && overlap(w, &r));
            let watched = behind.then(|| shrink(r, -reach * s.scale));
            if alone {
                return watched;
            }
            let live = behind && ready && (!shot || s.live);
            let target = if blur && behind && !live { 0.0 } else { 1.0 };
            s.dirty |= s.live != live || s.picture.target != target;
            s.live = live;
            if s.picture.target != target {
                s.picture.target = target;
                if !s.shown() {
                    s.picture.jump(target);
                }
            }
            watched
        };
        let inner = |s: &Surface| shrink(s.screen_rect(), MARGIN * s.scale * 0.9);
        let islands = self.theme.bar_shape == BarShape::Islands;
        let mut areas: Vec<Vec<RECT>> = Vec::new();
        for s in &mut self.screens {
            let held = if s.live_picture.is_some() { s.live_seen.clone() } else { Vec::new() };
            let ready = (&held[..], s.at.rect);
            let alone = may_live && s.alone();
            let mut mine = Vec::new();
            if let Some(b) = &mut s.bar {
                let r = judge(b, inner(b), ready, 40.0, alone && islands && b.shown());
                // Without islands there is no glass up there.
                mine.extend(r.filter(|_| islands && b.shown()));
            }
            // The surface is much larger than the dock it holds. Where the dock rests, not where it is on its way in: it would
            // arrive over a window with the picture of the wallpaper.
            let seen = s.dock_seen();
            if let (Some(r), Some(d)) = (s.dock_glass(), &mut s.dock) {
                // As far as the names of the icons go.
                mine.extend(judge(d, r, ready, 84.0, alone && seen).filter(|_| seen));
            }
            if let Some(w) = &mut s.widgets {
                // They lie on it, and only know the wallpaper.
                let target = if blur && film(&s.at.rect) { 0.0 } else { 1.0 };
                w.dirty |= w.picture.target != target;
                w.picture.target = target;
                let r = shrink(s.work_area(), 2.0);
                s.widgets_covered = !s.widgets_raised && rects.iter().any(|w| contains(w, &r));
            }
            areas.push(mine);
        }
        let bubbles = self.bubbles.iter_mut().map(|b| &mut b.surface);
        for s in self.popup.iter_mut().chain(&mut self.closing).map(|p| &mut p.surface).chain(bubbles) {
            let on = home(&self.screens, &s.screen_rect());
            // As far as the blur reaches: beyond, an old picture would show through.
            let there = &self.screens[on];
            let held = if there.live_picture.is_some() { &there.live_seen[..] } else { &[] };
            areas[on].extend(judge(s, inner(s), (held, there.at.rect), 100.0, may_live && there.alone()));
        }
        // Our own windows look for themselves.
        let all = self.lookers();
        let own =
            |h: &HWND, r: &RECT| film(r) || rects.iter().any(|w| overlap(w, r)) || windows.iter().any(|(o, w)| o != h && overlap(w, r));
        let over = all.iter().filter(|(h, r, k)| own(h, &shrink(*r, MARGIN * k))).map(|(h, ..)| h.0 as isize).collect::<Vec<_>>();
        self.glaze(&all, &over, blur);
        if !may_live {
            self.screens.iter_mut().for_each(Screen::stop_live);
        } else if !shot {
            self.watch(areas);
        }
        let hidden = may_live && !shot && self.screens.iter().any(|s| !s.live_areas.is_empty() && !s.alone());
        if self.hidden != hidden {
            self.hidden = hidden;
            self.surfaces().for_each(|s| s.exclude_from_capture(hidden));
        }
        for s in &self.screens {
            if let Some(l) = &s.live {
                let at = s.at.rect;
                let relative =
                    |r: &RECT| RECT { left: r.left - at.left, top: r.top - at.top, right: r.right - at.left, bottom: r.bottom - at.top };
                // After hiding from captures, or it would see us.
                l.watch(&if shot { Vec::new() } else { s.live_areas.iter().map(relative).collect::<Vec<_>>() });
            }
        }
    }

    /// Starts, moves or rests the live picture of each monitor.
    fn watch(&mut self, areas: Vec<Vec<RECT>>) {
        for (s, areas) in self.screens.iter_mut().zip(areas) {
            let at = s.at.rect;
            let cut = |r: RECT| RECT {
                left: r.left.max(at.left),
                top: r.top.max(at.top),
                right: r.right.min(at.right),
                bottom: r.bottom.min(at.bottom),
            };
            let areas: Vec<RECT> = areas.into_iter().map(cut).filter(|r| r.left < r.right && r.top < r.bottom).collect();
            if areas != s.live_areas
                && let Some(b) = &s.live_picture
            {
                // Glass on the move: what it comes to has been copied with the rest, but not blurred.
                for a in &areas {
                    let _ = b.blur(&self.p.gfx, self.theme.frost, s.share(a));
                }
            }
            s.live_areas = areas;
            if s.live_areas.is_empty() {
                // What it holds is out of date from now on.
                if let Some(b) = s.live_picture.take() {
                    s.live_waiting = Some(b);
                    s.live_seen.clear();
                    s.fixtures().for_each(|s| s.live = false);
                }
                if s.live.is_some() && s.live_idle.is_none() {
                    s.live_idle = Some(Instant::now() + Duration::from_secs(30));
                }
                continue;
            }
            s.live_idle = None;
            if s.live.is_none() && !s.live_failed {
                let (w, h) = s.size_px();
                let start = Backdrop::blank(&self.p.gfx, w as u32, h as u32, s.wallpaper.as_deref())
                    .and_then(|b| Ok((Live::start(&self.p.gfx, HMONITOR(s.at.monitor as _), &b.sharp.tex, self.ctl)?, b)));
                match start {
                    // Shown once the first picture has arrived.
                    Ok((l, b)) => (s.live, s.live_waiting) = (Some(l), Some(b)),
                    Err(e) => {
                        s.live_failed = true;
                        crate::log(&format!("live glass unavailable, Windows blurs instead: {e}"));
                    }
                }
            }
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

    /// Opens a file, or a folder in the window the user has chosen for them.
    fn open_path(&self, path: &str) {
        if self.cfg.apps.files && std::path::Path::new(path).is_dir() { suite::open(suite::Kind::Files, path) } else { apps::open(path) }
    }

    fn launch(&mut self, key: &str) {
        let target = self.pins.iter().find(|p| p.key == key).map_or(key, |p| &p.target);
        apps::open(target);
        let at = self.at;
        if let Some(s) = self.screens.get_mut(at) {
            s.dock_view.launched(key);
            s.redraw_dock();
        }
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
        let detail = matches!(self.panel(), Some(PanelKind::Cpu | PanelKind::Memory | PanelKind::Gpu));
        let bar = shown(Module::Cpu) || shown(Module::Memory) || shown(Module::Gpu);
        let card = MEASURED.iter().any(|w| self.widget(*w));
        detail
            || self.tasks.is_some()
            || self.tried().is_some_and(|w| MEASURED.contains(&w))
            || self.screens.iter().any(|s| bar && s.bar.is_some() && !s.fullscreen || card && s.widgets.is_some() && !s.widgets_covered)
    }

    fn sample(&mut self) {
        let detail = matches!(self.panel(), Some(PanelKind::Cpu | PanelKind::Memory | PanelKind::Gpu));
        let every = if detail || self.tasks.is_some() { 1.0 } else { self.cfg.monitor.interval };
        self.sample_at = Instant::now() + Duration::from_secs_f32(every);
        if !self.samples() {
            return;
        }
        let cores = self.sampler.cores();
        let load = cores.iter().sum::<f32>() / cores.len().max(1) as f32;
        let (used, total) = stats::memory();
        // Not every way of switching leaves a trace.
        self.read_layout();
        let s = &mut self.model.stats;
        s.cpu.push(load);
        s.cores = cores;
        s.mem.push(used as f32 / total as f32);
        (s.mem_used, s.mem_total) = (used, total);
        s.cpu_heat = heat::processor().map(|h| h.0);
        s.cpu_heats.push(s.cpu_heat.unwrap_or(0.0) / 100.0);
        if s.cpu_heat.is_none() && self.heat_at <= Instant::now() {
            // Our own reader comes with us, and comes back if it is stopped.
            self.heat_at = Instant::now() + Duration::from_secs(60);
            s.cpu_own = thermometer::state();
            s.cpu_reader = heat::installed();
            if s.cpu_own == Some(true) {
                thermometer::start();
            }
        }
        s.card = self.gpu.as_mut().map(Gpu::sample);
        if let Some(c) = s.card {
            s.gpu.push(c.load);
            s.heat.push(c.heat.unwrap_or(0.0) / 100.0);
        }
        if detail || self.tasks.is_some() {
            if self.tasks.is_some() || self.panel() != Some(PanelKind::Gpu) {
                self.sample_processes();
            }
            if let Some(p) = &mut self.popup {
                p.surface.dirty = true;
            }
            if let Some((s, _)) = &mut self.tasks {
                s.dirty = true;
            }
        }
        self.redraw_bar();
        self.read_traffic();
        if MEASURED.iter().any(|w| self.widget(*w)) {
            self.redraw_desk();
        }
    }

    fn read_layout(&mut self) {
        let input = look::input_language(self.front);
        if self.model.bar.input != input {
            self.model.bar.input = input;
            self.redraw_bar();
        }
    }

    fn sample_processes(&mut self) {
        let mut rows = self.sampler.processes();
        let mut jobs = Vec::new();
        let mut pick = |me: &mut Self, rows: &[stats::Row], seen: std::ops::Range<usize>| -> Vec<Process> {
            rows.iter()
                .take(seen.end)
                .skip(seen.start)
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
                    Process { name: r.name.clone(), pid: r.pid, count: r.count, icon, cpu: r.cpu, memory: r.memory }
                })
                .collect()
        };
        rows.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.memory.cmp(&a.memory)));
        let by_cpu = pick(self, &rows, 0..panel::TOP);
        rows.sort_by_key(|r| std::cmp::Reverse(r.memory));
        let by_memory = pick(self, &rows, 0..panel::TOP);
        let mut tasks = Vec::new();
        if let Some((_, v)) = &mut self.tasks {
            v.scroll(0, rows.len());
            if v.picked.as_ref().is_some_and(|p| !rows.iter().any(|r| r.name == *p)) {
                (v.picked, v.armed) = (None, false);
            }
            let (by_memory, first) = (v.by_memory, v.first);
            if !by_memory {
                rows.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.memory.cmp(&a.memory)));
            }
            let plain =
                |r: &stats::Row| Process { name: r.name.clone(), pid: r.pid, count: r.count, icon: None, cpu: r.cpu, memory: r.memory };
            tasks = rows.iter().map(plain).collect();
            // Only those in sight are worth a picture.
            let seen = first..(first + tasks::ROWS).min(rows.len());
            let shown = pick(self, &rows, seen.clone());
            tasks.splice(seen, shown);
        }
        self.model.tasks = tasks;
        (self.model.stats.by_cpu, self.model.stats.by_memory) = (by_cpu, by_memory);
        self.load(jobs);
    }

    /// The list of tasks in another order, or further down, without waiting for the next sample.
    fn arrange_tasks(&mut self) {
        let Some((s, v)) = &mut self.tasks else { return };
        s.dirty = true;
        let list = &mut self.model.tasks;
        if v.by_memory {
            list.sort_by_key(|p| std::cmp::Reverse(p.memory));
        } else {
            list.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.memory.cmp(&a.memory)));
        }
        let mut jobs = Vec::new();
        for p in list.iter_mut().skip(v.first).take(tasks::ROWS).filter(|p| p.icon.is_none()) {
            let of = || apps::exe_of(p.pid).map(|p| apps::key_of(&p)).unwrap_or_default();
            let key = self.process_keys.entry(p.name.clone()).or_insert_with(of).clone();
            if !key.is_empty() {
                p.icon = *self.icons.entry(key.clone()).or_insert_with(|| {
                    jobs.push(Job::Icon { key: key.clone(), target: key });
                    None
                });
            }
        }
        self.load(jobs);
    }

    /// Lets go of everything that only an open panel needs.
    fn forget_processes(&mut self) {
        if self.tasks.is_some() {
            return;
        }
        self.sampler.rest();
        self.model.stats.by_cpu.clear();
        self.model.stats.by_memory.clear();
        self.process_keys.clear();
        let (dock, notices) = (&self.model.dock, &self.model.notices);
        let icons = &mut self.p.icons;
        self.icons.retain(|k, id| {
            let keep = dock.iter().any(|i| i.key == *k) || notices.iter().any(|n| n.target == *k);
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
            self.redraw_popup();
        }
        if p.saver != self.saver {
            self.saver = p.saver;
            if !self.screens.is_empty() {
                let _ = self.configure(false);
            }
        }
    }

    /// Brings the notification icons of the model up to date, and redraws what shows them if they look different.
    fn read_tray(&mut self) {
        let Some(tray) = &self.tray else { return };
        let mut old = std::mem::take(&mut self.model.bar.tray);
        let faces = |t: &[TrayIcon]| t.iter().map(|t| (t.key, t.shown)).collect::<Vec<_>>();
        let before = faces(&old);
        let mut changed = false;
        let (icons, gfx, apps) = (&mut self.p.icons, &self.p.gfx, &self.cfg.bar.apps);
        let (mut own, mut windows) = (Vec::new(), Vec::new());
        tray.with_icons(|list| {
            for i in list.iter_mut().filter(|i| i.visible()) {
                let mut t = match old.iter().position(|t| t.key == i.key) {
                    Some(at) => old.swap_remove(at),
                    None => TrayIcon { key: i.key, program: i.program.clone(), ..TrayIcon::default() },
                };
                if let Some(px) = i.fresh.take() {
                    if let Some(id) = t.icon.take() {
                        icons.remove(id);
                    }
                    t.icon = icons.insert(gfx, &px).ok();
                    changed = true;
                }
                if t.tip != i.tip {
                    t.tip.clone_from(&i.tip);
                }
                // A mouse has nothing else to count, whatever its program shows: a battery at times, its own logo at others.
                let level = oedess_core::icon::percentage(&t.tip).filter(|_| i.battery || oedess_core::icon::is_mouse(&t.program, &t.tip));
                changed |= t.level != level;
                t.level = level;
                // Those of Windows are about things the bar already shows, or that need no looking after.
                t.fine = i.fine;
                t.shown = apps.get(&t.program).copied().unwrap_or(!i.system);
                if i.system { &mut windows } else { &mut own }.push(t);
            }
        });
        for id in old.into_iter().filter_map(|t| t.icon) {
            self.p.icons.remove(id);
        }
        own.append(&mut windows);
        // By hand first; the rest as they came.
        let order = &self.cfg.bar.order;
        own.sort_by_key(|t| order.iter().position(|p| *p == t.program).unwrap_or(usize::MAX));
        self.model.bar.tray = own;
        let after = faces(&self.model.bar.tray);
        if !changed && before == after {
            return;
        }
        self.redraw_bar();
        self.redraw_settings();
        if self.panel() == Some(PanelKind::Tray) {
            // The panel has the size of what it held when it opened.
            if before != after {
                let _ = self.fit_popup();
            }
            if let Some(p) = &mut self.popup {
                p.surface.dirty = true;
            }
        }
    }

    /// Whether something of an application may be open over the bar, which must then not come in front of it.
    fn yields(&self) -> bool {
        self.tray_click.is_some_and(|t| t.elapsed() < Duration::from_millis(1500))
            || unsafe { FindWindowW(w!("#32768"), None) }.is_ok_and(|h| unsafe { IsWindowVisible(h) }.as_bool())
    }
}

enum Anchor {
    /// Hangs from the menu bar, aligned with this control.
    Below(Rect),
    /// Sits next to the dock: the icon, and the whole of the glass.
    Dock(Rect, Rect),
    Middle,
    /// All of the monitor, edge to edge.
    Whole,
    /// The top left corner of what it replaces.
    Same(f32, f32),
}

/// Depth of the strip a visible dock keeps for itself.
pub fn dock_thickness(t: &Theme) -> f32 {
    t.icon_size + 2.0 * t.dock_pad + 2.0 * t.dock_margin
}

/// The monitor that shows the middle of `r`, or the closest one.
fn home(screens: &[Screen], r: &RECT) -> usize {
    let (x, y) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
    let far = |s: &Screen| {
        let m = s.at.rect;
        let (dx, dy) = (x - x.clamp(m.left, m.right - 1), y - y.clamp(m.top, m.bottom - 1));
        dx as i64 * dx as i64 + dy as i64 * dy as i64
    };
    (0..screens.len()).min_by_key(|i| far(&screens[*i])).unwrap_or(0)
}

/// How far the desktop stays from the right and from the bottom, in pixels.
const SHY: i32 = 4;
/// Those that show how the computer is doing: somebody has to measure it.
const MEASURED: [Widget; 3] = [Widget::System, Widget::Network, Widget::Memory];

fn shrink(r: RECT, by: f32) -> RECT {
    let d = by as i32;
    RECT { left: r.left + d, top: r.top + d, right: r.right - d, bottom: r.bottom - d }
}
