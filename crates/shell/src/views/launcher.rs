//! Every installed program, one keystroke away, and what one would otherwise look for in menus.

use oedess_core::color::Color;
use oedess_core::config::Engine;
use oedess_core::geom::Rect;
use oedess_core::text::{Lang, S};
use oedess_core::{search, sum, timer};

use super::dock::draw_icon;
use super::panel::{GAP, PAD};
use super::{power, settings};
use crate::gfx::atlas::{TextStyle, Weight};
use crate::gfx::draw::{Align, IconDraw};
use crate::gfx::glyphs::Glyph;
use crate::model::{Action, Hit, Launcher, Model, Only, PanelKind, Program, Setting, SystemOp, Tab, Tick, Tool};
use crate::sys::suite;
use crate::ui::{BODY, BODY_MEDIUM, CAPTION, Id, Node, Role, Ui, id};

pub const COLS: usize = 7;
const ROWS: usize = 4;

const CELL: (f32, f32) = (102.0, 100.0);
const FIELD: f32 = 44.0;
const FOOT: f32 = 26.0;
/// The same with buttons in it, and their size.
const TALL_FOOT: f32 = 40.0;
const BUTTON: f32 = 34.0;
const TITLE: f32 = 26.0;
/// What to look among, once something is written, and one answer that is not a program.
const STRIP: f32 = 38.0;
const LINE: f32 = 44.0;
/// Files beside the programs, and by themselves.
const FILES: usize = 4;
const ALONE: usize = 8;
const ICON: f32 = 52.0;
const QUERY: TextStyle = TextStyle::new(17.0, Weight::Regular);
const RESULT: TextStyle = TextStyle::new(56.0, Weight::Semibold);

impl Tool {
    pub const ALL: [Self; 32] = [
        Self::ShutDown,
        Self::Restart,
        Self::Sleep,
        Self::Lock,
        Self::SignOut,
        Self::Settings,
        Self::WindowsSettings,
        Self::TaskManager,
        Self::Screenshot,
        Self::DarkMode,
        Self::Mute,
        Self::Screens,
        Self::About,
        Self::Update,
        Self::Snow,
        Self::Timer,
        Self::Bluetooth,
        Self::Focus,
        Self::Record,
        Self::Page(Tab::Appearance),
        Self::Page(Tab::Glass),
        Self::Page(Tab::Dock),
        Self::Page(Tab::Bar),
        Self::Page(Tab::Music),
        Self::Page(Tab::Notices),
        Self::Page(Tab::Launcher),
        Self::Page(Tab::Desktop),
        Self::Page(Tab::Widgets),
        Self::Page(Tab::Plugins),
        Self::Page(Tab::Snow),
        Self::Page(Tab::Updates),
        Self::Page(Tab::General),
    ];

