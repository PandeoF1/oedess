//! What the views show. Filled by `sys` on a real desktop and by `preview` when rendering pictures.

use crate::sys::{discord, steam};
use oedess_core::calendar::Date;
use oedess_core::config::{City, Engine, Island, Knob, Module, Spot, Switch, Widget, WidgetLook};
use oedess_core::field::Field;
use oedess_core::firefox::State;
use oedess_core::history::History;
use oedess_core::ics::Event;
use oedess_core::listing::Sort;
use oedess_core::outlook::Trouble;
use oedess_core::smbios::MemoryModule;
use oedess_core::tiling::Tile;

use crate::gfx::icons::IconId;
use crate::sys::gpu::Card;
use crate::sys::player::Track;
use crate::views::music::Tune;
use crate::views::servers::Wish;

pub const SAMPLES: usize = 48;

/// Everything a click can do.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Click on a dock icon: launch, bring forward, or minimise when it is already in front.
    Activate(String),
    DockMenu(String),
    Launch(String),
    ShowInFolder(String),
    Pin(String, bool),
    /// Puts a program among the favorites, or takes it back.
    Favorite(String),
    CloseApp(String),
    FocusWindow(isize),
    OpenTrash,
    EmptyTrash,
    Menu(MenuKind),
    Panel(PanelKind),
    /// One of the menus of the application in front: native handles, from its menu bar down to the submenu to show.
    AppMenu(Vec<isize>),
    /// A command of that application.
    Command(Command),
    /// Switch the application in front to this keyboard layout.
    Layout(isize),
    /// Keystroke sent to the application in front.
    Keys(&'static [u16]),
    Window(WindowOp),
    System(SystemOp),
    /// Shuts down, restarts and the like, once one has said yes. See `Power` in the settings.
    Power(SystemOp),
    /// Closes what asks, and does nothing.
    Cancel,
    /// What the launcher has worked out goes to the clipboard.
    CopySum,
    /// Asks GitHub for a newer version, and puts it in place.
    LookForUpdate,
    InstallUpdate,
    /// All the snow that lies there, and what was made of it.
    Sweep,
    SnowSettings,
    Volume(f32),
    ToggleMute,
    Brightness(f32),
    Radio(RadioKind, bool),
    DarkMode(bool),
    Media(MediaOp),
    /// Plays or pauses another player than the one on display, and brings it to the front.
    OtherToggle(String),
    ShowPlayer(String),
    /// Picks a window in the list of Alt+Tab.
    SwitchTo(usize),
    /// Closes a window from the list of Alt+Tab.
    CloseCard(isize),
    /// Where to go in the track, 0..=1.
    Seek(f32),
    /// A click on a file of the desktop. The second one in a row opens it.
    DeskPick(String),
    DeskMenu(String),
    /// Something to do with the files that are selected, or with the desktop itself.
    Files(FileOp),
    TidyDesk,
    /// Show or hide the time of this place.
    City(City),
    EditCity,
    EditAgenda,
    /// Sign in to Microsoft, or out.
    Outlook(bool),
    /// Our theme, in Firefox.
    Firefox(bool),
    /// The same in Discord, that forbids it.
    Discord(Dress),
    /// The same in SteamInRust, a client of Steam that is not from Valve.
    Steam(Dress),
    /// A day of the calendar.
    Day(Date),
    /// Of the program that plays, 0..=1.
    PlayerVolume(f32),
    /// The controllers of the list: make one vibrate, or disconnect it.
    PadShake(usize),
    PadOff(usize),
    /// Shows what is on a phone of the list: all of it, or its photos.
    PhoneOpen(usize, bool),
    /// Calendar pages forward or back; 0 returns to today.
    Month(i32),
    /// Join a network Windows has a password for.
    Connect(String),
    /// Launcher pages forward or back.
    Page(i32),
    /// Start something from the launcher.
    Open(String),
    /// Look for the typed text among the files.
    SearchFiles,
    /// One of the files that the launcher has found.
    OpenFile(String),
    /// Look for the typed text on the web.
    SearchWeb,
    /// Only answers of this kind.
    Only(Only),
    Timer(Tick),
    /// Do not disturb, or do again.
    Focus,
    /// Films the screen.
    Record,
    Tiles(TileOp),
    /// Calls a Bluetooth device, or lets it go.
    Link(String, bool),
    Call(CallOp),
    CallVolume(f32),
    TrayClick(u32, bool),
    Notice(NoticeOp),
    /// Whether the notification icon of a program belongs in the bar.
    TrayShow(String, bool),
    Set(&'static str, Setting),
    Widget(Widget),
    ChooseWidgets,
    /// The settings, opened there.
    SettingsPage(Tab),
    /// The one being set, on the page of the settings; from there, or from its own menu.
    TuneWidget(Widget),
    /// Something about its look.
    Dress(&'static str, Setting),
    /// Show or hide a piece of the bar.
    Piece(Module),
    /// The place whose glass is being set, on the page of the settings.
    GlassAt(Spot),
    GlassKnob(Knob, f32),
    GlassTint(&'static str),
    /// A whole recipe there; without one, back to what it follows.
    GlassLike(Option<&'static Recipe>),
    Tab(Tab),
    Autostart(bool),
    OpenConfig,
    OpenSettings,
    CloseSettings,
    TaskPick(String),
    /// By memory rather than by processor.
    TaskSort(bool),
    TaskEnd,
    CloseTasks,
    /// Turns this monitor off, or on again.
    TurnDisplay(String),
    TurnOthers,
    /// What oedess itself is doing.
    OpenProbe,
    /// Read the temperature of the processor ourselves, or no longer.
    OwnHeat(bool),
    CloseProbe,
    CopyProbe,
    OpenLog,
    /// Keeps a window above the others, or no longer.
    OnTop(isize),
    /// Something to do in a window of ours that stands in a process of its own.
    Suite(Do),
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    /// For this many seconds.
    Start(u32),
    /// The panel proposes more minutes, or fewer.
    Aim(bool),
    /// Pause, or go on.
    Toggle,
    Minute,
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileOp {
    Edit(bool),
    Take(Switch),
    Add(Switch),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallOp {
    Mute(bool),
    /// Brings the program to the front.
    Show,
}

/// What the launcher shows of what it has found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Only {
    #[default]
    All,
    Apps,
    Files,
    Actions,
    Web,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileOp {
    Open,
    Cut,
    Copy,
    Paste,
    Rename,
    Trash,
    Pin,
    Properties,
    NewFolder,
    NewText,
    /// The menu of Windows for the same thing.
    More,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    Text(String),
    Number(f32),
    Whole(u32),
    Flag(bool),
}

/// Refraction, blur, tint, dispersion, edge, shine, colours: see `Knob`.
pub type Recipe = [f32; 7];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MenuKind {
    System,
    /// A right click on the bar or on the dock, away from anything else.
    Quick,
    /// The same on the desktop, and on one of its cards.
    Desk,
    Card(Widget),
    File,
    Edit,
    View,
    Window,
    /// The same from the title bar of the window itself.
    Title,
    /// The application in front: its windows, and what the dock offers for it.
    Front,
    /// Keyboard layouts.
    Input,
    /// Menu of the application itself, by position in its menu bar.
    App(usize),
    /// A right click on settled snow.
    Snow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    pub window: isize,
    pub menu: isize,
    pub position: u32,
    pub id: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelKind {
    Cpu,
    Memory,
    Gpu,
    Pads,
    Phone,
    Media,
    Volume,
    Tray,
    Control,
    Calendar,
    Network,
    Battery,
    Launcher,
    About,
    /// Turns monitors off and on.
    Displays,
    Notices,
    Timer,
    Bluetooth,
    Call,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeOp {
    /// Brings the program that sent it to the front.
    Open(u32),
    Drop(u32),
    Clear,
}

/// A notification that waits, as Windows keeps it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notice {
    pub id: u32,
    /// What starts the program that sent it.
    pub target: String,
    pub app: String,
    pub title: String,
    pub text: String,
    /// In minutes.
    pub age: u32,
    pub icon: Option<IconId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RadioKind {
    Wifi,
    Bluetooth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaOp {
    Previous,
    Toggle,
    Next,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowOp {
    Minimize,
    Maximize,
    Tile(Tile),
    NextScreen,
    OnTop,
    Close,
    ShowDesktop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemOp {
    Settings,
    TaskManager,
    WindowsTaskManager,
    QuickSettings,
    Notifications,
    Screenshot,
    Displays,
    SoundSettings,
    BluetoothSettings,
    PadSettings,
    PhoneLink,
    PhoneSettings,
    WallpaperSettings,
    LockPicture,
    DisplaySettings,
    NetworkSettings,
    WifiSettings,
    LocationSettings,
    PowerSettings,
    LanguageSettings,
    About,
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tab {
    #[default]
    Appearance,
    Glass,
    Dock,
    Bar,
    Music,
    Notices,
    Desktop,
    Widgets,
    Plugins,
    Launcher,
    Snow,
    Updates,
    General,
}

/// How far a newer version has come.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Update {
    /// Nobody has asked yet.
    #[default]
    Unknown,
    /// This copy is not one of those that replace themselves.
    Built,
    Looking,
    Latest,
    /// Here, and only waiting for a good moment.
    Ready(String),
    Silent,
    Broken(String),
    /// It was put in place, and yet it is not there.
    Missed(String),
}

/// What the full screen asks before the computer goes out.
#[derive(Clone, Debug, PartialEq)]
pub struct Leaving {
    pub op: SystemOp,
    /// Seconds before it goes ahead by itself, and how many there were.
    pub left: Option<(u32, u32)>,
    /// The programs that are still open.
    pub open: Vec<(String, Option<IconId>)>,
}

/// What can be done in a terminal or a file window.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Tab(usize),
    CloseTab(usize),
    NewTab,
    /// The other kinds of tab there are.
    Shells,
    /// A tab with this shell.
    Shell(usize),
    Minimize,
    Maximize,
    Close,
    /// Go on although something is still running, or not.
    Sure(bool),
    Copy,
    Paste,
    SelectAll,

    /// This folder. Empty: the computer itself.
    Go(String),
    /// Through the folders seen before: -1 or 1.
    Travel(i32),
    Up,
    Reload,
    EditPath,
    Filter,
    Sort(Sort),
    /// As pictures rather than rows.
    Pictures(bool),
    /// One of the files in sight.
    Pick(usize),
    Open,
    OpenInTab,
    OpenTerminal,
    Cut,
    Rename,
    Trash,
    NewFolder,
    Properties,
    /// The menu of Windows for the same file.
    More,
    /// Hidden files too.
    Hidden(bool),

    Music(Tune),
    Servers(Wish),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Launcher,
    App,
    Trash,
}

#[derive(Clone, PartialEq, Debug)]
pub struct DockItem {
    pub key: String,
    pub name: String,
    pub icon: Option<IconId>,
    pub kind: ItemKind,
    pub pinned: bool,
    /// Has a window open; for the trash, holds something.
    pub running: bool,
    /// Owns the window in front.
    pub active: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Link {
    #[default]
    Offline,
    Ethernet,
    /// Signal, 0..=3.
    Wifi(u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Battery {
    pub level: f32,
    pub charging: bool,
    pub plugged: bool,
    /// Minutes left on battery, when Windows has an opinion.
    pub left: Option<u32>,
    pub saver: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sound {
    pub level: f32,
    pub muted: bool,
}

#[derive(Clone, Debug, Default)]
pub struct TrayIcon {
    pub key: u32,
    pub icon: Option<IconId>,
    /// Its picture is good at any size, and not only at the one it was drawn for.
    pub fine: bool,
    /// It only tells the charge of something: how much is left, 0..=1.
    pub level: Option<f32>,
    pub tip: String,
    pub program: String,
    /// In the bar rather than behind the arrows, if there is room.
    pub shown: bool,
}

impl TrayIcon {
    pub fn label(&self) -> &str {
        if self.tip.is_empty() { &self.program } else { &self.tip }
    }
}

/// The drop with the music.
#[derive(Clone, Copy, Debug, Default)]
pub struct Isle {
    pub shut: Island,
    pub open: Island,
    pub title: bool,
    pub sound: bool,
    pub others: bool,
    /// How plain the bar is where it opens, and how tall: that is what its top is in front of.
    pub plain: (f32, f32),
}

impl Isle {
    pub fn of(c: &oedess_core::config::Bar) -> Self {
        Self {
            shut: c.island,
            open: c.island_open,
            title: c.island_title,
            sound: c.island_sound,
            others: c.island_others,
            plain: (0.0, 0.0),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Bar {
    pub app: String,
    /// The window in front stays above the others.
    pub on_top: bool,
    /// It has lent us its title bar: its buttons are ours to show.
    pub merged: bool,
    /// What the drop with the music is made of, when it is in the middle of the bar: its panel opens out of it.
    pub island: Option<Isle>,
    /// The timer is in that drop, rather than beside the dock.
    pub counts: bool,
    pub has_window: bool,
    /// Titles of the application's own menus; empty when it has none that can be read.
    pub menus: Vec<String>,
    pub date: String,
    pub time: String,
    pub link: Link,
    pub battery: Option<Battery>,
    pub sound: Option<Sound>,
    pub input: String,
    pub pads: Vec<Pad>,
    pub phones: Vec<Phone>,
    /// Phone Link is installed.
    pub phone_link: bool,
    pub tray: Vec<TrayIcon>,
    /// How many of them fit in the bar whose arrows were clicked.
    pub tray_room: usize,
}

impl Bar {
    /// Icons for the bar, then those left behind the arrows, when `room` of them fit.
    pub fn tray_split(&self, room: usize) -> (Vec<&TrayIcon>, Vec<&TrayIcon>) {
        let mut n = 0;
        self.tray.iter().partition(|t| {
            n += t.shown as usize;
            t.shown && n <= room
        })
    }
}

/// A phone at the end of a cable.
#[derive(Clone, Debug, PartialEq)]
pub struct Phone {
    /// As Windows calls it.
    pub id: String,
    pub name: String,
    /// Out of a hundred.
    pub battery: Option<u8>,
    pub charging: bool,
    /// Used and whole. `None`: it is locked, or only charging.
    pub room: Option<(u64, u64)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pad {
    pub name: String,
    /// The number games know it by, from 1. Not all of them have one.
    pub seat: Option<u8>,
    pub charge: Charge,
    /// Its Bluetooth address, when it is connected that way.
    pub radio: Option<u64>,
}

/// Something paired over Bluetooth.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub id: String,
    /// Its address, over the older kind of Bluetooth.
    pub radio: Option<u64>,
    pub name: String,
    pub kind: DeviceKind,
    pub on: bool,
    /// Out of a hundred.
    pub level: Option<u8>,
    /// It has been asked to come or to leave.
    pub waits: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeviceKind {
    Headphones,
    Speaker,
    Phone,
    Keyboard,
    Mouse,
    Pad,
    #[default]
    Other,
}

impl DeviceKind {
    /// Only these can be called: the others come by themselves.
    pub fn sounds(self) -> bool {
        matches!(self, Self::Headphones | Self::Speaker)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Charge {
    Wired,
    /// 0 = empty ..= 3 = full. Controllers are no more precise than that.
    Level(u8),
    Unknown,
}

#[derive(Clone, Debug)]
pub struct Process {
    pub name: String,
    pub pid: u32,
    /// How many of them run under that name.
    pub count: u32,
    pub icon: Option<IconId>,
    /// Share of the whole processor, 0..=1.
    pub cpu: f32,
    pub memory: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub cpu_name: String,
    pub cpu: History<SAMPLES>,
    pub cores: Vec<f32>,
    pub by_cpu: Vec<Process>,
    pub mem: History<SAMPLES>,
    pub mem_used: u64,
    pub mem_total: u64,
    pub by_memory: Vec<Process>,
    pub modules: Vec<MemoryModule>,
    /// `None` until it is looked at, or when there is no graphics card.
    pub card: Option<Card>,
    pub card_name: String,
    pub gpu: History<SAMPLES>,
    /// Of the graphics card, 0..=1 for 0..=100 °C.
    pub heat: History<SAMPLES>,
    /// Of the processor, when a program that can read it is running.
    pub cpu_heat: Option<f32>,
    pub cpu_heats: History<SAMPLES>,
    /// Otherwise one that could, and where it is.
    pub cpu_reader: Option<(&'static str, String)>,
    /// See `thermometer::state`.
    pub cpu_own: Option<bool>,
    /// Whether the temperatures of the processor and of the graphics card show in the bar and on the desktop.
    pub heat_shown: [bool; 2],
}

impl Stats {
    /// The temperature of the processor, where one may not want it.
    pub fn cpu_heat_shown(&self) -> Option<f32> {
        self.cpu_heat.filter(|_| self.heat_shown[0])
    }

    pub fn gpu_heat_shown(&self) -> Option<f32> {
        self.card?.heat.filter(|_| self.heat_shown[1])
    }
}

/// Slow things, answered by a helper thread while a panel that shows them is open.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Control {
    /// `None`: this computer has no such radio.
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
    pub brightness: Option<f32>,
    pub media: Option<Media>,
    /// Do not disturb. `None`: this Windows does not say.
    pub focus: Option<bool>,
}

/// How far the countdown is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticking {
    pub left: u32,
    pub total: u32,
    pub runs: bool,
}

/// A program one is talking through.
#[derive(Clone, Debug)]
pub struct Call {
    pub app: String,
    /// What starts it, and what its picture goes by.
    pub key: String,
    pub icon: Option<IconId>,
    pub since: std::time::Instant,
    /// By us.
    pub muted: bool,
    pub volume: Option<f32>,
}

impl Call {
    pub fn lasted(&self) -> u32 {
        self.since.elapsed().as_secs() as u32
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub playing: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Connection {
    pub name: String,
    pub adapter: String,
    pub address: String,
    /// Bytes per second.
    pub down: f64,
    pub up: f64,
    pub networks: Vec<Network>,
    /// Windows refuses to list networks to programs without access to the location.
    pub denied: bool,
    /// There is a Wi-Fi adapter to list networks with.
    pub wireless: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Network {
    pub name: String,
    /// 1..=3
    pub bars: u8,
    pub secured: bool,
    pub connected: bool,
    /// Windows remembers its password.
    pub known: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Calendar {
    pub today: Date,
    /// Any day of the month on display.
    pub shown: Date,
    /// First column, 0 = Monday.
    pub first: u32,
    /// `vendredi 26 décembre`
    pub long: String,
    /// `décembre 2026`
    pub title: String,
    /// Column headings, starting on `first`.
    pub days: Vec<String>,
    /// The day whose events are listed, and its name.
    pub picked: Date,
    pub picked_long: String,
    /// Days of the page with something planned, and what is on the one picked.
    pub busy: Vec<Date>,
    pub list: Vec<Event>,
}

/// Whether the calendar of the user can be read.
#[derive(Clone, Copy, Debug, Default)]
pub struct Agenda {
    /// There is an address to read it from.
    pub linked: bool,
    pub failed: bool,
}

/// The one of a Microsoft account.
#[derive(Clone, Copy, Debug, Default)]
pub struct Outlook {
    /// One can sign in.
    pub offered: bool,
    /// The browser is open on the page of Microsoft.
    pub asking: bool,
    pub on: bool,
    pub trouble: Option<Trouble>,
}

impl Model {
    /// There is a calendar to show the events of, or there was one until the user had to sign in again.
    pub fn has_agenda(&self) -> bool {
        self.agenda.linked || self.outlook.on || self.outlook.trouble == Some(Trouble::Again)
    }
}

#[derive(Clone, Debug)]
pub struct Program {
    pub name: String,
    pub target: String,
    /// What its windows go by.
    pub key: String,
    /// `name`, ready to be searched.
    pub folded: String,
}

/// What the launcher can do besides starting programs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    ShutDown,
    Restart,
    Sleep,
    Lock,
    SignOut,
    Settings,
    WindowsSettings,
    TaskManager,
    Screenshot,
    DarkMode,
    Mute,
    Screens,
    About,
    Update,
    Snow,
    Timer,
    Bluetooth,
    Focus,
    Record,
    /// One of the settings.
    Page(Tab),
}

/// One answer of the launcher.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    /// By its place in `programs`.
    Program(usize),
    Tool(Tool),
    /// By its place in `files`.
    File(usize),
    Web,
}

/// A file that answers what is typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub path: String,
    pub name: String,
    pub folder: bool,
    /// Where it is, how large it is.
    pub about: String,
}

#[derive(Clone, Debug, Default)]
pub struct Launcher {
    /// The program on its way to the dock, by its target, and the pointer that takes it there.
    pub held: Option<(String, (f32, f32))>,
    pub query: String,
    /// All of it is selected: what is typed next takes its place.
    pub selected: bool,
    pub page: usize,
    pub programs: Vec<Program>,
    /// What answers the query, best first.
    pub found: Vec<Hit>,
    /// The query is a sum: this is what it makes.
    pub sum: Option<f64>,
    /// So is this: a countdown, in seconds.
    pub timer: Option<u32>,
    pub only: Only,
    /// What Windows has found for what was typed a moment ago.
    pub files: Vec<Found>,
    /// It is still looking.
    pub looking: bool,
    /// Whether files are looked for at all.
    pub finds: bool,
    pub web: Engine,
    /// Settings, lock, shut down and the like at its foot, and actions among the answers.
    pub buttons: bool,
    pub commands: bool,
    /// The first page, while nothing is written: indices into `programs`.
    pub favorites: Vec<usize>,
    pub recent: Vec<usize>,
    pub loaded: bool,
    /// Pictures of the programs on display, by target.
    pub icons: std::collections::HashMap<String, IconId>,
}

#[derive(Clone, Debug, Default)]
pub struct About {
    pub computer: String,
    pub windows: String,
    pub graphics: String,
    pub screens: String,
    /// Minutes since the computer started.
    pub uptime: u64,
    /// Bytes on the system drive: free, total.
    pub disk: (u64, u64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct DeskFile {
    pub path: String,
    pub name: String,
    pub folder: bool,
}

/// An icon on its way from the panel to the bar.
pub struct Pulled {
    pub key: u32,
    pub at: (f32, f32),
}

pub struct Playing {
    pub track: Track,
    pub cover: Option<IconId>,
    /// Of that cover, at large.
    pub tone: Option<oedess_core::color::Color>,
    /// When `track.position` was true.
    pub since: std::time::Instant,
    /// Of the player alone, once it has made a sound.
    pub volume: Option<f32>,
}

impl Playing {
    pub fn now(&self) -> f32 {
        let t = self.track.position + if self.track.playing { self.since.elapsed().as_secs_f32() } else { 0.0 };
        t.min(self.track.length)
    }
}

/// Another player has come on display.
pub struct Swap {
    pub at: std::time::Instant,
    /// Where it was among the others, if it was there.
    pub from: Option<usize>,
    /// The one that has left its place, by `Track::source`.
    pub left: String,
}

impl Swap {
    const TIME: f32 = 0.42;

    /// From 0, everything where it was, to 1, everything in its place.
    pub fn progress(&self) -> f32 {
        1.0 - (1.0 - (self.at.elapsed().as_secs_f32() / Self::TIME).min(1.0)).powi(3)
    }
}

pub struct Weather {
    pub city: String,
    pub now: f32,
    /// WMO code, 0 for a clear sky.
    pub code: u8,
    pub daylight: bool,
    pub high: f32,
    pub low: f32,
    /// The next ones.
    pub hours: Vec<Hour>,
    /// Sunrise and sunset, in minutes, today and tomorrow.
    pub sun: Vec<(u32, u32)>,
    /// Seconds between the time there and universal time.
    pub offset: i32,
}

pub struct Hour {
    pub hour: u32,
    pub code: u8,
    pub daylight: bool,
    pub heat: f32,
}

pub struct WorldClock {
    pub name: &'static str,
    /// Since midnight there.
    pub minutes: u32,
    /// -1 when it is still yesterday there, 1 when it is already tomorrow.
    pub day: i32,
    /// Minutes ahead of here.
    pub ahead: i32,
}

pub struct Drive {
    /// `C:`
    pub name: String,
    pub free: u64,
    pub total: u64,
}

/// Bytes per second.
#[derive(Default)]
pub struct Traffic {
    pub down: f32,
    pub up: f32,
    pub past: History<SAMPLES>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lit {
    On,
    /// Under a black window.
    Black,
    /// Out of the desktop.
    Off,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Display {
    pub device: String,
    /// Left, top, right, bottom, when everything is on.
    pub place: [f32; 4],
    pub state: Lit,
}

#[derive(Default)]
pub struct Model {
    pub displays: Vec<Display>,
    /// Turning a monitor off takes it out of the desktop.
    pub disable: bool,
    pub dock: Vec<DockItem>,
    pub bar: Bar,
    pub stats: Stats,
    pub control: Control,
    /// Its round buttons, whether they are being arranged, and the one that is in the hand.
    pub tiles: Vec<Switch>,
    pub arranging: bool,
    pub held: Option<Switch>,
    pub devices: Vec<Device>,
    pub timer: Option<Ticking>,
    /// The minutes its panel proposes.
    pub aim: u32,
    pub call: Option<Call>,
    pub connection: Connection,
    /// Received bytes per second, 0..=1 of the highest seen.
    pub traffic: History<SAMPLES>,
    pub calendar: Calendar,
    pub launcher: Launcher,
    pub about: About,
    /// Everything that runs, while the task manager is open.
    pub tasks: Vec<Process>,
    pub playing: Option<Playing>,
    /// The other players, those one can hear first.
    pub others: Vec<Playing>,
    pub swap: Option<Swap>,
    pub weather: Option<Weather>,
    pub weather_failed: bool,
    /// Hours and minutes.
    pub clock: (u32, u32),
    /// Universal time, in minutes since midnight.
    pub utc: u32,
    pub world: Vec<WorldClock>,
    /// What widgets look like, where that is not as usual.
    pub looks: std::collections::HashMap<Widget, WidgetLook>,
    pub drives: Vec<Drive>,
    pub flow: Traffic,
    pub files: Vec<DeskFile>,
    pub desk_icons: std::collections::HashMap<String, IconId>,
    /// Files of the desktop that are selected.
    pub picked: Vec<String>,
    /// The latest first.
    pub notices: Vec<Notice>,
    /// Windows does not let us read them.
    pub notices_denied: bool,
    /// The one being given a name.
    pub naming: Option<(String, Field)>,
    pub agenda: Agenda,
    pub outlook: Outlook,
    pub leaving: Option<Leaving>,
    pub update: Update,
    /// It has been asked to snow.
    pub snows: bool,
    pub pulled: Option<Pulled>,
    /// How loud the player has just been, the latest first. `None` while nothing can be heard of it.
    pub pulse: Option<[f32; 3]>,
    pub dark: bool,
    pub autostart: bool,
    /// Prism Launcher is installed.
    pub prism: bool,
    /// How our theme stands in Firefox, if there is one on this PC.
    pub firefox: Option<State>,
    /// It could not be put on or taken off.
    pub firefox_failed: bool,
    /// The same in Discord, and what stands in the way.
    pub discord: Option<discord::State>,
    pub discord_waits: Option<discord::Wait>,
    /// The same in SteamInRust.
    pub steam: Option<steam::State>,
    pub steam_waits: Option<steam::Wait>,
    /// Windows is set to show no animations.
    pub motionless: bool,
    pub config_error: Option<String>,
}

/// What is asked about our theme for Discord, or for Steam.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dress {
    /// Says first what there is to know. Looking at another page is a no.
    Warn,
    On,
    Off,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_that_do_not_fit_go_behind_the_arrows() {
        let tray = [true, false, true, true].iter().enumerate();
        let bar =
            Bar { tray: tray.map(|(i, &shown)| TrayIcon { key: i as u32, shown, ..TrayIcon::default() }).collect(), ..Bar::default() };
        let keys = |room| {
            let (a, b) = bar.tray_split(room);
            [a, b].map(|v| v.iter().map(|t| t.key).collect::<Vec<_>>())
        };
        assert_eq!(keys(9), [vec![0, 2, 3], vec![1]]);
        assert_eq!(keys(2), [vec![0, 2], vec![1, 3]]);
        assert_eq!(keys(0), [vec![], vec![0, 1, 2, 3]]);
    }
}
