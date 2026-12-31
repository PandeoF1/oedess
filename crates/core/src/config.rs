//! User configuration (`config.toml`).
//!
//! Every field has a default, unknown keys are ignored and out-of-range numbers are clamped, so a typo never prevents the
//! shell from starting. `None` means "whatever the chosen style says".

use std::collections::{BTreeMap, HashMap};

use crate::text::Lang;
use serde::Deserialize;

use toml_edit::{DocumentMut, Item, Table, Value};

macro_rules! choice {
    ($(#[$m:meta])* $name:ident { $(#[$fm:meta])* $first:ident = $fs:literal $(, $(#[$vm:meta])* $v:ident = $s:literal)* $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
        pub enum $name { $(#[$fm])* #[default] #[serde(rename = $fs)] $first $(, $(#[$vm])* #[serde(rename = $s)] $v)* }
        impl $name {
            pub const ALL: &[Self] = &[Self::$first $(, Self::$v)*];
            pub fn key(self) -> &'static str { match self { Self::$first => $fs $(, Self::$v => $s)* } }
        }
    };
}

choice!(
    /// Overall look.
    Style { Onde = "onde", Cupertino = "cupertino", Ilots = "ilots", Cristal = "cristal", Aurore = "aurore" }
);
choice!(Appearance { Auto = "auto", Dark = "dark", Light = "light" });
choice!(
    /// What the glass shows.
    GlassMode {
        /// Refracted wallpaper (computed once), plus the system's own live blur when a window is behind.
        Hybrid = "hybrid",
        /// Refracts everything behind, windows and videos included, by capturing the screen.
        Live = "live",
        /// Plain translucent colour.
        Solid = "solid",
    }
);
choice!(
    /// What the drop with the music is made of, in the middle of the bar.
    Island {
        /// Black. Once open, it clears up towards the bottom.
        Black = "black",
        Glass = "glass",
        /// The cover of the track, out of focus.
        Cover = "cover",
    }
);
choice!(
    /// The light that lies on the window of the music.
    Ambience {
        /// The colours of the cover, from two corners.
        Cover = "cover",
        /// That of the controls.
        Accent = "accent",
        /// The glass alone.
        None = "none",
    }
);
choice!(
    /// What stands on the left of the music.
    Side { Wide = "wide", Slim = "slim", Off = "off" }
);
choice!(
    /// What plays the music: the player that Spotify makes for pages, which only wants the account, or Soloist, which weighs next to
    /// nothing and wants a key.
    Sound { Web = "web", Soloist = "soloist" }
);
choice!(
    /// Where the buttons of the music are.
    Deck { Bottom = "bottom", Top = "top" }
);
choice!(
    /// What the first page of the music shows, in the order of the file.
    Row { Recent = "recent", Playlists = "playlists", Songs = "songs", Artists = "artists", Albums = "albums" }
);
choice!(
    /// Where the glass is.
    Spot { All = "all", Dock = "dock", Bar = "bar", Panels = "panels", Windows = "windows", Music = "music", Desktop = "desktop" }
);
choice!(
    /// What can be set about the glass.
    Knob {
        Refraction = "refraction",
        Blur = "blur",
        Tint = "tint",
        TintColor = "tint_color",
        Dispersion = "dispersion",
        Edge = "edge",
        Shine = "shine",
        Vivid = "vivid",
    }
);
choice!(
    /// What the bar is, whatever the style.
    Shape {
        /// As the style has it.
        Auto = "auto",
        /// One line, right on the wallpaper.
        Line = "line",
        /// Pieces of glass that float.
        Islands = "islands",
    }
);
choice!(IconLook {
    Tile = "tile",
    Natural = "natural",
    Mono = "mono",
    Tinted = "tinted",
    /// Each on a small lens of its own.
    Lens = "lens",
});
choice!(
    /// The round buttons of the control centre, as they come.
    Switch {
        Dark = "dark-mode", Screenshot = "screenshot", Displays = "displays", ScreensOff = "screens-off", Focus = "focus",
        Record = "record", Timer = "timer", Lock = "lock", Settings = "settings", Tasks = "task-manager", Snow = "snow",
    }
);
choice!(
    /// Who is asked when one looks for something on the web. Nothing is sent before that.
    Engine {
        Google = "google", DuckDuckGo = "duckduckgo", Bing = "bing", Qwant = "qwant", Ecosia = "ecosia",
        None = "none",
    }
);

impl Engine {
    pub fn name(self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::DuckDuckGo => "DuckDuckGo",
            Self::Bing => "Bing",
            Self::Qwant => "Qwant",
            Self::Ecosia => "Ecosia",
            Self::None => "",
        }
    }

    /// The page that answers `query`.
    pub fn page(self, query: &str) -> Option<String> {
        let page = match self {
            Self::Google => "https://www.google.com/search?q=",
            Self::DuckDuckGo => "https://duckduckgo.com/?q=",
            Self::Bing => "https://www.bing.com/search?q=",
            Self::Qwant => "https://www.qwant.com/?q=",
            Self::Ecosia => "https://www.ecosia.org/search?q=",
            Self::None => return None,
        };
        let plain = |b: u8| b.is_ascii_alphanumeric() || b"-_.~".contains(&b);
        let query = query.trim().bytes().map(|b| if plain(b) { (b as char).to_string() } else { format!("%{b:02X}") });
        Some(query.fold(page.to_owned(), |all, c| all + &c))
    }
}
choice!(
    Visibility {
        /// There, until a window needs the place. Comes back when the pointer touches the edge.
        Smart = "smart",
        /// Windows never go under it.
        Always = "always",
        /// Above the windows, always.
        Overlay = "overlay",
        /// Only when the pointer touches the edge.
        AutoHide = "auto-hide",
    }
);
choice!(
    /// Side of the screen the dock is attached to.
    Edge { Bottom = "bottom", Left = "left", Right = "right" }
);
choice!(
    /// On which monitors something is shown.
    Screens { All = "all", Primary = "primary" }
);
choice!(
    /// On which monitor something shows for a moment.
    Place { Primary = "primary", Pointer = "pointer" }
);
choice!(
    /// How one is asked before the computer goes out.
    Confirm {
        /// Over the whole screen, whatever one came from.
        Screen = "screen",
        /// The menu wants a second click.
        Click = "click",
        Never = "never",
    }
);
choice!(
    /// What becomes of a new version.
    Upgrade {
        /// It puts itself in place while nobody is using the computer.
        Auto = "auto",
        /// It waits to be told.
        Notify = "notify",
        /// Nobody is asked whether there is one.
        Off = "off",
    }
);
choice!(
    /// The glass that reflects the pointer.
    Mirror { Off = "off", Control = "control", All = "all" }
);
choice!(
    /// Where the menu bar puts its ends on a very wide screen.
    Wide {
        /// In the corners.
        Edges = "edges",
        /// Above the middle of the screen, where one actually looks.
        Center = "center",
    }
);
choice!(
    /// In the order they fill the desktop.
    Widget {
        Weather = "weather", World = "world-clocks", Media = "music", Calendar = "calendar", Sun = "sun", Clock = "clock",
        Network = "network", System = "system", Disks = "disks", Date = "date", Dial = "dial", Memory = "memory",
    }
);
choice!(
    /// What a widget is written on.
    Ground {
        /// That of all the others.
        Glass = "glass",
        /// Glass with a colour: that of the sky, of the cover, or any other.
        Color = "color",
        /// The wallpaper itself.
        None = "none",
    }
);
choice!(
    /// Who shows the files of the desktop: Explorer, us, or nobody.
    DeskIcons { Windows = "windows", Own = "own", None = "none" }
);
choice!(
    /// Places whose time the world clocks can show.
    City {
        Paris = "paris", London = "london", NewYork = "new-york", Montreal = "montreal", LosAngeles = "los-angeles", Mexico = "mexico",
        SaoPaulo = "sao-paulo", Casablanca = "casablanca", Cairo = "cairo", Istanbul = "istanbul", Moscow = "moscow", Dubai = "dubai",
        Mumbai = "mumbai", Bangkok = "bangkok", Beijing = "beijing", Seoul = "seoul", Tokyo = "tokyo", Sydney = "sydney",
        Auckland = "auckland", Reunion = "reunion",
    }
);

impl City {
    pub fn name(self, l: Lang) -> &'static str {
        let (en, fr) = match self {
            Self::Paris => ("Paris", "Paris"),
            Self::London => ("London", "Londres"),
            Self::NewYork => ("New York", "New York"),
            Self::Montreal => ("Montreal", "Montréal"),
            Self::LosAngeles => ("Los Angeles", "Los Angeles"),
            Self::Mexico => ("Mexico City", "Mexico"),
            Self::SaoPaulo => ("São Paulo", "São Paulo"),
            Self::Casablanca => ("Casablanca", "Casablanca"),
            Self::Cairo => ("Cairo", "Le Caire"),
            Self::Istanbul => ("Istanbul", "Istanbul"),
            Self::Moscow => ("Moscow", "Moscou"),
            Self::Dubai => ("Dubai", "Dubaï"),
            Self::Mumbai => ("Mumbai", "Bombay"),
            Self::Bangkok => ("Bangkok", "Bangkok"),
            Self::Beijing => ("Beijing", "Pékin"),
            Self::Seoul => ("Seoul", "Séoul"),
            Self::Tokyo => ("Tokyo", "Tokyo"),
            Self::Sydney => ("Sydney", "Sydney"),
            Self::Auckland => ("Auckland", "Auckland"),
            Self::Reunion => ("Réunion", "La Réunion"),
        };
        if l == Lang::Fr { fr } else { en }
    }

    /// What Windows calls its time zone.
    pub fn zone(self) -> &'static str {
        match self {
            Self::Paris => "Romance Standard Time",
            Self::London => "GMT Standard Time",
            Self::NewYork | Self::Montreal => "Eastern Standard Time",
            Self::LosAngeles => "Pacific Standard Time",
            Self::Mexico => "Central Standard Time (Mexico)",
            Self::SaoPaulo => "E. South America Standard Time",
            Self::Casablanca => "Morocco Standard Time",
            Self::Cairo => "Egypt Standard Time",
            Self::Istanbul => "Turkey Standard Time",
            Self::Moscow => "Russian Standard Time",
            Self::Dubai => "Arabian Standard Time",
            Self::Mumbai => "India Standard Time",
            Self::Bangkok => "SE Asia Standard Time",
            Self::Beijing => "China Standard Time",
            Self::Seoul => "Korea Standard Time",
            Self::Tokyo => "Tokyo Standard Time",
            Self::Sydney => "AUS Eastern Standard Time",
            Self::Auckland => "New Zealand Standard Time",
            Self::Reunion => "Mauritius Standard Time",
        }
    }
}
choice!(Motion { Auto = "auto", Full = "full", Reduced = "reduced" });
choice!(
    /// Pieces of the menu bar.
    Module {
        Logo = "logo", App = "app", Menus = "menus", Media = "music", Tray = "tray", Cpu = "cpu", Memory = "memory", Gpu = "gpu", Pads = "gamepads", Phone = "phone", Volume = "volume",
        Network = "network", Battery = "battery", Input = "input", Search = "search", Notices = "notifications", Control = "control", Clock = "clock",
    }
);

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Of the file. What came with a version and is missing from a file that names it was taken out on purpose.
    pub version: u32,
    pub style: Style,
    pub appearance: Appearance,
    /// `"auto"` follows the Windows accent colour, otherwise `"#rrggbb"`.
    pub accent: String,
    /// How round the corners of panels are: 0.5 is what the style wants.
    pub roundness: Option<f32>,
    /// `"auto"`, `"fr"` or `"en"`.
    pub language: String,
    pub font: String,
    pub glass: Glass,
    pub motion: MotionCfg,
    pub dock: Dock,
    pub bar: Bar,
    pub launcher: Launcher,
    pub control: Control,
    pub desktop: Desktop,
    pub widgets: Widgets,
    pub weather: Weather,
    pub notifications: Notifications,
    pub calendar: Calendar,
    pub monitor: Monitor,
    pub apps: Apps,
    pub terminal: Terminal,
    pub music: Music,
    pub displays: Displays,
    pub plugins: Plugins,
    pub power: Power,
    pub updates: Updates,
    pub snow: Snow,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct Glass {
    pub mode: GlassMode,
    /// Come out of hiding while a screenshot is taken.
    pub screenshots: bool,
    pub mirror: Mirror,
    /// How hollow the middle of the small buttons is, 0..=1.
    pub hollow: f32,
    /// Everywhere, unless one of the following has its own say.
    #[serde(flatten)]
    pub all: Lens,
    pub dock: Lens,
    pub bar: Lens,
    pub panels: Lens,
    /// Settings, tasks, terminals and folders.
    pub windows: Lens,
    pub music: Lens,
    pub desktop: Lens,
}