    /// Its picture, its name, and what else people call it, ready to be searched.
    pub fn face(self) -> (Glyph, S, &'static [&'static str]) {
        match self {
            Self::ShutDown => {
                (Glyph::Power, S::DoShutDown, &["shut down", "shutdown", "power off", "turn off", "eteindre", "arreter", "extinction"])
            }
            Self::Restart => (Glyph::Restart, S::DoRestart, &["restart", "reboot", "redemarrer", "relancer"]),
            Self::Sleep => (Glyph::Moon, S::DoSleep, &["sleep", "suspend", "veille", "suspendre", "dormir"]),
            Self::Lock => (Glyph::Padlock, S::DoLock, &["lock", "verrouiller"]),
            Self::SignOut => (Glyph::SignOut, S::DoSignOut, &["sign out", "log out", "logout", "deconnecter", "deconnexion"]),
            Self::Settings => (Glyph::Mark, S::OwnSettings, SETTINGS),
            Self::WindowsSettings => (Glyph::Gear, S::PlainSettings, &["windows settings", "control panel", "parametres windows"]),
            Self::TaskManager => (Glyph::Processor, S::TaskManager, &["task manager", "processes", "gestionnaire des taches", "processus"]),
            Self::Screenshot => (Glyph::Capture, S::Screenshot, &["screenshot", "snip", "capture d ecran"]),
            Self::DarkMode => (Glyph::Moon, S::DarkMode, &["dark mode", "light mode", "theme", "mode sombre", "mode clair"]),
            Self::Mute => (Glyph::Muted, S::Mute, &["mute", "unmute", "silence", "couper le son", "muet"]),
            Self::Screens => (Glyph::ScreenOff, S::TurnScreens, &["turn screens off", "monitors", "eteindre les ecrans", "ecrans"]),
            Self::About => (Glyph::Mark, S::ThisPc, &["about this pc", "a propos", "system information", "informations systeme"]),
            Self::Snow => {
                (Glyph::Snowman, S::TabSnow, &["snow", "let it snow", "snowman", "winter", "neige", "bonhomme de neige", "hiver"])
            }
            Self::Update => {
                (Glyph::Download, S::LookUpdates, &["check for updates", "update", "upgrade", "mise a jour", "nouvelle version"])
            }
            Self::Timer => (Glyph::Timer, S::Timer, &["timer", "countdown", "minuteur", "minuterie", "compte a rebours", "chronometre"]),
            Self::Bluetooth => (Glyph::Bluetooth, S::Bluetooth, &["bluetooth", "headphones", "headset", "casque", "ecouteurs", "enceinte"]),
            Self::Focus => {
                (Glyph::Quiet, S::Focus, &["do not disturb", "focus", "quiet", "concentration", "ne pas deranger", "tranquille"])
            }
            Self::Record => {
                (Glyph::Record, S::Record, &["record the screen", "screen recording", "film", "enregistrer l ecran", "filmer l ecran"])
            }
            Self::Page(t) => {
                let (_, glyph, name) = *settings::TABS.iter().find(|x| x.0 == t).unwrap();
                (glyph, name, settings::words(t))
            }
        }
    }

    pub fn action(self, m: &Model) -> Action {
        match self {
            Self::ShutDown => Action::Power(SystemOp::ShutDown),
            Self::Restart => Action::Power(SystemOp::Restart),
            Self::Sleep => Action::Power(SystemOp::Sleep),
            Self::SignOut => Action::Power(SystemOp::SignOut),
            Self::Lock => Action::System(SystemOp::Lock),
            Self::Settings => Action::OpenSettings,
            Self::Page(t) => Action::SettingsPage(t),
            Self::WindowsSettings => Action::System(SystemOp::Settings),
            Self::TaskManager => Action::System(SystemOp::TaskManager),
            Self::Screenshot => Action::System(SystemOp::Screenshot),
            Self::DarkMode => Action::DarkMode(!m.dark),
            Self::Mute => Action::ToggleMute,
            Self::Screens => Action::Panel(PanelKind::Displays),
            Self::About => Action::Panel(PanelKind::About),
            Self::Update => Action::LookForUpdate,
            Self::Snow => Action::Set("snow.enabled", Setting::Flag(!m.snows)),
            Self::Timer => Action::Panel(PanelKind::Timer),
            Self::Bluetooth => Action::Panel(PanelKind::Bluetooth),
            Self::Focus => Action::Focus,
            Self::Record => Action::Record,
        }
    }

    /// How well it answers `query`, already folded. More is asked of it than of a program, which wins when both do as well.
    pub fn score(self, query: &str, l: Lang) -> Option<i32> {
        if query.trim().chars().count() < 2 {
            return None;
        }
        let (_, name, words) = self.face();
        let answers = |q: &str| {
            let names = words.iter().copied();
            names.filter_map(|w| search::score(w, q)).chain(search::score(&search::fold(name.get(l)), q)).max()
        };
        let Self::Page(tab) = self else { return behind(answers(query)?) };
        // "dock settings" is about the dock.
        let small = |w: &str| ["de", "du", "des", "la", "le", "les", "l", "the", "of"].contains(&w);
        let mut asked = false;
        let mut rest: Vec<&str> = query.split_whitespace().collect();
        rest.retain(|w| {
            let one = w.len() > 3 && SETTINGS.iter().any(|s| s.starts_with(w) || search::near(s, w));
            asked |= one;
            !one
        });
        if !asked {
            // These two are found as what they are: the window, and the snow itself.
            return if matches!(tab, Tab::Music | Tab::Snow) { None } else { behind(answers(query)?).map(|s| s - 10) };
        }
        rest.retain(|w| !small(w));
        // The settings themselves, then their pages.
        if rest.is_empty() { Some(200) } else { behind(answers(&rest.join(" "))?) }
    }
}

/// Whatever people call them.
const SETTINGS: &[&str] =
    &["settings", "parametres", "reglages", "preferences", "options", "configuration", "customize", "personnaliser", "oedess"];

/// Behind a program that does as well. Letters from the middle of a word are not enough, a slip of the finger is.
fn behind(score: i32) -> Option<i32> {
    (score >= 540 || (search::NEAR - 60..=search::NEAR).contains(&score)).then(|| score - 30)
}

/// How well a program answers `query`, already folded. Ours go by more than one name.
pub fn score(p: &Program, query: &str) -> Option<i32> {
    let words = suite::of(&p.target).map_or(&[][..], |k| k.words());
    let named = search::score(&p.folded, query);
    named.max(words.iter().filter_map(|w| behind(search::score(w, query)?)).max())
}

