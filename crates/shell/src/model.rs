//! What the views show. Filled by `sys` on a real desktop and by `preview` when rendering pictures.

use oedess_core::history::History;
use oedess_core::smbios::MemoryModule;

use crate::gfx::icons::IconId;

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
    CloseApp(String),
    FocusWindow(isize),
    OpenTrash,
    EmptyTrash,
    Menu(MenuKind),
    Panel(PanelKind),
    /// Keystroke sent to the application in front.
    Keys(&'static [u16]),
    Window(WindowOp),
    System(SystemOp),
    Volume(f32),
    ToggleMute,
    TrayClick(usize, bool),
    Set(&'static str, Setting),
    /// Forget every glass slider and follow the style again.
    ResetGlass,
    Tab(Tab),
    Autostart(bool),
    OpenConfig,
    OpenSettings,
    CloseSettings,
    Quit,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    Text(String),
    Number(f32),
    Flag(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKind {
    System,
    File,
    Edit,
    View,
    Window,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelKind {
    Cpu,
    Memory,
    Volume,
    Tray,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowOp {
    Minimize,
    Maximize,
    Left,
    Right,
    OnTop,
    Close,
    ShowDesktop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemOp {
    Settings,
    TaskManager,
    Search,
    QuickSettings,
    Calendar,
    NextInput,
    SoundSettings,
    NetworkSettings,
    PowerSettings,
    Lock,
    Sleep,
    Restart,
    ShutDown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Appearance,
    Glass,
    Dock,
    Bar,
    General,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    App,
    Trash,
}

#[derive(Clone, Debug)]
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
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sound {
    pub level: f32,
    pub muted: bool,
}

#[derive(Clone, Debug, Default)]
pub struct TrayIcon {
    pub icon: Option<IconId>,
    pub tip: String,
}

#[derive(Clone, Debug, Default)]
pub struct Bar {
    pub app: String,
    pub has_window: bool,
    pub date: String,
    pub time: String,
    pub link: Link,
    pub battery: Option<Battery>,
    pub sound: Option<Sound>,
    pub input: String,
    pub tray: Vec<TrayIcon>,
}

#[derive(Clone, Debug)]
pub struct Process {
    pub name: String,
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
}

#[derive(Clone, Debug, Default)]
pub struct Model {
    pub dock: Vec<DockItem>,
    pub bar: Bar,
    pub stats: Stats,
    pub autostart: bool,
    pub config_error: Option<String>,
}