/// The glass of one place. `None`: as everywhere, or else as the style wants. All go from 0 to 1.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Lens {
    pub refraction: Option<f32>,
    pub blur: Option<f32>,
    pub tint: Option<f32>,
    /// `#rrggbb`, or `auto` for the grey of the theme.
    pub tint_color: Option<String>,
    pub dispersion: Option<f32>,
    /// How wide the curved edge is. As for the next two, 0.5 is what the style wants.
    pub edge: Option<f32>,
    pub shine: Option<f32>,
    /// How strong the colours behind are.
    pub vivid: Option<f32>,
}

impl Glass {
    pub fn at(&self, spot: Spot) -> &Lens {
        match spot {
            Spot::All => &self.all,
            Spot::Dock => &self.dock,
            Spot::Bar => &self.bar,
            Spot::Panels => &self.panels,
            Spot::Windows => &self.windows,
            Spot::Music => &self.music,
            Spot::Desktop => &self.desktop,
        }
    }

    /// Where a setting is in the file.
    pub fn path(spot: Spot, knob: Knob) -> String {
        if spot == Spot::All { format!("glass.{}", knob.key()) } else { format!("glass.{}.{}", spot.key(), knob.key()) }
    }
}

impl Lens {
    pub fn number(&self, knob: Knob) -> Option<f32> {
        match knob {
            Knob::Refraction => self.refraction,
            Knob::Blur => self.blur,
            Knob::Tint => self.tint,
            Knob::Dispersion => self.dispersion,
            Knob::Edge => self.edge,
            Knob::Shine => self.shine,
            Knob::Vivid => self.vivid,
            Knob::TintColor => None,
        }
    }