/// What Enter or a click does.
pub fn action(hit: Hit, m: &Model) -> Option<Action> {
    match hit {
        Hit::Program(i) => m.launcher.programs.get(i).map(|p| Action::Open(p.target.clone())),
        Hit::Tool(t) => Some(t.action(m)),
        Hit::File(i) => m.launcher.files.get(i).map(|f| Action::OpenFile(f.path.clone())),
        Hit::Web => Some(Action::SearchWeb),
    }
}

/// What one may look among. None with nothing written, nor when there is only one kind of answer.
fn filters(l: &Launcher) -> Vec<(Only, S)> {
    if l.query.is_empty() {
        return Vec::new();
    }
    let all = [
        (true, Only::Files, S::FilterFiles, l.finds),
        (true, Only::Actions, S::FilterActions, l.commands),
        (true, Only::Web, S::FilterWeb, l.web != Engine::None),
    ];
    let more: Vec<_> = all.into_iter().filter(|f| f.3).map(|f| (f.1, f.2)).collect();
    if more.is_empty() { more } else { [(Only::All, S::FilterAll), (Only::Apps, S::FilterApps)].into_iter().chain(more).collect() }
}

/// The filter in use: one of those that are there.
fn only(l: &Launcher) -> Only {
    filters(l).iter().map(|f| f.0).find(|o| *o == l.only).unwrap_or_default()
}

/// Whether the answers of the first page are of several kinds.
fn mixed(l: &Launcher) -> bool {
    only(l) == Only::All && !filters(l).is_empty()
}

/// Rows of programs on a page that has nothing else, below the filters if there are any.
fn rows(l: &Launcher) -> usize {
    if filters(l).is_empty() { ROWS } else { ROWS - 1 }
}

/// Rows of programs above the files.
fn above(l: &Launcher) -> usize {
    let lines = l.files.len().min(FILES) + (l.web != Engine::None) as usize;
    (((ROWS as f32 * CELL.1 - STRIP - lines as f32 * LINE) / CELL.1) as usize).clamp(1, ROWS - 1)
}

/// The programs and the actions that the filter lets through.
fn icons(l: &Launcher) -> Vec<Hit> {
    let o = only(l);
    let fits = |h: &&Hit| match o {
        Only::All => true,
        Only::Apps => matches!(h, Hit::Program(_)),
        Only::Actions => matches!(h, Hit::Tool(_)),
        _ => false,
    };
    l.found.iter().filter(fits).copied().collect()
}

fn name_of(l: &Launcher, h: Hit, lang: Lang) -> Option<&str> {
    match h {
        Hit::Program(i) => l.programs.get(i).map(|p| &p.name[..]),
        Hit::Tool(t) => Some(t.face().1.get(lang)),
        Hit::File(i) => l.files.get(i).map(|f| &f.name[..]),
        Hit::Web => None,
    }
}

/// What Enter would open: its whole name, and what shows of it after the text.
pub fn rest(l: &Launcher, lang: Lang) -> Option<(String, String)> {
    if l.query.trim().is_empty() || l.sum.is_some() || l.timer.is_some() {
        return None;
    }
    let name = name_of(l, *shown(l).first()?, lang)?;
    let n = l.query.chars().count();
    let start: String = name.chars().take(n).collect();
    let after = if search::fold(&start) == search::fold(&l.query) {
        format!("{}  —  {}", name.chars().skip(n).collect::<String>(), S::Opens.get(lang))
    } else {
        format!("  —  {name}")
    };
    Some((name.into(), after))
}

fn foot(l: &Launcher) -> f32 {
    if l.buttons { TALL_FOOT } else { FOOT }
}

pub fn size(m: &Model) -> (f32, f32) {
    (COLS as f32 * CELL.0 + 2.0 * PAD, FIELD + GAP + ROWS as f32 * CELL.1 + foot(&m.launcher))
}

/// The search field: where the focus starts.
pub fn query() -> Id {
    id("query")
}

/// Whether there is a page before the list: favorites and what was opened last. It leaves as soon as something is written.
fn home(l: &Launcher) -> bool {
    l.query.is_empty() && !l.found.is_empty() && !(l.favorites.is_empty() && l.recent.is_empty())
}

/// The first page has titles instead of a fourth row. How many favorites it holds, and how many others are left beside `favorites`.
pub const FAVORITES: usize = COLS * (ROWS - 1);
pub fn room(favorites: usize) -> usize {
    FAVORITES - favorites.min(FAVORITES).div_ceil(COLS) * COLS
}

pub fn pages(l: &Launcher) -> usize {
    let n = icons(l).len();
    if mixed(l) {
        return 1 + n.saturating_sub(above(l) * COLS).div_ceil(rows(l) * COLS);
    }
    (n.div_ceil(rows(l) * COLS) + home(l) as usize).max(1)
}

/// What the page on display holds.
pub fn shown(l: &Launcher) -> Vec<Hit> {
    let before = home(l) as usize;
    if l.page < before {
        return l.favorites.iter().chain(&l.recent).map(|i| Hit::Program(*i)).collect();
    }
    let page = rows(l) * COLS;
    match only(l) {
        Only::Files => (0..l.files.len().min(ALONE)).map(Hit::File).collect(),
        Only::Web => vec![Hit::Web],
        _ if mixed(l) => {
            let first = above(l) * COLS;
            if l.page > 0 {
                return icons(l).into_iter().skip(first + (l.page - 1) * page).take(page).collect();
            }
            let files = (0..l.files.len().min(FILES)).map(Hit::File);
            let web = (l.web != Engine::None).then_some(Hit::Web);
            icons(l).into_iter().take(first).chain(files).chain(web).collect()
        }
        _ => icons(l).into_iter().skip((l.page - before) * page).take(page).collect(),
    }
}

pub fn draw(ui: &mut Ui, a: Rect, m: &Model) {
    page(ui, a, m);
    if let Some((target, (x, y))) = &m.launcher.held {
        let r = Rect::new(x - ICON * 0.5, y - ICON * 0.5, ICON, ICON);
        draw_icon(ui, m.launcher.icons.get(target).copied(), Glyph::App, r);
    }
}

fn page(ui: &mut Ui, a: Rect, m: &Model) {
    let (l, t) = (&m.launcher, ui.t);
    // Search field
    let f = Rect::new(a.x, a.y, a.w, FIELD);
    ui.d.fill(f, FIELD * 0.5, t.card);
    ui.d.stroke(f, FIELD * 0.5, 1.0, t.hairline);
    ui.d.glyph(Glyph::Search, Rect::new(f.x + 15.0, f.y + 12.0, 20.0, 20.0), t.text_dim);
    let line = Rect::new(f.x + 46.0, f.y, f.w - 66.0, f.h);
    let placeholder = ui.tr(if l.commands { S::SearchAll } else { S::SearchApps });
    let mut x = line.x;
    if l.query.is_empty() {
        ui.d.text(placeholder, QUERY, line.translate(6.0, 0.0), Align::Left, t.text_dim);
    } else {
        // A trailing space has no ink, but moves the caret all the same.
        let w = ui.d.measure(&l.query, QUERY, line.w) + (l.query.len() - l.query.trim_end().len()) as f32 * 4.5;
        if l.selected {
            ui.d.fill(Rect::new(x - 2.0, f.y + 10.0, w + 5.0, 24.0), 5.0, t.accent.alpha(0.45));
        }
        ui.d.text(&l.query, QUERY, line, Align::Left, t.text);
        x += w;
        if let Some((_, after)) = rest(l, ui.lang).filter(|_| l.page == 0 && w < line.w - 60.0) {
            // It goes on from the caret, or a little further when it is something else.
            let trailing = (l.query.len() - l.query.trim_end().len()) as f32;
            let from = x + if after.starts_with(' ') && trailing == 0.0 { 6.0 } else { 3.5 };
            ui.d.text(&after, QUERY, Rect { x: from, w: line.right() - from, ..line }, Align::Left, t.text_dim.fade(0.8));
        }
    }
    ui.d.fill(Rect::new(x + 1.0, f.y + 12.0, 2.0, 20.0), 1.0, t.accent);
    ui.nodes.push(Node {
        id: query(),
        rect: f,
        role: Role::Field,
        label: format!("{placeholder}: {}", l.query),
        action: None,
        alt: None,
        checked: None,
        range: None,
    });

    let grid = Rect::new(a.x, f.bottom() + GAP, a.w, ROWS as f32 * CELL.1);
    let foot = Rect::new(a.x, a.bottom() - foot(l), a.w, foot(l));
    if l.buttons {
        buttons(ui, foot);
    }
    if let Some(v) = l.sum {
        let shown = format!("= {}", sum::show(v, ui.lang));
        return result(ui, grid, id("sum"), &shown, S::CopySum, Action::CopySum);
    }
    if let Some(s) = l.timer {
        return result(ui, grid, id("timer"), &timer::say(s), S::TimerEnter, Action::Timer(Tick::Start(s)));
    }
    let strip = filters(l);
    let grid = if strip.is_empty() { grid } else { Rect { y: grid.y + STRIP, h: grid.h - STRIP, ..grid } };
    choices(ui, Rect::new(a.x, f.bottom() + GAP, a.w, STRIP - 10.0), &strip, only(l));
    let all = shown(l);
    if all.is_empty() {
        let files = only(l) == Only::Files;
        let s = ui.tr(match (files, l.looking) {
            (true, true) => S::Loading,
            (true, _) => S::NoFile,
            _ if l.loaded => S::NoResult,
            _ => S::Loading,
        });
        let r = Rect::new(grid.x, grid.y + grid.h * 0.5 - 40.0, grid.w, 24.0);
        ui.d.text(s, BODY, r, Align::Center, t.text_dim);
        ui.label(id("nothing"), r, s.into());
        if l.loaded && !l.query.trim().is_empty() && matches!(only(l), Only::All | Only::Files) {
            elsewhere(ui, grid, r.bottom() + 10.0);
        }
        return;
    }
    if l.page == 0 && home(l) {
        let mut y = grid.y;
        if !l.favorites.is_empty() {
            y = title(ui, grid, y, S::Favorites);
            cells(ui, m, l.favorites.iter().map(|i| Hit::Program(*i)), Rect { y, ..grid });
            y += l.favorites.len().div_ceil(COLS) as f32 * CELL.1 + 8.0;
        }
        if !l.recent.is_empty() {
            y = title(ui, grid, y, S::Recent);
            cells(ui, m, l.recent.iter().map(|i| Hit::Program(*i)), Rect { y, ..grid });
        }
    } else {
        let split = all.iter().position(|h| matches!(h, Hit::File(_) | Hit::Web)).unwrap_or(all.len());
        cells(ui, m, all[..split].iter().copied(), grid);
        let mut y = grid.y + split.div_ceil(COLS) as f32 * CELL.1;
        for (i, hit) in all[split..].iter().enumerate() {
            row(ui, m, *hit, Rect::new(grid.x, y, grid.w, LINE), split + i == 0);
            y += LINE;
        }
        // The index does not know everything: Windows can go and look.
        if only(l) == Only::Files && all.len() < ALONE {
            elsewhere(ui, grid, y + 8.0);
        }
    }

    // One dot per page.
    let n = pages(l);
    if n > 1 {
        let step = 14.0;
        let y = if l.buttons { foot.bottom() - BUTTON * 0.5 + 4.0 } else { a.bottom() - 6.0 };
        let x = a.x + (a.w - (n - 1) as f32 * step) * 0.5;
        for i in 0..n {
            let on = i == l.page;
            let d = if on { 7.0 } else { 5.0 };
            ui.d.fill(Rect::new(x + i as f32 * step - d * 0.5, y - d * 0.5, d, d), d * 0.5, if on { t.text } else { t.track });
        }
        for (g, by, s, x) in [(Glyph::Left, -1, S::Previous, x - 34.0), (Glyph::Right, 1, S::Next, x + (n - 1) as f32 * step + 12.0)] {
            if (l.page as i32 + by) >= 0 && (l.page as i32 + by) < n as i32 {
                let label = ui.tr(s);
                ui.icon_button(id(("page", by)), Rect::new(x, y - 11.0, 22.0, 22.0), g, 13.0, label, Action::Page(by));
            }
        }
    }
}