    /// What this one says, and else the other.
    pub fn over(&self, other: &Self) -> Self {
        Self {
            refraction: self.refraction.or(other.refraction),
            blur: self.blur.or(other.blur),
            tint: self.tint.or(other.tint),
            tint_color: self.tint_color.clone().or(other.tint_color.clone()),
            dispersion: self.dispersion.or(other.dispersion),
            edge: self.edge.or(other.edge),
            shine: self.shine.or(other.shine),
            vivid: self.vivid.or(other.vivid),
        }
    }

    fn tidy(&mut self) {
        for v in
            [&mut self.refraction, &mut self.blur, &mut self.tint, &mut self.dispersion, &mut self.edge, &mut self.shine, &mut self.vivid]
        {
            clamp(v, 0.0, 1.0);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct MotionCfg {
    pub mode: Motion,
    pub speed: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct Dock {
    pub enabled: bool,
    pub icon_size: Option<f32>,
    pub magnification: Option<f32>,
    pub icons: Option<IconLook>,
    pub visibility: Visibility,
    pub position: Edge,
    pub screens: Screens,
    /// An icon that opens the launcher.
    pub launcher: bool,
    pub labels: bool,
    pub trash: bool,
    /// Executables, shortcuts or `shell:AppsFolder\...` ids. Empty = import the Windows taskbar pins.
    pub pinned: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub enabled: bool,
    pub hide_taskbar: bool,
    pub screens: Screens,
    pub ultrawide: Wide,
    /// Show the real menus of applications that have some.
    pub app_menus: bool,
    pub shape: Shape,
    pub height: Option<f32>,
    /// Hide the wallpaper behind the bar while a maximised window touches it.
    pub solid: bool,
    /// Take the title bar of maximised windows away: the bar right above shows the same name, and gets their buttons.
    pub merge_titles: bool,
    /// The drop with the music, and what it opens into.
    pub island: Island,
    pub island_open: Island,
    pub island_title: bool,
    /// Bars that follow the sound. Without them, nothing is drawn while music plays.
    pub island_sound: bool,
    /// The players that are not on display.
    pub island_others: bool,
    /// It opens as soon as the pointer stays on it, without a click.
    pub island_hover: bool,
    /// Windows date pattern, for example `ddd d MMM`. Empty hides the date.
    pub date: String,
    /// Windows time pattern, for example `HH:mm`.
    pub time: String,
    pub left: Vec<Module>,
    pub center: Vec<Module>,
    pub right: Vec<Module>,
    /// Programs whose notification icon was put in its place by hand, from left to right. The others follow.
    pub order: Vec<String>,
    /// Programs whose notification icon belongs in the bar, or behind the arrows. The others are decided for themselves.
    pub apps: BTreeMap<String, bool>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct Launcher {
    /// The Windows key, pressed alone, opens the launcher instead of the Start menu.
    pub windows_key: bool,
    /// Its first page shows what was opened last.
    pub recent: bool,
    /// Always in sight on its first page. The same names as in `dock.pinned`.
    pub favorites: Vec<String>,
    /// Settings, lock, sleep, restart and shut down, at its foot.
    pub buttons: bool,
    /// The same and a few others among the answers.
    pub commands: bool,
    /// It also does sums.
    pub sums: bool,
    /// The files that Windows knows are among the answers.
    pub files: bool,
    pub web: Engine,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct Control {
    /// Its round buttons, in order.
    pub tiles: Vec<Switch>,
}

impl Default for Control {
    fn default() -> Self {
        Self { tiles: Switch::ALL[..8].to_vec() }
    }
}

/// Before the computer goes out.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct Power {
    pub confirm: Confirm,
    /// Seconds before the question answers itself. 0: it waits.
    pub countdown: u32,
    /// Sleeping asks too.
    pub sleep: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Updates {
    pub mode: Upgrade,
}

/// For the fun of it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct Snow {
    pub enabled: bool,
    /// From a few flakes to a storm.
    pub amount: f32,
    pub size: f32,
    /// Below 0, towards the left.
    pub wind: f32,
    /// How deep it gets on windows and at the foot of the screen. 0: it does not settle.
    pub depth: f32,
    /// One can take it in hand.
    pub play: bool,
    pub screens: Screens,
}

impl Default for Power {
    fn default() -> Self {
        Self { confirm: Confirm::Screen, countdown: 0, sleep: false }
    }
}

impl Default for Snow {
    fn default() -> Self {
        Self { enabled: false, amount: 1.0, size: 1.0, wind: 0.2, depth: 0.5, play: true, screens: Screens::All }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Desktop {
    #[serde(deserialize_with = "desk_icons")]
    pub icons: DeskIcons,
}

/// It used to be a switch between Explorer and us.
fn desk_icons<'de, D: serde::Deserializer<'de>>(d: D) -> Result<DeskIcons, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Either {
        Switch(bool),
        Choice(DeskIcons),
    }
    Ok(match Either::deserialize(d)? {
        Either::Switch(own) => {
            if own {
                DeskIcons::Own
            } else {
                DeskIcons::Windows
            }
        }
        Either::Choice(c) => c,
    })
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct Notifications {
    /// Ours, instead of those of Windows.
    pub bubbles: bool,
    /// Also while a game or a film fills the screen.
    pub games: bool,
    /// A card beside the dock while one is on a call.
    pub calls: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Calendar {
    /// The private address of a calendar, in iCalendar format. Whoever knows it can read that calendar.
    pub address: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Weather {
    /// Nothing is asked to anybody while it is empty.
    pub city: String,
}

/// Cards on the desktop, below every window.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct Widgets {
    pub enabled: bool,
    pub items: Vec<Widget>,
    /// Of the world clocks. Four of them fit.
    pub cities: Vec<City>,
    /// What each looks like, where that is not as usual.
    pub looks: HashMap<Widget, WidgetLook>,
}

/// What one widget looks like.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct WidgetLook {
    /// Without one, what suits it: see `ground`.
    pub ground: Option<Ground>,
    /// Of the glass, when it has one: `auto` for its own, or `#rrggbb`.
    pub color: String,
    /// How much of that colour there is, 0.1..=1.
    pub strength: f32,
    /// Of what stands out: today, a level, a curve. `auto` or `#rrggbb`.
    pub accent: String,
}

impl Default for WidgetLook {
    fn default() -> Self {
        Self { ground: None, color: "auto".into(), strength: 0.65, accent: "auto".into() }
    }
}

impl WidgetLook {
    pub fn ground(&self, w: Widget) -> Ground {
        self.ground.unwrap_or(match w {
            Widget::Date => Ground::None,
            // The cover of what plays.
            Widget::Media => Ground::Color,
            _ => Ground::Glass,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct Monitor {
    /// Seconds between two samples while no panel is open.
    pub interval: f32,
    /// Show their temperature in the bar and on the desktop.
    pub cpu_temperature: bool,
    pub gpu_temperature: bool,
}

/// How monitors are turned off for a while.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Displays {
    /// Taken out of the desktop rather than covered in black.
    pub disable: bool,
}

/// Programs of ours that stand in for those of Windows.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct Apps {
    pub task_manager: bool,
    /// The list of windows of Alt+Tab.
    pub switcher: bool,
    pub switcher_screen: Place,
    /// A right click on the title bar of any window.
    pub title_menu: bool,
    /// The folders opened from here, and Win+E.
    pub files: bool,
}

/// The terminal made of glass.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct Terminal {
    /// The command to start. Empty: the best shell there is.
    pub shell: String,
    /// Empty: Cascadia Mono, which comes with Windows.
    pub font: String,
    pub size: f32,
    /// How plain the glass is behind the text, 0..=1.
    pub opacity: f32,
    /// Lines that are remembered.
    pub scrollback: u32,
}

impl Default for Terminal {
    fn default() -> Self {
        Self { shell: String::new(), font: String::new(), size: 13.0, opacity: 0.35, scrollback: 5000 }
    }
}

/// The window of the music: an account at Spotify, seen through our glass.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct Music {
    /// Of the application one has declared at Spotify, which wants one per person. No secret.
    pub client_id: String,
    pub sound: Sound,
    pub ambience: Ambience,
    /// How strong that light is, 0..=1.
    pub strength: f32,
    /// Colour of the controls: `cover`, `auto` for the one of oedess, or `#rrggbb`.
    pub accent: String,
    pub side: Side,
    /// How wide it is when it shows names, 200..=420.
    pub side_width: f32,
    pub player: Deck,
    /// How wide the covers are.
    pub covers: f32,
    /// More songs in sight.
    pub compact: bool,
    pub rows: Vec<Row>,
    /// The music goes on when the window is closed.
    pub background: bool,
    /// Its own glass. What is not there follows that of the other windows.
    pub glass: Lens,
}

impl Default for Music {
    fn default() -> Self {
        Self {
            client_id: String::new(),
            sound: Sound::Web,
            ambience: Ambience::Cover,
            strength: 0.5,
            accent: "cover".into(),
            side: Side::Wide,
            side_width: 244.0,
            player: Deck::Bottom,
            covers: 150.0,
            compact: false,
            rows: Row::ALL.to_vec(),
            background: true,
            glass: Lens::default(),
        }
    }
}

/// Several settings of the music at once.
pub struct Look {
    pub name: &'static str,
    /// Its colours, for its picture in the settings.
    pub ends: [u32; 2],
    /// What it writes, after `music.`. Nothing: back to what the style wants.
    pub sets: &'static [(&'static str, Option<Set>)],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Set {
    Number(f32),
    Text(&'static str),
}

const fn n(v: f32) -> Option<Set> {
    Some(Set::Number(v))
}

const fn t(v: &'static str) -> Option<Set> {
    Some(Set::Text(v))
}

/// Each says everything that another may have changed.
macro_rules! look {
    ($name:literal, $ends:expr, $ambience:literal, $strength:literal, $accent:literal, $refraction:expr, $blur:expr, $tint:expr, $color:expr, $shine:expr) => {
        Look {
            name: $name,
            ends: $ends,
            sets: &[
                ("ambience", t($ambience)),
                ("strength", n($strength)),
                ("accent", t($accent)),
                ("glass.refraction", $refraction),
                ("glass.blur", $blur),
                ("glass.tint", $tint),
                ("glass.tint_color", $color),
                ("glass.shine", $shine),
                ("glass.dispersion", None),
                ("glass.edge", None),
                ("glass.vivid", None),
            ],
        }
    };
}

/// The first is that of oedess: it sets nothing of its own, and follows the settings as the terminal and the folders do.
/// The others are named after things one sees outside, the same in every language, and not as a `Style` is.
pub const LOOKS: [Look; 9] = [
    look!("Œdess", [0x5b8cff, 0x1b2436], "none", 0.5, "auto", None, None, None, None, None),
    look!("Prisma", [0xf08a5d, 0x6a4bd8], "cover", 0.5, "cover", None, None, None, None, None),
    look!("Glacier", [0xdff3ff, 0x7fb6d6], "none", 0.5, "cover", n(0.75), n(0.12), n(0.06), None, n(0.8)),
    look!("Lagoon", [0x2fe0a0, 0x7a5cff], "accent", 0.7, "#35e0a8", n(0.6), n(0.45), n(0.30), t("#0b1a2c"), n(0.7)),
    look!("Neon", [0xff3d9a, 0x3d7bff], "accent", 0.8, "#ff4fa3", n(0.6), n(0.5), n(0.45), t("#12081f"), n(1.0)),
    look!("Midnight", [0x6f8cff, 0x0a0f24], "accent", 0.35, "#7c9cff", n(0.4), n(0.6), n(0.72), t("#070b1a"), n(0.4)),
    look!("Sunset", [0xffb35c, 0xd8436b], "accent", 0.7, "#ff9d5c", n(0.55), n(0.5), n(0.38), t("#2a0f1c"), n(0.6)),
    look!("Forest", [0x9bdc7a, 0x17452f], "accent", 0.5, "#8fd873", n(0.5), n(0.5), n(0.42), t("#0b1f16"), n(0.5)),
    look!("Ink", [0x3a3d44, 0x0c0d10], "none", 0.5, "#f2f4f8", n(0.2), n(0.8), n(0.88), t("#0b0c0f"), n(0.2)),
];

impl Music {
    /// Whether this is what one sees, whatever else is set.
    pub fn wears(&self, look: &Look) -> bool {
        let same = |a: Option<f32>, b: Option<Set>| match (a, b) {
            (Some(a), Some(Set::Number(b))) => (a - b).abs() < 0.005,
            (None, None) => true,
            _ => false,
        };
        look.sets.iter().all(|(key, v)| match (*key, v) {
            ("ambience", Some(Set::Text(v))) => self.ambience.key() == *v,
            ("accent", Some(Set::Text(v))) => self.accent == *v,
            ("strength", v) => same(Some(self.strength), *v),
            ("glass.tint_color", v) => {
                self.glass.tint_color.as_deref() == v.and_then(|v| if let Set::Text(v) = v { Some(v) } else { None })
            }
            ("glass.refraction", v) => same(self.glass.refraction, *v),
            ("glass.blur", v) => same(self.glass.blur, *v),
            ("glass.tint", v) => same(self.glass.tint, *v),
            ("glass.shine", v) => same(self.glass.shine, *v),
            ("glass.dispersion", v) => same(self.glass.dispersion, *v),
            ("glass.edge", v) => same(self.glass.edge, *v),
            ("glass.vivid", v) => same(self.glass.vivid, *v),
            _ => false,
        })
    }
}

/// What oedess can do with other programs, when they are there.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct Plugins {
    /// The Minecraft instances of Prism Launcher are found in the launcher, and have their own icon in the dock.
    pub prism: bool,
    /// The servers one has on a Pterodactyl panel have a window of their own, found in the launcher.
    pub pterodactyl: bool,
}

impl Default for Plugins {
    fn default() -> Self {
        Self { prism: true, pterodactyl: false }
    }
}

impl Default for Apps {
    fn default() -> Self {
        Self { task_manager: true, switcher: true, switcher_screen: Place::Primary, title_menu: true, files: true }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: VERSION,
            style: Style::default(),
            appearance: Appearance::default(),
            accent: "auto".into(),
            roundness: None,
            language: "auto".into(),
            font: "Segoe UI Variable Text".into(),
            glass: Glass::default(),
            motion: MotionCfg::default(),
            dock: Dock::default(),
            bar: Bar::default(),
            launcher: Launcher::default(),
            control: Control::default(),
            desktop: Desktop::default(),
            widgets: Widgets::default(),
            weather: Weather::default(),
            notifications: Notifications::default(),
            calendar: Calendar::default(),
            monitor: Monitor::default(),
            apps: Apps::default(),
            terminal: Terminal::default(),
            music: Music::default(),
            displays: Displays::default(),
            plugins: Plugins::default(),
            power: Power::default(),
            updates: Updates::default(),
            snow: Snow::default(),
        }
    }
}

impl Default for Glass {
    fn default() -> Self {
        let own = Lens::default;
        Self {
            mode: GlassMode::Live,
            screenshots: true,
            mirror: Mirror::Control,
            hollow: 0.0,
            all: own(),
            dock: own(),
            bar: own(),
            panels: own(),
            windows: own(),
            music: own(),
            desktop: own(),
        }
    }
}

impl Default for MotionCfg {
    fn default() -> Self {
        Self { mode: Motion::Auto, speed: 1.0 }
    }
}

impl Default for Dock {
    fn default() -> Self {
        Self {
            enabled: true,
            icon_size: None,
            magnification: None,
            icons: None,
            visibility: Visibility::Smart,
            position: Edge::Bottom,
            screens: Screens::All,
            launcher: true,
            labels: true,
            trash: true,
            pinned: Vec::new(),
        }
    }
}

impl Default for Bar {
    fn default() -> Self {
        use Module::*;
        Self {
            enabled: true,
            hide_taskbar: true,
            screens: Screens::All,
            ultrawide: Wide::Edges,
            app_menus: true,
            shape: Shape::Auto,
            height: None,
            solid: true,
            merge_titles: false,
            island: Island::Black,
            island_open: Island::Glass,
            island_title: true,
            island_sound: true,
            island_others: true,
            island_hover: true,
            date: "ddd d MMM".into(),
            time: "HH:mm".into(),
            left: vec![Logo, App, Menus],
            center: vec![Media],
            right: vec![Tray, Memory, Cpu, Gpu, Pads, Phone, Volume, Network, Battery, Input, Search, Notices, Control, Clock],
            order: vec![],
            apps: BTreeMap::new(),
        }
    }
}

impl Default for Notifications {
    fn default() -> Self {
        Self { bubbles: true, games: false, calls: true }
    }
}

impl Default for Launcher {
    fn default() -> Self {
        Self {
            windows_key: true,
            recent: true,
            favorites: Vec::new(),
            buttons: true,
            commands: true,
            sums: true,
            files: true,
            web: Engine::Google,
        }
    }
}

impl Default for Widgets {
    fn default() -> Self {
        Self {
            enabled: false,
            items: Widget::ALL[..8].to_vec(),
            cities: vec![City::NewYork, City::London, City::Dubai, City::Tokyo],
            looks: HashMap::new(),
        }
    }
}

impl Default for Monitor {
    fn default() -> Self {
        Self { interval: 3.0, cpu_temperature: true, gpu_temperature: true }
    }
}

fn clamp(v: &mut Option<f32>, lo: f32, hi: f32) {
    *v = v.filter(|x| x.is_finite()).map(|x| x.clamp(lo, hi));
}

impl Config {
    /// Reads a configuration; the error is meant to be shown to the user.
    pub fn parse(src: &str) -> Result<Self, String> {
        let mut c: Self = toml_edit::de::from_str(src).map_err(|e| e.to_string())?;
        let g = &mut c.glass;
        [&mut g.all, &mut g.dock, &mut g.bar, &mut g.panels, &mut g.windows, &mut g.music, &mut g.desktop].into_iter().for_each(Lens::tidy);
        clamp(&mut c.roundness, 0.0, 1.0);
        clamp(&mut c.dock.icon_size, 24.0, 96.0);
        clamp(&mut c.dock.magnification, 1.0, 2.2);
        clamp(&mut c.bar.height, 22.0, 48.0);
        let within = |v: f32, lo: f32, hi: f32, or: f32| if v.is_finite() { v.clamp(lo, hi) } else { or };
        c.glass.hollow = within(c.glass.hollow, 0.0, 1.0, 0.0);
        let mut seen = Vec::new();
        c.control.tiles.retain(|t| {
            !seen.contains(t) && {
                seen.push(*t);
                true
            }
        });
        c.terminal.size = within(c.terminal.size, 7.0, 40.0, 13.0);
        c.terminal.opacity = within(c.terminal.opacity, 0.0, 1.0, 0.35);
        c.terminal.scrollback = c.terminal.scrollback.min(100_000);
        let m = &mut c.music;
        (m.strength, m.covers) = (within(m.strength, 0.0, 1.0, 0.5), within(m.covers, 110.0, 230.0, 150.0));
        m.side_width = within(m.side_width, 200.0, 420.0, 244.0);
        m.glass.tidy();
        c.widgets.looks.values_mut().for_each(|l| l.strength = within(l.strength, 0.1, 1.0, 0.65));
        c.power.countdown = c.power.countdown.min(120);
        let s = &mut c.snow;
        (s.amount, s.size) = (within(s.amount, 0.1, 2.0, 1.0), within(s.size, 0.5, 2.0, 1.0));
        (s.wind, s.depth) = (within(s.wind, -1.0, 1.0, 0.2), within(s.depth, 0.0, 1.0, 0.5));
        c.motion.speed = if c.motion.speed.is_finite() { c.motion.speed.clamp(0.25, 4.0) } else { 1.0 };
        c.monitor.interval = if c.monitor.interval.is_finite() { c.monitor.interval.clamp(0.5, 60.0) } else { 3.0 };
        Ok(c)
    }
}

/// Raised when something is added that files have to hear of.
pub const VERSION: u32 = 3;

/// Early versions wrote every default in the file, for lack of anything better: what those files say was never a choice. Later
/// ones added a key each time a default changed, which tells them apart. Returns the file to write, if it needs one.
pub fn upgrade(src: &str) -> Option<String> {
    let doc: DocumentMut = src.parse().ok()?;
    let old = Config::parse(src).ok()?;
    let mut new = src.to_owned();
    let mut set = |path: &str, v: Value| edit(&new, path, Some(v)).map(|s| new = s).ok();
    if doc.contains_key("dock") && !doc.contains_key("launcher") {
        set("launcher.windows_key", true.into())?;
        if old.dock.visibility == Visibility::Always {
            set("dock.visibility", Visibility::Smart.key().into())?;
        }
    }
    let five = [Widget::Clock, Widget::Weather, Widget::Media, Widget::System, Widget::Calendar];
    if old.widgets.items == [Widget::Clock, Widget::Calendar, Widget::System] || old.widgets.items == five {
        let all: toml_edit::Array = Widgets::default().items.iter().map(|w| w.key()).collect();
        set("widgets.items", all.into())?;
    }
    if doc.get("glass").is_some_and(|g| g.get("mode").is_some() && g.get("screenshots").is_none()) {
        set("glass.screenshots", true.into())?;
        if old.glass.mode == GlassMode::Hybrid {
            set("glass.mode", GlassMode::Live.key().into())?;
        }
    }
    // The graphics card, the controllers and the music came later: nobody left them out.
    use Module::*;
    let first = [Tray, Memory, Cpu, Volume, Network, Battery, Input, Search, Control, Clock];
    let second = [Tray, Memory, Cpu, Gpu, Pads, Volume, Network, Battery, Input, Search, Control, Clock];
    let third = [Media, Tray, Memory, Cpu, Gpu, Pads, Volume, Network, Battery, Input, Search, Control, Clock];
    if old.bar.right == first || old.bar.right == second || old.bar.right == third {
        if old.bar.center.is_empty() {
            set("bar.center", toml_edit::Array::from_iter([Media.key()]).into())?;
        }
        let all: toml_edit::Array = Bar::default().right.iter().map(|m| m.key()).collect();
        set("bar.right", all.into())?;
    }
    // The phone is newer still, and bars are arranged by now: beside the controllers, unless the file has already heard of it.
    let mut right = old.bar.right.clone();
    if !doc.contains_key("version")
        && ![first.as_slice(), &second, &third].contains(&right.as_slice())
        && ![&old.bar.left, &old.bar.center, &right].iter().any(|l| l.contains(&Phone))
        && let Some(i) = right.iter().position(|m| *m == Pads)
    {
        right.insert(i + 1, Phone);
        set("bar.right", right.iter().map(|m| m.key()).collect::<toml_edit::Array>().into())?;
        set("version", 2.into())?;
    }
    // Then the notifications, beside the control centre.
    let heard = doc.get("version").and_then(Item::as_integer).unwrap_or(0) >= 3;
    let now = Config::parse(&new).ok()?.bar;
    if !heard
        && doc.get("bar").is_some_and(|b| b.get("right").is_some())
        && ![&now.left, &now.center, &now.right].iter().any(|l| l.contains(&Notices))
        && let Some(i) = now.right.iter().position(|m| *m == Control)
    {
        let mut right = now.right;
        right.insert(i, Notices);
        let mut set = |path: &str, v: Value| edit(&new, path, Some(v)).map(|s| new = s).ok();
        set("bar.right", right.iter().map(|m| m.key()).collect::<toml_edit::Array>().into())?;
        set("version", (VERSION as i64).into())?;
    }
    // Editing puts the ends of lines in order: that alone is no reason to write the file again.
    (new != src.replace("\r\n", "\n") && new != src).then_some(new)
}

/// Sets `path` (`"dock.icon_size"`) in a TOML document, keeping the user's comments and formatting. `None` removes the key.
pub fn edit(src: &str, path: &str, value: Option<Value>) -> Result<String, String> {
    let mut doc: DocumentMut = src.parse().map_err(|e: toml_edit::TomlError| e.to_string())?;
    let (parents, key) = match path.rsplit_once('.') {
        Some((p, k)) => (Some(p), k),
        None => (None, path),
    };
    let mut table: &mut Table = doc.as_table_mut();
    for p in parents.into_iter().flat_map(|p| p.split('.')) {
        table =
            table.entry(p).or_insert_with(|| Item::Table(Table::new())).as_table_mut().ok_or_else(|| format!("`{p}` is not a table"))?;
    }
    match (value, table.get_mut(key)) {
        (Some(v), Some(Item::Value(old))) => {
            let decor = old.decor().clone();
            *old = v;
            *old.decor_mut() = decor;
        }
        (Some(v), _) => {
            table.insert(key, Item::Value(v));
        }
        (None, _) => {
            table.remove(key);
        }
    }
    Ok(doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_widget_has_its_own_look() {
        let src = "[widgets.looks.world-clocks]\nground = \"color\"\ncolor = \"#ff5a5f\"\nstrength = 7.0\n";
        let c = Config::parse(src).unwrap();
        let l = &c.widgets.looks[&Widget::World];
        assert_eq!((l.ground(Widget::World), l.color.as_str(), l.strength, l.accent.as_str()), (Ground::Color, "#ff5a5f", 1.0, "auto"));
        // As usual: glass for all, but for the date, which never had any, and the music, which has its cover.
        let usual = WidgetLook::default();
        let other: Vec<_> = Widget::ALL.iter().filter(|w| usual.ground(**w) != Ground::Glass).collect();
        assert_eq!(other, [&Widget::Media, &Widget::Date]);
        // What the settings write is what is read.
        let src = edit(src, "widgets.looks.weather.ground", Some(Ground::None.key().into())).unwrap();
        assert_eq!(Config::parse(&src).unwrap().widgets.looks[&Widget::Weather].ground, Some(Ground::None));
    }

    #[test]
    fn the_old_switch_of_the_desktop_still_works() {
        let icons = |v: &str| Config::parse(&format!("[desktop]\nicons = {v}")).map(|c| c.desktop.icons);
        assert_eq!(icons("true"), Ok(DeskIcons::Own));
        assert_eq!(icons("false"), Ok(DeskIcons::Windows));
        assert_eq!(icons("\"none\""), Ok(DeskIcons::None));
        assert!(icons("\"some\"").is_err());
    }

    #[test]
    fn empty_file_is_the_default() {
        assert_eq!(Config::parse("").unwrap(), Config::default());
    }

    #[test]
    fn numbers_are_clamped_and_unknown_keys_ignored() {
        let c = Config::parse("future = 1\n[dock]\nicon_size = 9000\n[glass]\nblur = -4\n[motion]\nspeed = nan").unwrap();
        assert_eq!((c.dock.icon_size, c.glass.all.blur, c.motion.speed), (Some(96.0), Some(0.0), 1.0));
    }

    #[test]
    fn a_storm_has_its_limits_and_a_question_does_not_last_forever() {
        let c = Config::parse("[snow]\namount = 40\nwind = -7\nsize = nan\n[power]\ncountdown = 9999\nconfirm = \"click\"").unwrap();
        assert_eq!((c.snow.amount, c.snow.wind, c.snow.size), (2.0, -1.0, 1.0));
        assert_eq!((c.power.countdown, c.power.confirm, c.updates.mode), (120, Confirm::Click, Upgrade::Auto));
    }

    #[test]
    fn each_place_has_its_own_glass() {
        let mut src = "# mine\n[glass]\nblur = 1 # a fog\n".to_owned();
        for spot in Spot::ALL {
            for knob in Knob::ALL.iter().filter(|k| **k != Knob::TintColor) {
                src = edit(&src, &Glass::path(*spot, *knob), Some(0.25.into())).unwrap();
            }
            src = edit(&src, &Glass::path(*spot, Knob::TintColor), Some("#102030".into())).unwrap();
        }
        let g = Config::parse(&src).unwrap().glass;
        for spot in Spot::ALL {
            assert!(Knob::ALL.iter().all(|k| *k == Knob::TintColor || g.at(*spot).number(*k) == Some(0.25)), "{spot:?}");
            assert_eq!(g.at(*spot).tint_color.as_deref(), Some("#102030"));
        }
        assert!(src.contains("# a fog"));
    }

    #[test]
    fn a_look_can_be_put_on_and_taken_off() {
        let mut src = "# mine\n[music]\ncovers = 180 # large\n".to_owned();
        let worn = |src: &str| LOOKS.iter().find(|l| Config::parse(src).unwrap().music.wears(l)).map(|l| l.name);
        assert_eq!(worn(&src), Some("Prisma"));
        for (i, look) in LOOKS.iter().enumerate().rev() {
            for (key, v) in look.sets {
                let v = v.map(|v| match v {
                    Set::Number(n) => (n as f64).into(),
                    Set::Text(t) => t.into(),
                });
                src = edit(&src, &format!("music.{key}"), v).unwrap();
            }
            let m = Config::parse(&src).unwrap().music;
            // One at a time, and it leaves the rest alone.
            assert_eq!(LOOKS.iter().position(|l| m.wears(l)), Some(i), "{}", look.name);
            assert!(m.covers == 180.0 && src.contains("# large"));
            // The first is that of the other windows, whatever they are set to.
            assert_eq!(i == 0, m.glass == Lens::default() && m.accent == "auto" && m.ambience == Ambience::None);
            assert!(["cover", "auto"].contains(&m.accent.as_str()) || crate::color::Color::parse(&m.accent).is_some());
        }
    }

    #[test]
    fn the_music_has_a_glass_of_its_own() {
        let c = Config::parse("[glass.windows]\nblur = 0.2\ntint = 0.3\n[music]\nstrength = 7\nglass.blur = 0.9").unwrap();
        let g = c.music.glass.over(&c.glass.windows);
        assert_eq!((g.blur, g.tint, c.music.strength), (Some(0.9), Some(0.3), 1.0));
    }

    #[test]
    fn a_button_is_there_once_and_there_may_be_none() {
        let tiles = |s: &str| Config::parse(&format!("[control]\ntiles = {s}")).unwrap().control.tiles;
        assert_eq!(tiles("[\"timer\", \"lock\", \"timer\"]"), [Switch::Timer, Switch::Lock]);
        assert!(tiles("[]").is_empty());
    }

    #[test]
    fn what_one_looks_for_does_not_break_the_address() {
        assert_eq!(Engine::DuckDuckGo.page(" été & co? ").unwrap(), "https://duckduckgo.com/?q=%C3%A9t%C3%A9%20%26%20co%3F");
        assert_eq!(Engine::None.page("x"), None);
        assert!(Engine::ALL.iter().all(|e| (*e == Engine::None) == e.name().is_empty()));
    }

    #[test]
    fn a_bad_choice_is_an_error_not_a_crash() {
        assert!(Config::parse("style = \"vista\"").unwrap_err().contains("vista"));
    }

    #[test]
    fn every_choice_round_trips_through_its_key() {
        for s in Style::ALL {
            assert_eq!(Config::parse(&format!("style = \"{}\"", s.key())).unwrap().style, *s);
        }
        for m in GlassMode::ALL {
            assert_eq!(Config::parse(&format!("[glass]\nmode = \"{}\"", m.key())).unwrap().glass.mode, *m);
        }
    }

    #[test]
    fn edits_keep_comments() {
        let src = "# mine\nstyle = \"onde\" # nice\n\n[dock]\nicon_size = 50.0\n";
        let out = edit(src, "style", Some("ilots".into())).unwrap();
        assert!(out.contains("# mine") && out.contains("style = \"ilots\" # nice"), "{out}");
        let out = edit(&out, "glass.blur", Some(0.5.into())).unwrap();
        assert_eq!(Config::parse(&out).unwrap().glass.all.blur, Some(0.5));
        let out = edit(&out, "dock.icon_size", None).unwrap();
        assert_eq!(Config::parse(&out).unwrap().dock.icon_size, None);
    }

    #[test]
    fn the_shipped_example_parses_and_equals_the_defaults() {
        let c = Config::parse(include_str!("../../../config.example.toml")).unwrap();
        assert_eq!(c, Config::default());
    }

    #[test]
    fn old_files_are_upgraded_once() {
        let old = "style = \"ilots\"\n[dock]\nvisibility = \"always\"  # comment\n";
        let new = upgrade(old).unwrap();
        let c = Config::parse(&new).unwrap();
        assert!(c.dock.visibility == Visibility::Smart && c.launcher.windows_key && c.style == Style::Ilots && new.contains("# comment"));
        assert!(upgrade(&new).is_none() && upgrade(include_str!("../../../config.example.toml")).is_none());
        // Whatever the ends of its lines: git and Notepad have their own ideas.
        let example = include_str!("../../../config.example.toml").replace("\r\n", "\n");
        assert!(upgrade(&example).is_none() && upgrade(&example.replace('\n', "\r\n")).is_none());
        let kept = upgrade("[dock]\nvisibility = \"overlay\"").unwrap();
        assert_eq!(Config::parse(&kept).unwrap().dock.visibility, Visibility::Overlay);
    }

    #[test]
    fn a_bar_that_was_never_arranged_gets_the_new_modules() {
        let old = "[bar]\nright = [\"tray\", \"memory\", \"cpu\", \"volume\", \"network\", \"battery\", \"input\", \"search\", \"control\", \"clock\"]\n";
        let new = upgrade(old).unwrap();
        assert_eq!(Config::parse(&new).unwrap().bar.right, Bar::default().right);
        assert!(upgrade(&new).is_none() && upgrade("[bar]\nright = [\"clock\"]\n").is_none());
    }

    #[test]
    fn an_arranged_bar_hears_of_the_phone_once() {
        let old = "[bar]\nright = [\"cpu\", \"gamepads\", \"clock\"]\n";
        let new = upgrade(old).unwrap();
        assert_eq!(Config::parse(&new).unwrap().bar.right, [Module::Cpu, Module::Pads, Module::Phone, Module::Clock]);
        // Taken out since: it stays out.
        let without = new.replace("\"phone\", ", "");
        assert!(without != new && upgrade(&new).is_none() && upgrade(&without).is_none());
    }

    #[test]
    fn an_arranged_bar_hears_of_the_notifications_once() {
        let old = "version = 2\n[bar]\nright = [\"cpu\", \"control\", \"clock\"]\n";
        let new = upgrade(old).unwrap();
        assert_eq!(Config::parse(&new).unwrap().bar.right, [Module::Cpu, Module::Notices, Module::Control, Module::Clock]);
        let without = new.replace("\"notifications\", ", "");
        assert!(without != new && upgrade(&new).is_none() && upgrade(&without).is_none());
    }

    #[test]
    fn glass_that_was_never_chosen_becomes_the_real_one() {
        let new = upgrade("[glass]\nmode = \"hybrid\"\n").unwrap();
        assert_eq!(Config::parse(&new).unwrap().glass.mode, GlassMode::Live);
        let chosen = new.replace("live", "hybrid");
        assert!(upgrade(&new).is_none() && upgrade(&chosen).is_none());
        let solid = upgrade("[glass]\nmode = \"solid\"\n").unwrap();
        assert_eq!(Config::parse(&solid).unwrap().glass.mode, GlassMode::Solid);
    }

    #[test]
    fn files_from_the_first_version_can_still_be_edited() {
        // They know nothing of the sections that came later.
        let old = "style = \"onde\"\n\n[dock]\nlabels = false\n";
        let new = edit(old, "widgets.enabled", Some(true.into())).and_then(|s| edit(&s, "dock.position", Some("left".into()))).unwrap();
        let c = Config::parse(&new).unwrap();
        assert!(c.widgets.enabled && !c.dock.labels && c.dock.position == Edge::Left && c.bar.screens == Screens::All);
    }
}