/// Returns where what it announces starts.
fn title(ui: &mut Ui, grid: Rect, y: f32, s: S) -> f32 {
    let (s, t) = (ui.tr(s), ui.t);
    let r = Rect::new(grid.x + 14.0, y, grid.w - 28.0, 20.0);
    ui.d.text(s, BODY_MEDIUM, r, Align::Left, t.text);
    ui.label(id(("title", s)), r, s.into());
    y + TITLE
}

/// On the left ourselves, on the right how to leave.
fn buttons(ui: &mut Ui, foot: Rect) {
    let y = foot.bottom() - BUTTON + 4.0;
    let s = ui.tr(S::OwnSettings);
    ui.icon_button(id("foot-settings"), Rect::new(foot.x + 4.0, y, BUTTON, BUTTON), Glyph::Gear, 18.0, s, Action::OpenSettings);
    let all = [SystemOp::Lock, SystemOp::Sleep, SystemOp::Restart, SystemOp::ShutDown];
    for (i, op) in all.into_iter().enumerate() {
        let (glyph, s) = power::face(op);
        let action = if op == SystemOp::Lock { Action::System(op) } else { Action::Power(op) };
        let x = foot.right() - 4.0 - (all.len() - i) as f32 * (BUTTON + 4.0) + 4.0;
        let s = ui.tr(s);
        ui.icon_button(id(("foot", i)), Rect::new(x, y, BUTTON, BUTTON), glyph, 18.0, s, action);
    }
}

fn choices(ui: &mut Ui, r: Rect, all: &[(Only, S)], now: Only) {
    let t = ui.t;
    let mut x = r.x + 4.0;
    for (o, s) in all {
        let s = ui.tr(*s);
        let on = *o == now;
        let b = Rect::new(x, r.y, ui.d.measure(s, BODY_MEDIUM, 200.0) + 28.0, r.h);
        let nid = id(("only", o));
        let touch = ui.node(Node {
            id: nid,
            rect: b,
            role: Role::Choice,
            label: s.into(),
            action: Some(Action::Only(*o)),
            alt: None,
            checked: Some(on),
            range: None,
        });
        ui.d.fill(b, r.h * 0.5, if on { t.accent } else { t.card });
        let ink = if on { t.on_accent } else { t.text };
        ui.wash(b, r.h * 0.5, touch, ink);
        ui.d.text(s, BODY_MEDIUM, b, Align::Center, ink);
        ui.focus_ring(nid, b, r.h * 0.5);
        x = b.right() + 8.0;
    }
}

/// Leads to the search of Windows itself.
fn elsewhere(ui: &mut Ui, grid: Rect, y: f32) {
    let t = ui.t;
    let s = ui.tr(S::SearchFiles);
    let w = ui.d.measure(s, BODY, 500.0) + 32.0;
    let r = Rect::new(grid.x + (grid.w - w) * 0.5, y, w, 34.0);
    let nid = id("files");
    let touch = ui.button(nid, r, s, Action::SearchFiles);
    ui.d.fill(r, 17.0, t.card);
    ui.wash(r, 17.0, touch, t.text);
    ui.d.text(s, BODY, r, Align::Center, t.text);
    ui.focus_ring(nid, r, 17.0);
}

/// A file, or the way to the web.
fn row(ui: &mut Ui, m: &Model, hit: Hit, r: Rect, first: bool) {
    let (l, t) = (&m.launcher, ui.t);
    let Some(action) = action(hit, m) else { return };
    let file = if let Hit::File(i) = hit { l.files.get(i) } else { None };
    let asks = ui.tr(S::SearchWeb).replace("{}", l.query.trim()) + l.web.name();
    let (nid, name) = file.map_or((id("web"), &asks[..]), |f| (id(("file", &f.path)), &f.name[..]));
    let touch = ui.node(Node {
        id: nid,
        rect: r,
        role: Role::MenuItem,
        label: file.map_or_else(|| name.to_owned(), |f| format!("{name}, {}", f.about)),
        action: Some(action),
        alt: file.map(|f| Action::ShowInFolder(f.path.clone())),
        checked: None,
        range: None,
    });
    let cell = r.inset_xy(3.0, 1.0);
    if first && !ui.input.keyboard {
        ui.d.fill(cell, 12.0, t.hover);
    }
    ui.wash(cell, 12.0, touch, t.text);
    let ic = Rect::new(r.x + 16.0, r.y + 8.0, 28.0, 28.0);
    let icon = file.and_then(|f| l.icons.get(&f.path)).copied();
    match (icon, file) {
        (Some(id), _) => ui.d.icon(IconDraw { id, rect: ic, radius: 0.0, glyph: 0.0, ink: Color::WHITE, opacity: 1.0 }),
        (_, Some(f)) => ui.d.glyph(if f.folder { Glyph::Folder } else { Glyph::App }, ic.inset(3.0), t.text_dim),
        _ => ui.d.glyph(Glyph::Globe, ic.inset(3.0), t.text),
    }
    let line = Rect::new(ic.right() + 14.0, r.y, r.right() - ic.right() - 30.0, r.h);
    match file {
        Some(f) => {
            ui.d.text(name, BODY_MEDIUM, Rect { y: r.y + 5.0, h: 18.0, ..line }, Align::Left, t.text);
            ui.d.text(&f.about, CAPTION, Rect { y: r.y + 22.0, h: 16.0, ..line }, Align::Left, t.text_dim);
        }
        None => drop(ui.d.text(name, BODY_MEDIUM, line, Align::Left, t.text)),
    }
    ui.focus_ring(nid, cell, 12.0);
}

/// One answer in the place of all the others: a sum, a timer.
fn result(ui: &mut Ui, grid: Rect, nid: Id, shown: &str, hint: S, action: Action) {
    let t = ui.t;
    let r = Rect::new(grid.x + 40.0, grid.y + grid.h * 0.5 - 76.0, grid.w - 80.0, 126.0);
    let touch = ui.button(nid, r, shown, action);
    ui.d.fill(r, 24.0, t.card);
    ui.wash(r, 24.0, touch, t.text);
    ui.d.text(shown, RESULT, Rect::new(r.x + 20.0, r.y + 10.0, r.w - 40.0, 78.0), Align::Center, t.text);
    let s = ui.tr(hint);
    ui.d.text(s, BODY, Rect::new(r.x + 20.0, r.y + 90.0, r.w - 40.0, 20.0), Align::Center, t.text_dim);
    ui.focus_ring(nid, r, 24.0);
}

/// `COLS` in a row from the corner of `grid`.
fn cells(ui: &mut Ui, m: &Model, list: impl Iterator<Item = Hit>, grid: Rect) {
    let l = &m.launcher;
    for (i, hit) in list.enumerate() {
        let r = Rect::new(grid.x + (i % COLS) as f32 * CELL.0, grid.y + (i / COLS) as f32 * CELL.1, CELL.0, CELL.1);
        // While typing, the first answer is the one that Enter starts.
        cell(ui, m, hit, r, i == 0 && l.page == 0 && !l.query.is_empty());
    }
}

fn cell(ui: &mut Ui, m: &Model, hit: Hit, r: Rect, first: bool) {
    let (l, t) = (&m.launcher, ui.t);
    let Some(action) = action(hit, m) else { return };
    let program = if let Hit::Program(i) = hit { l.programs.get(i) } else { None };
    let (nid, name, icon, glyph) = match (hit, program) {
        (Hit::Tool(tool), _) => {
            let (glyph, name, _) = tool.face();
            (id(("tool", tool)), ui.tr(name), None, glyph)
        }
        (_, Some(p)) => (id(("program", &p.target)), &p.name[..], l.icons.get(&p.target).copied(), Glyph::App),
        _ => return,
    };
    let label = match hit {
        Hit::Tool(Tool::Page(_)) => format!("{}: {name}", ui.tr(S::OwnSettings)),
        _ => name.into(),
    };
    let touch = ui.node(Node {
        id: nid,
        rect: r,
        // The arrows go from one of these to the next. See `launcher_key`.
        role: if program.is_some() { Role::Button } else { Role::MenuItem },
        label,
        action: Some(action),
        alt: program.map(|p| Action::Pin(p.target.clone(), true)),
        checked: None,
        range: None,
    });
    let cell = r.inset(3.0);
    if first && !ui.input.keyboard {
        ui.d.fill(cell, 14.0, t.hover);
    }
    ui.wash(cell, 14.0, touch, t.text);
    let size = if touch.press { ICON - 3.0 } else { ICON };
    let ic = Rect::new(r.x + (r.w - size) * 0.5, r.y + 12.0 + (ICON - size) * 0.5, size, size);
    draw_icon(ui, icon, glyph, ic);
    ui.d.text(name, CAPTION, Rect::new(r.x + 6.0, r.y + 12.0 + ICON + 7.0, r.w - 12.0, 18.0), Align::Center, t.text);
    ui.focus_ring(nid, cell, 14.0);
    let Some(p) = program else { return };
    // Only where one is about to use it.
    let sid = id(("star", &p.target));
    let focus = ui.input.focus.filter(|_| ui.input.keyboard);
    if ui.hovered(r) || focus == Some(nid) || focus == Some(sid) {
        let on = l.favorites.iter().any(|i| l.programs.get(*i).is_some_and(|o| o.target == p.target));
        let (g, s) = if on { (Glyph::Starred, S::NotFavorite) } else { (Glyph::Star, S::Favorite) };
        let label = format!("{}: {}", ui.tr(s), p.name);
        ui.icon_button(sid, Rect::new(cell.right() - 25.0, cell.y + 1.0, 24.0, 24.0), g, 14.0, &label, Action::Favorite(p.target.clone()));
        // A click goes to the first that is there, and the star lies on the program.
        let last = ui.nodes.len() - 1;
        ui.nodes.swap(last - 1, last);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: usize = COLS * ROWS;

    /// What is found, the best first, as the launcher orders it: `plain` is a program of somebody else.
    fn found(q: &str, l: Lang, plain: &[&str]) -> Vec<String> {
        let q = search::fold(q);
        let other = |n: &&str| Program { name: n.to_string(), target: n.to_string(), key: String::new(), folded: search::fold(n) };
        let mut all: Vec<(i32, String)> =
            plain.iter().map(other).chain(suite::programs(l, true)).filter_map(|p| Some((score(&p, &q)?, p.name))).collect();
        all.extend(Tool::ALL.into_iter().filter_map(|t| Some((t.score(&q, l)?, format!("{t:?}")))));
        all.sort_by_key(|(s, _)| -s);
        all.into_iter().map(|f| f.1).collect()
    }

    #[test]
    fn answers_of_every_kind_share_the_page() {
        let named = |n: &str| Program { name: n.into(), target: n.into(), key: n.into(), folded: search::fold(n) };
        let file = |n: usize| crate::model::Found { path: format!("C:\\{n}"), name: format!("notes {n}"), ..Default::default() };
        let mut l = Launcher {
            query: "no".into(),
            loaded: true,
            finds: true,
            commands: true,
            web: Engine::Google,
            programs: ["Notepad", "Nova"].map(named).into(),
            found: vec![Hit::Program(0), Hit::Program(1), Hit::Tool(Tool::Snow)],
            files: (0..8).map(file).collect(),
            ..Default::default()
        };
        let mine = l.found.clone();
        let files = |n| (0..n).map(Hit::File).collect::<Vec<_>>();
        assert_eq!(shown(&l), [mine.clone(), files(4), vec![Hit::Web]].concat());
        for (o, want) in
            [(Only::Apps, mine[..2].to_vec()), (Only::Actions, mine[2..].to_vec()), (Only::Files, files(8)), (Only::Web, vec![Hit::Web])]
        {
            l.only = o;
            assert_eq!((shown(&l), pages(&l)), (want, 1), "{o:?}");
        }
        l.only = Only::All;
        // It all fits: the field, the filters, the rows and the lines.
        for n in 0..=8 {
            l.files = (0..n).map(file).collect();
            let lines = n.min(FILES) + 1;
            assert!(STRIP + above(&l) as f32 * CELL.1 + lines as f32 * LINE <= ROWS as f32 * CELL.1, "{n}");
        }
        // None of the programs is lost on the way from one page to the next.
        l.found = (0..60).map(|_| Hit::Program(0)).collect();
        let mut n = 0;
        for p in 0..pages(&l) {
            l.page = p;
            n += shown(&l).iter().filter(|h| matches!(h, Hit::Program(_))).count();
        }
        assert_eq!(n, 60);
        // As before for those who want nothing else.
        (l.page, l.finds, l.commands, l.web) = (0, false, false, Engine::None);
        assert_eq!((shown(&l).len(), pages(&l)), (PAGE, 3));
    }

    #[test]
    fn the_rest_of_the_name_follows_what_is_typed() {
        let named = |n: &str| Program { name: n.into(), target: n.into(), key: n.into(), folded: search::fold(n) };
        let mut l = Launcher { programs: vec![named("Éditeur"), named("Visual Studio Code")], ..Default::default() };
        let mut said = |q: &str, i: usize| {
            (l.query, l.found) = (q.into(), vec![Hit::Program(i)]);
            rest(&l, Lang::Fr)
        };
        assert_eq!(said("edi", 0).unwrap(), ("Éditeur".into(), "teur  —  Ouvrir".into()));
        assert_eq!(said("vsc", 1).unwrap(), ("Visual Studio Code".into(), "  —  Visual Studio Code".into()));
        assert_eq!(said("", 0), None);
    }

    #[test]
    fn everything_goes_by_more_than_one_name() {
        for l in [Lang::En, Lang::Fr] {
            for q in
                ["settings", "parametres", "Paramètres", "reglages", "regalgers", "réglage", "setings", "preferences", "options", "config"]
            {
                assert_eq!(found(q, l, &[])[0], "Settings", "{q}");
            }
            for (q, page) in [
                ("reglages dock", "Page(Dock)"),
                ("settings music", "Page(Music)"),
                ("parametres de la neige", "Page(Snow)"),
                ("verre", "Page(Glass)"),
                ("transparency", "Page(Glass)"),
                ("langue", "Page(General)"),
                ("barre des taches", "Page(Bar)"),
                ("couleurs", "Page(Appearance)"),
                ("theme", "Page(Appearance)"),
                ("discord", "Page(Plugins)"),
                ("reglages steam", "Page(Plugins)"),
                ("meteo", "Page(Widgets)"),
                ("neige", "Snow"),
                ("ptero", "Pterodactyl"),
                ("pterodactly", "Pterodactyl"),
                ("serveurs", "Pterodactyl"),
                ("console", "Terminal"),
            ] {
                assert!(found(q, l, &[]).iter().take(2).any(|f| f == page), "{q}: {:?}", found(q, l, &[]));
            }
        }
        // The settings, their pages after them, and what is called so elsewhere before.
        let all = found("parametres", Lang::Fr, &["Paramètres", "Paint"]);
        assert_eq!(all[..3], ["Paramètres", "Settings", "WindowsSettings"]);
        assert!(all.len() == 16 && all[3..].iter().all(|f| f.starts_with("Page(")), "{all:?}");
        // The real one goes first.
        assert_eq!(found("spotify", Lang::Fr, &["Spotify"])[..2], ["Spotify", "Musique"]);
        // Nothing where nothing was meant.
        assert!(found("blender", Lang::Fr, &[]).is_empty() && found("steam", Lang::En, &["Steam"]) == ["Steam", "Page(Plugins)"]);
        // Without a server, only the page that brings them.
        assert!(suite::programs(Lang::Fr, false).all(|p| p.name != "Pterodactyl"));
    }
}
