//! What a file window does: read folders, pick files, and hand the work over to Windows.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use oedess_core::field::Field;
use oedess_core::listing::{self, Item, Sort};
use oedess_core::search::fold;
use windows::Win32::Storage::FileSystem::{FindCloseChangeNotification, FindNextChangeNotification};

use super::*;
use crate::gfx::icons::IconId;
use crate::sys::files::{self as work, Work};
use crate::sys::{apps, desktop, places};
use crate::views::files::{FilesView, Folder, State, Writing};

/// How long after a change a folder is read again: programs rarely change one thing only.
const SETTLE: Duration = Duration::from_millis(250);
/// More pictures than this, and those that are out of sight go.
const PICTURES: usize = 110;

/// One tab.
pub(super) struct Pane {
    id: usize,
    pub folder: Folder,
    /// Which reading is awaited: the answer to an earlier one comes too late.
    turn: usize,
    watch: Option<HANDLE>,
    again: Option<Instant>,
    /// To pick once the folder has been read.
    wanted: Option<String>,
    /// What is being typed to jump to a name, and when it was last typed.
    seek: (String, Option<Instant>),
    /// Pressed on a file that was already picked: the others are let go when the button is.
    alone: Option<usize>,
}

/// What a thread has found.
pub(super) enum Reading {
    Folder { pane: usize, turn: usize, items: std::io::Result<Vec<Item>>, watch: Option<isize> },
    Places(Vec<Place>),
}

impl Pane {
    pub fn new(id: usize) -> Self {
        Self {
            id,
            folder: Folder::new(String::new()),
            turn: 0,
            watch: None,
            again: None,
            wanted: None,
            seek: Default::default(),
            alone: None,
        }
    }

    pub fn step(&mut self, dt: f32, still: bool) {
        // In pixels, where a spring settles only once nobody could tell.
        let s = &mut self.folder.scroll;
        if still || (s.value - s.target).abs() < 0.4 {
            s.jump(s.target);
        } else {
            s.step(dt);
        }
    }

    pub fn view<'a>(&'a self, icons: &'a Icons, places: &'a [Place], cut: &'a [String]) -> Seen<'a> {
        Seen { folder: &self.folder, icons, places, cut }
    }

    fn unwatch(&mut self) {
        if let Some(h) = self.watch.take() {
            let _ = unsafe { FindCloseChangeNotification(h) };
        }
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        self.unwatch();
    }
}

pub(super) struct Seen<'a> {
    folder: &'a Folder,
    icons: &'a Icons,
    places: &'a [Place],
    cut: &'a [String],
}

impl Seen<'_> {
    pub fn draw(&self, ui: &mut crate::ui::Ui, size: (f32, f32)) {
        let icon = |f: &Folder, i: &Item| self.icons.of(f, i);
        FilesView { folder: self.folder, places: self.places, icon: &icon, today: look::today(), local: places::local, cut: self.cut }
            .draw(ui, size);
    }
}

/// The pictures of files: one per kind of file, one per file for those that have their own.
#[derive(Default)]
pub(super) struct Icons {
    known: HashMap<String, Option<IconId>>,
}

/// Those that bring their own picture.
const OWN: [&str; 7] = ["exe", "lnk", "ico", "url", "msi", "scr", "cur"];
const SHOWN: [&str; 16] =
    ["jpg", "jpeg", "png", "gif", "bmp", "webp", "tif", "tiff", "heic", "avif", "mp4", "mkv", "mov", "avi", "webm", "pdf"];

/// Under which name the picture of a file is kept. `large`: it shows what is inside.
fn key(f: &Folder, i: &Item) -> (String, bool) {
    let kind = i.kind();
    let inside = f.pictures && SHOWN.contains(&kind.as_str());
    let full = || format!("{}\\{}", f.path.trim_end_matches('\\'), i.name);
    // With the date: a file that is written again has another picture.
    if inside {
        (format!("{}|{}", full(), i.modified), true)
    } else if OWN.contains(&kind.as_str()) {
        (full(), false)
    } else {
        (format!(".{kind}"), false)
    }
}

impl Icons {
    fn of(&self, f: &Folder, i: &Item) -> Option<IconId> {
        let (k, inside) = key(f, i);
        // While the inside is being drawn, or when it cannot be, the picture of the kind stands in for it.
        self.known.get(&k).copied().flatten().or_else(|| if inside { *self.known.get(&format!(".{}", i.kind()))? } else { None })
    }

    pub fn set(&mut self, key: String, icon: Option<IconId>) {
        self.known.insert(key, icon);
    }
}

impl Suite {
    fn pane(&self, i: usize) -> Option<&Pane> {
        match &self.wins[i].tabs {
            Tabs::Files(v) => v.get(self.wins[i].at),
            Tabs::Terminal(_) | Tabs::Music(_) | Tabs::Servers(_) => None,
        }
    }

    fn pane_mut(&mut self, i: usize) -> Option<&mut Pane> {
        let w = &mut self.wins[i];
        match &mut w.tabs {
            Tabs::Files(v) => v.get_mut(w.at),
            Tabs::Terminal(_) | Tabs::Music(_) | Tabs::Servers(_) => None,
        }
    }

    // -- reading

    pub(super) fn read_places(&self) {
        let (tx, host, lang) = (self.tx.clone(), self.host.0 as isize, self.lang);
        std::thread::spawn(move || {
            let _ = tx.send(Reading::Places(places::places(lang)));
            let _ = unsafe { PostMessageW(Some(HWND(host as _)), WM_READ, WPARAM(0), LPARAM(0)) };
        });
    }

    /// Goes to a folder. `new`: not back, nor forward.
    pub(super) fn go(&mut self, i: usize, path: String, new: bool) {
        let path = path.trim().trim_matches('"').replace('/', "\\");
        // `C:` is a folder, `C:\Users\` is not how it is called.
        let path = if path.len() > 3 { path.trim_end_matches('\\').to_owned() } else { path };
        let path = if path.len() == 2 && path.ends_with(':') { format!("{path}\\") } else { path };
        let Some(p) = self.pane_mut(i) else { return };
        let f = &p.folder;
        if new && f.path != path {
            let mut next = Folder::new(path);
            (next.sort, next.down, next.pictures, next.hidden) = (f.sort, f.down, f.pictures, f.hidden);
            next.back = f.back.clone();
            next.back.push(f.path.clone());
            if next.back.len() > 60 {
                next.back.remove(0);
            }
            // The first one of all has nothing before it.
            if p.turn == 0 {
                next.back.clear();
            }
            p.folder = next;
        }
        self.read(i);
        self.name(i);
        if self.pane(i).is_some_and(|p| p.folder.path.is_empty()) {
            self.read_places();
        }
        self.wins[i].touch();
    }

    /// Reads the folder of this window, elsewhere: it may be large, or far away.
    fn read(&mut self, i: usize) {
        let (tx, host) = (self.tx.clone(), self.host.0 as isize);
        let Some(p) = self.pane_mut(i) else { return };
        p.turn += 1;
        p.again = None;
        p.unwatch();
        if p.folder.path.is_empty() {
            p.folder.state = State::Ready;
            return;
        }
        let (pane, turn, path) = (p.id, p.turn, p.folder.path.clone());
        std::thread::spawn(move || {
            // Before it is read: what changes meanwhile is not missed.
            let watch = places::watch(&path).map(|h| h.0 as isize);
            let items = places::read(&path);
            let _ = tx.send(Reading::Folder { pane, turn, items, watch });
            let _ = unsafe { PostMessageW(Some(HWND(host as _)), WM_READ, WPARAM(0), LPARAM(0)) };
        });
    }

    pub(super) fn answers(&mut self) {
        while let Ok(r) = self.rx.try_recv() {
            match r {
                Reading::Places(p) => {
                    self.places = p;
                    self.show_files();
                }
                Reading::Folder { pane, turn, items, watch } => {
                    let watch = watch.map(|h| HANDLE(h as _));
                    let found = self.wins.iter_mut().find_map(|w| match &mut w.tabs {
                        Tabs::Files(v) => v.iter_mut().find(|p| p.id == pane && p.turn == turn).map(|p| (p, &mut w.s)),
                        Tabs::Terminal(_) | Tabs::Music(_) | Tabs::Servers(_) => None,
                    });
                    let Some((p, s)) = found else {
                        if let Some(h) = watch {
                            let _ = unsafe { FindCloseChangeNotification(h) };
                        }
                        continue;
                    };
                    p.watch = watch;
                    s.dirty = true;
                    let f = &mut p.folder;
                    match items {
                        Ok(items) => {
                            f.state = State::Ready;
                            if items.len() == f.items.len() && f.items.iter().all(|i| items.contains(i)) && items.len() < 400 {
                                // The usual case: something touched the folder and nothing one can see has changed.
                                if f.shown.is_empty() {
                                    f.arrange();
                                }
                            } else {
                                // Files are told apart by name: their numbers are about to change.
                                let names: HashSet<String> =
                                    f.picked.iter().filter_map(|i| f.items.get(*i)).map(|i| i.name.clone()).collect();
                                f.items = items;
                                f.picked = (0..f.items.len()).filter(|i| names.contains(&f.items[*i].name)).collect();
                                f.arrange();
                            }
                        }
                        Err(e) => {
                            f.state = State::Failed(e.to_string());
                            f.items.clear();
                            f.arrange();
                        }
                    }
                    if let Some(n) = p.wanted.take()
                        && let Some(at) = f.shown.iter().position(|i| f.items[*i].name == n)
                    {
                        f.picked = [f.shown[at]].into();
                        (f.lead, f.anchor) = (at, at);
                        f.follow(f.content(s.size()));
                    }
                }
            }
        }
    }

    /// Folders to be told about: those of the tabs in sight.
    pub(super) fn watched(&self) -> impl Iterator<Item = HANDLE> + '_ {
        (0..self.wins.len())
            .filter(|i| !self.wins[*i].hidden)
            .filter_map(|i| self.pane(i))
            .filter(|p| p.again.is_none())
            .filter_map(|p| p.watch)
    }

    /// Something has changed there.
    pub(super) fn changed(&mut self, h: HANDLE) {
        for i in 0..self.wins.len() {
            if let Some(p) = self.pane_mut(i).filter(|p| p.watch == Some(h)) {
                // A folder that never rests is read less and less often as it grows.
                let weight = Duration::from_micros(p.folder.items.len() as u64 * 100);
                p.again = Some(Instant::now() + SETTLE + weight.min(Duration::from_secs(5)));
                let _ = unsafe { FindNextChangeNotification(h) };
            }
        }
    }

    pub(super) fn next_reading(&self) -> Option<Instant> {
        (0..self.wins.len()).filter(|i| !self.wins[*i].hidden).filter_map(|i| self.pane(i)?.again).min()
    }

    pub(super) fn read_again(&mut self, now: Instant) {
        for i in 0..self.wins.len() {
            // Not while a name is being typed: it would vanish.
            let due = self.pane(i).is_some_and(|p| p.again.is_some_and(|t| t <= now));
            if due && !self.wins[i].hidden {
                if self.pane(i).is_some_and(|p| matches!(p.folder.writing, Some((Writing::Name(_), _)))) {
                    self.pane_mut(i).unwrap().again = Some(now + Duration::from_secs(1));
                } else {
                    self.read(i);
                }
            }
        }
    }

    /// What may have changed while nobody looked.
    pub(super) fn catch_up(&mut self, i: usize) {
        if let Some(h) = self.pane(i).and_then(|p| p.watch) {
            let signaled = unsafe { windows::Win32::System::Threading::WaitForSingleObject(h, 0) } == WAIT_OBJECT_0;
            if signaled {
                self.changed(h);
            }
        }
    }

    /// Asks for the pictures of the files in sight, and lets go of those that are not when there are too many.
    pub(super) fn want_icons(&mut self, i: usize) {
        let size = self.wins[i].s.size();
        let Some(p) = self.pane(i).filter(|p| !p.folder.path.is_empty()) else { return };
        let f = &p.folder;
        let mut jobs = Vec::new();
        for n in f.sight(f.content(size)) {
            let item = &f.items[f.shown[n]];
            if item.folder {
                continue;
            }
            let target = f.full(f.shown[n]).unwrap_or_default();
            let (k, inside) = key(f, item);
            let kind = format!(".{}", item.kind());
            for (k, inside) in [(k, inside)].into_iter().chain(inside.then_some((kind, false))) {
                if !self.icons.known.contains_key(&k) && !jobs.iter().any(|(j, _, _): &(String, String, bool)| *j == k) {
                    jobs.push((k, target.clone(), inside));
                }
            }
        }
        if jobs.is_empty() {
            return;
        }
        if self.icons.known.values().flatten().count() + jobs.len() > PICTURES {
            let shown: HashSet<String> = (0..self.wins.len())
                .filter_map(|i| Some((self.pane(i)?, self.wins[i].s.size())))
                .flat_map(|(p, size)| {
                    p.folder.sight(p.folder.content(size)).map(|n| key(&p.folder, &p.folder.items[p.folder.shown[n]]).0).collect::<Vec<_>>()
                })
                .collect();
            let icons = &mut self.p.icons;
            self.icons.known.retain(|k, icon| {
                let keep = k.starts_with('.') || shown.contains(k);
                if let Some(id) = icon.filter(|_| !keep) {
                    icons.remove(id);
                }
                keep
            });
            icons.shrink(&self.p.gfx);
        }
        for (k, ..) in &jobs {
            self.icons.known.insert(k.clone(), None);
        }
        self.loader.load(
            jobs.into_iter()
                .map(|(key, target, inside)| if inside { Job::Inside { key, target } } else { Job::Icon { key, target } })
                .collect(),
        );
        self.rest_at = Some(Instant::now() + Duration::from_secs(4));
    }

    // -- picking

    /// `several`: Control is held; `range`: Shift is.
    pub(super) fn pick(&mut self, i: usize, n: usize, several: bool, range: bool) {
        let size = self.wins[i].s.size();
        let Some(f) = self.pane_mut(i).map(|p| &mut p.folder) else { return };
        let Some(&it) = f.shown.get(n) else { return };
        if range {
            let (a, b) = (f.anchor.min(n), f.anchor.max(n));
            f.picked = f.shown[a..=b.min(f.shown.len() - 1)].iter().copied().collect();
        } else if several {
            if !f.picked.remove(&it) {
                f.picked.insert(it);
            }
            f.anchor = n;
        } else {
            f.picked = [it].into();
            f.anchor = n;
        }
        f.lead = n;
        f.follow(f.content(size));
        self.wins[i].touch();
    }

    /// The file under a point.
    fn under(&self, i: usize, at: (f32, f32)) -> Option<usize> {
        let node = self.wins[i].s.nodes.iter().rev().find(|n| n.rect.contains(at.0, at.1))?;
        if let Some(Action::Suite(Do::Pick(n))) = node.action { Some(n) } else { None }
    }

    pub(super) fn files_pressed(&mut self, i: usize, at: (f32, f32), right: bool) {
        let m = Mods::now();
        let clicks = self.wins[i].clicks.0;
        let size = self.wins[i].s.size();
        let node = self.wins[i].s.nodes.iter().rev().find(|n| n.rect.contains(at.0, at.1)).and_then(|n| n.action.clone());
        let on = self.under(i, at);
        let field = matches!(node, Some(Action::Suite(Do::EditPath | Do::Filter)));
        if !field {
            self.written(i, true);
        }
        let Some(p) = self.pane_mut(i) else { return };
        p.alone = None;
        if let Some(n) = on {
            let Some(&it) = p.folder.shown.get(n) else { return };
            let already = p.folder.picked.contains(&it);
            if right {
                if !already {
                    self.pick(i, n, false, false);
                }
                return self.file_menu(i, at);
            }
            if clicks == 2 && !m.ctrl && !m.shift {
                self.wins[i].down = None;
                return self.open_picked(i, false);
            }
            // Several files may be about to be carried away together.
            if already && !m.ctrl && !m.shift {
                p.alone = Some(n);
                return;
            }
            return self.pick(i, n, m.ctrl, m.shift);
        }
        if node.is_none() && p.folder.content(size).contains(at.0, at.1) && !p.folder.path.is_empty() {
            if !m.ctrl && !m.shift {
                p.folder.picked.clear();
            }
            if right {
                self.folder_menu(i, at);
            }
        } else {
            // Nothing to draw a rectangle on.
            self.wins[i].down = self.wins[i].down.filter(|_| on.is_some());
        }
    }

    pub(super) fn files_moved(&mut self, i: usize, at: (f32, f32)) {
        let Some(from) = self.wins[i].down else { return };
        if (from.0 - at.0).abs() + (from.1 - at.1).abs() < 6.0 {
            return;
        }
        let size = self.wins[i].s.size();
        let banding = self.pane(i).is_some_and(|p| p.folder.band.is_some());
        if !banding && self.under(i, from).is_some() {
            let files = self.pane(i).map(|p| p.folder.chosen()).unwrap_or_default();
            let w = &mut self.wins[i];
            (w.down, w.s.input.pressed) = (None, None);
            if let Some(p) = self.pane_mut(i) {
                p.alone = None;
            }
            // Returns once they have been let go of.
            if !files.is_empty() && work::carry_out(&files).is_err() {
                crate::log("files could not be carried");
            }
            self.wins[i].s.input.pointer = None;
            return;
        }
        let Some(f) = self.pane_mut(i).map(|p| &mut p.folder) else { return };
        let r = f.content(size);
        let to = (at.0.clamp(r.x, r.right()), at.1.clamp(r.y, r.bottom()));
        f.band = Some((from, to));
        let b = Rect::new(from.0.min(to.0), from.1.min(to.1), (from.0 - to.0).abs(), (from.1 - to.1).abs());
        f.picked = f.sight(r).filter(|n| f.slot(*n, r).intersects(&b)).map(|n| f.shown[n]).collect();
        self.wins[i].touch();
    }

    pub(super) fn files_released(&mut self, i: usize, at: (f32, f32)) {
        let on = self.under(i, at);
        let Some(p) = self.pane_mut(i) else { return };
        p.folder.band = None;
        if let Some(n) = p.alone.take().filter(|n| on == Some(*n)) {
            self.pick(i, n, false, false);
        }
    }

    pub(super) fn files_wheel(&mut self, i: usize, d: f32) {
        let size = self.wins[i].s.size();
        if let Some(f) = self.pane_mut(i).map(|p| &mut p.folder) {
            let r = f.content(size);
            f.scroll_by(-d * 96.0, r);
            self.wins[i].touch();
        }
    }

    /// Files dropped on the window: into the folder under the pointer, or into this one.
    pub(super) fn landed(&mut self, i: usize, (x, y): (i32, i32), files: Vec<String>) {
        if self.wins[i].tabs.kind() == Kind::Terminal {
            return self.terminal_landed(i, &files);
        }
        if self.wins[i].tabs.kind() == Kind::Servers {
            return self.servers_send(i, files);
        }
        let k = self.wins[i].s.scale;
        let on = self.under(i, (x as f32 / k, y as f32 / k));
        let Some(f) = self.pane(i).map(|p| &p.folder).filter(|f| !f.path.is_empty()) else { return };
        let inside = on.and_then(|n| f.shown.get(n)).filter(|i| f.items[**i].folder).and_then(|i| f.full(*i));
        let to = inside.unwrap_or_else(|| f.path.clone());
        // Back where they were, or a folder into itself.
        let same = |p: &str| listing::above(p).is_some_and(|a| a.eq_ignore_ascii_case(&to)) || p.eq_ignore_ascii_case(&to);
        let files: Vec<String> = files.into_iter().filter(|p| !same(p)).collect();
        let to = PathBuf::from(to);
        let copy = Mods::now().ctrl || files.first().is_some_and(|p| !work::same_drive(p, &to));
        work::work(if copy { Work::Copy } else { Work::Move }, files, Some(to));
    }

    // -- keyboard

    /// Ends what is being typed. `keep`: a name is given for good.
    fn written(&mut self, i: usize, keep: bool) {
        let Some(p) = self.pane_mut(i) else { return };
        let Some((what, field)) = p.folder.writing.take() else { return };
        match what {
            Writing::Name(n) if keep => {
                let name = work::proper(&field.text);
                let old = p.folder.items.get(n).map(|i| i.name.clone()).unwrap_or_default();
                if !name.is_empty() && name != old {
                    let folder = PathBuf::from(&p.folder.path);
                    p.wanted = Some(name.clone());
                    work::work(Work::Rename, vec![folder.join(old).to_string_lossy().into_owned()], Some(folder.join(name)));
                }
            }
            Writing::Filter if !keep => {
                p.folder.filter.clear();
                p.folder.arrange();
            }
            _ => {}
        }
        self.wins[i].touch();
    }

    pub(super) fn files_key(&mut self, i: usize, vk: VIRTUAL_KEY, m: Mods) {
        let size = self.wins[i].s.size();
        self.wins[i].touch();
        let Some(p) = self.pane_mut(i) else { return };
        if let Some((what, f)) = &mut p.folder.writing {
            let what = *what;
            match vk {
                VK_ESCAPE => self.written(i, false),
                VK_RETURN => {
                    let text = f.text.clone();
                    self.written(i, true);
                    if what == Writing::Path {
                        self.typed_path(i, &text);
                    }
                }
                // From what is looked for to what is found.
                VK_DOWN if what == Writing::Filter => {
                    p.folder.writing = None;
                    self.pick(i, 0, false, false);
                }
                _ if edit(f, vk, m) => self.filtered(i),
                _ => return,
            }
            self.wins[i].swallow = !matches!(vk, VK_CONTROL | VK_SHIFT | VK_LEFT | VK_RIGHT);
            return;
        }
        let stride = p.folder.stride(size) as i32;
        let page = (p.folder.sight(p.folder.content(size)).len() as i32 - stride).max(stride);
        let step = match vk {
            VK_UP if !m.alt => Some(-stride),
            VK_DOWN => Some(stride),
            VK_LEFT if !m.alt && stride > 1 => Some(-1),
            VK_RIGHT if !m.alt && stride > 1 => Some(1),
            VK_PRIOR => Some(-page),
            VK_NEXT => Some(page),
            VK_HOME => Some(i32::MIN / 2),
            VK_END => Some(i32::MAX / 2),
            _ => None,
        };
        if let Some(by) = step {
            let f = &p.folder;
            if !f.shown.is_empty() {
                // The first press shows where one is.
                let from = if f.picked.is_empty() && by.abs() == stride { by.max(0) - by } else { by };
                let to = (f.lead as i32).saturating_add(from).clamp(0, f.shown.len() as i32 - 1) as usize;
                self.pick(i, to, false, m.shift);
            }
            return;
        }
        let d = match (vk, m.ctrl, m.shift) {
            (VK_RETURN, true, _) => Some(Do::OpenInTab),
            (VK_RETURN, ..) => Some(Do::Open),
            (VK_BACK, ..) | (VK_BROWSER_BACK, ..) => Some(Do::Travel(-1)),
            (VK_LEFT, ..) if m.alt => Some(Do::Travel(-1)),
            (VK_RIGHT, ..) if m.alt => Some(Do::Travel(1)),
            (VK_BROWSER_FORWARD, ..) => Some(Do::Travel(1)),
            (VK_UP, ..) => Some(Do::Up),
            (VK_F2, ..) => Some(Do::Rename),
            (VK_F5, ..) => Some(Do::Reload),
            // For good, with Shift: that is asked for in the menu of Windows.
            (VK_DELETE, _, false) => Some(Do::Trash),
            (VK_A, true, _) => Some(Do::SelectAll),
            (VK_C, true, _) => Some(Do::Copy),
            (VK_X, true, _) => Some(Do::Cut),
            (VK_V, true, _) => Some(Do::Paste),
            (VK_L, true, _) => Some(Do::EditPath),
            (VK_F, true, _) | (VK_F3, ..) => Some(Do::Filter),
            (VK_T, true, _) => Some(Do::NewTab),
            (VK_W, true, _) => Some(Do::CloseTab(self.wins[i].at)),
            (VK_N, true, true) => Some(Do::NewFolder),
            (VK_N, true, false) => {
                let folder = self.here(i);
                if let Err(e) = self.open(Kind::Files, &folder) {
                    crate::log(&format!("windows: {e}"));
                }
                self.wins[i].swallow = true;
                return;
            }
            (VK_H, true, _) => Some(Do::Hidden(!p.folder.hidden)),
            (VK_ESCAPE, ..) => {
                p.folder.picked.clear();
                if !p.folder.filter.is_empty() {
                    p.folder.filter.clear();
                    p.folder.arrange();
                }
                None
            }
            (VK_MBUTTON, ..) => {
                let w = &self.wins[i];
                let at = w.pointer();
                let node = w.s.nodes.iter().rev().find(|n| n.rect.contains(at.0, at.1)).and_then(|n| n.action.clone());
                match node {
                    Some(Action::Suite(Do::Tab(n))) => Some(Do::CloseTab(n)),
                    Some(Action::Suite(Do::Pick(n))) => {
                        self.pick(i, n, false, false);
                        Some(Do::OpenInTab)
                    }
                    Some(Action::Suite(Do::Go(path))) => {
                        self.new_tab(i, &path, None);
                        None
                    }
                    _ => None,
                }
            }
            _ => return,
        };
        self.wins[i].swallow = true;
        if let Some(d) = d {
            self.act(i, d);
        }
    }

    pub(super) fn files_typed(&mut self, i: usize, c: char) {
        let (h, size) = (self.wins[i].s.hwnd, self.wins[i].s.size());
        self.wins[i].touch();
        let Some(p) = self.pane_mut(i) else { return };
        if let Some((_, f)) = &mut p.folder.writing {
            write(f, c, h);
            return self.filtered(i);
        }
        if c.is_control() || p.folder.shown.is_empty() {
            return;
        }
        // The beginning of a name: goes there. The same letter again goes on to the next one.
        let fresh = p.seek.1.is_none_or(|t| t.elapsed() > Duration::from_millis(900));
        if fresh {
            p.seek.0.clear();
        }
        p.seek.0.push(c);
        p.seek.1 = Some(Instant::now());
        let f = &p.folder;
        let mut wanted = fold(&p.seek.0);
        let first = wanted.chars().next();
        let same = wanted.chars().all(|c| Some(c) == first);
        if same {
            wanted.truncate(first.map_or(0, char::len_utf8));
        }
        let from = f.lead + same as usize;
        let n = f.shown.len();
        let to = (0..n).map(|k| (from + k) % n).find(|k| fold(&f.items[f.shown[*k]].name).starts_with(&wanted));
        if let Some(to) = to {
            self.pick(i, to, false, false);
        }
        let _ = size;
    }

    /// Shows what matches what has been typed so far.
    fn filtered(&mut self, i: usize) {
        self.wins[i].touch();
        let Some(f) = self.pane_mut(i).map(|p| &mut p.folder) else { return };
        if let Some((Writing::Filter, w)) = &f.writing
            && w.text != f.filter
        {
            f.filter = w.text.clone();
            f.scroll.jump(0.0);
            f.arrange();
        }
    }

    /// A folder is shown, a file is opened, anything else is left to say why it cannot be.
    fn typed_path(&mut self, i: usize, text: &str) {
        let text = text.trim().trim_matches('"');
        let path = match text.strip_prefix('%').and_then(|t| t.split_once('%')) {
            Some((name, rest)) => std::env::var(name).map_or(text.to_owned(), |v| v + rest),
            None => text.to_owned(),
        };
        let p = std::path::Path::new(&path);
        if p.is_file() {
            let folder = p.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            return apps::open_aside(&path, &folder);
        }
        self.go(i, path, true);
    }

    // -- actions

    fn open_picked(&mut self, i: usize, tab: bool) {
        let Some(f) = self.pane(i).map(|p| &p.folder) else { return };
        let folder = f.path.clone();
        let all: Vec<(String, bool)> = f.picked.iter().filter_map(|n| Some((f.full(*n)?, f.items[*n].folder))).collect();
        match &all[..] {
            [(path, true)] if !tab => self.go(i, path.clone(), true),
            // Dozens of windows at once are never what was meant.
            _ => {
                for (path, is_folder) in all.iter().take(15) {
                    if *is_folder {
                        self.new_tab(i, path, None);
                    } else {
                        apps::open_aside(path, &folder);
                    }
                }
            }
        }
    }

    fn file_menu(&mut self, i: usize, at: (f32, f32)) {
        let l = self.lang;
        let Some(f) = self.pane(i).map(|p| &p.folder) else { return };
        let one = f.picked.len() == 1;
        let folder = one && f.picked.iter().all(|n| f.items[*n].folder);
        let mut v = vec![Choice::new(S::OpenTrash.get(l), "Enter", Do::Open)];
        if folder {
            v.push(Choice::new(S::OpenInTab.get(l), "Ctrl Enter", Do::OpenInTab));
            v.push(Choice::new(S::TerminalHere.get(l), "", Do::OpenTerminal));
        }
        v.push(Choice::rule());
        v.push(Choice::new(S::Cut.get(l), "Ctrl X", Do::Cut));
        v.push(Choice::new(S::Copy.get(l), "Ctrl C", Do::Copy));
        v.push(Choice::rule());
        if one {
            v.push(Choice::new(S::Rename.get(l), "F2", Do::Rename));
        }
        v.push(Choice::new(S::ToTrash.get(l), "Del", Do::Trash));
        v.push(Choice::rule());
        if one {
            v.push(Choice::new(S::Properties.get(l), "", Do::Properties));
            v.push(Choice::new(S::MoreChoices.get(l), "", Do::More));
        }
        let w = &mut self.wins[i];
        (w.pop, w.down) = (Some(Pop { at, choices: v }), None);
        w.s.input.focus = None;
    }

    fn folder_menu(&mut self, i: usize, at: (f32, f32)) {
        let l = self.lang;
        let hidden = self.pane(i).is_some_and(|p| p.folder.hidden);
        let mut v = vec![Choice::new(S::NewFolder.get(l), "Ctrl Shift N", Do::NewFolder)];
        if clipboard::has_files() {
            v.push(Choice::new(S::Paste.get(l), "Ctrl V", Do::Paste));
        }
        v.push(Choice::rule());
        v.push(Choice::new(S::TerminalHere.get(l), "", Do::OpenTerminal));
        v.push(Choice::new(S::SelectAll.get(l), "Ctrl A", Do::SelectAll));
        v.push(Choice { checked: hidden, ..Choice::new(S::ShowHidden.get(l), "Ctrl H", Do::Hidden(!hidden)) });
        v.push(Choice::new(S::Refresh.get(l), "F5", Do::Reload));
        v.push(Choice::rule());
        v.push(Choice::new(S::Properties.get(l), "", Do::Properties));
        let w = &mut self.wins[i];
        (w.pop, w.down) = (Some(Pop { at, choices: v }), None);
        w.s.input.focus = None;
    }

    pub(super) fn files_act(&mut self, i: usize, d: Do) {
        let h = self.wins[i].s.hwnd;
        if !matches!(d, Do::EditPath | Do::Filter) {
            self.written(i, true);
        }
        let Some(p) = self.pane_mut(i) else { return };
        let f = &mut p.folder;
        let chosen = f.chosen();
        match d {
            Do::Go(path) => {
                if path != f.path || f.path.is_empty() {
                    self.go(i, path, true);
                }
            }
            Do::Travel(by) => {
                let to = if by < 0 { f.back.pop() } else { f.forward.pop() };
                let Some(to) = to else { return };
                let from = f.path.clone();
                let mut next = Folder::new(to);
                (next.sort, next.down, next.pictures, next.hidden) = (f.sort, f.down, f.pictures, f.hidden);
                (next.back, next.forward) = (std::mem::take(&mut f.back), std::mem::take(&mut f.forward));
                if by < 0 { &mut next.forward } else { &mut next.back }.push(from.clone());
                p.folder = next;
                p.wanted = listing::steps(&from).pop().map(|s| s.0);
                self.go(i, self.here(i), false);
            }
            Do::Up => {
                let from = listing::steps(&f.path).pop().map(|s| s.0);
                let to = listing::above(&f.path).unwrap_or_default();
                if f.path.is_empty() {
                    return;
                }
                self.go(i, to, true);
                if let Some(p) = self.pane_mut(i) {
                    p.wanted = from;
                }
            }
            Do::Reload => self.go(i, self.here(i), false),
            Do::EditPath => {
                let n = f.path.len();
                f.writing = Some((Writing::Path, Field::new(f.path.clone(), n)));
            }
            Do::Filter if !f.path.is_empty() => {
                let n = f.filter.len();
                f.writing = Some((Writing::Filter, Field::new(f.filter.clone(), n)));
            }
            Do::Sort(s) => {
                // What is newest or largest is what one looks for.
                (f.down, f.sort) = (if f.sort == s { !f.down } else { matches!(s, Sort::Modified | Sort::Size) }, s);
                // Files are about to change numbers: they are found again by name.
                f.arrange();
                f.scroll.jump(0.0);
            }
            Do::Pictures(on) => {
                f.pictures = on;
                f.scroll.jump(0.0);
            }
            Do::Hidden(on) => {
                f.hidden = on;
                f.arrange();
            }
            Do::Open => self.open_picked(i, false),
            Do::OpenInTab => self.open_picked(i, true),
            Do::OpenTerminal => {
                let one = (f.picked.len() == 1).then(|| f.picked.iter().next().copied()).flatten();
                let folder = one.filter(|n| f.items[*n].folder).and_then(|n| f.full(n)).unwrap_or_else(|| f.path.clone());
                if let Err(e) = self.open(Kind::Terminal, &folder) {
                    crate::log(&format!("windows: {e}"));
                }
            }
            Do::SelectAll => f.picked = f.shown.iter().copied().collect(),
            Do::Cut | Do::Copy if !chosen.is_empty() => {
                let cut = d == Do::Cut;
                clipboard::set_files(h, &chosen, cut);
                self.cut = if cut { chosen } else { vec![] };
                self.show_files();
            }
            Do::Paste if !f.path.is_empty() => {
                let to = PathBuf::from(&f.path);
                if let Some((files, cut)) = clipboard::files() {
                    work::work(if cut { Work::Move } else { Work::Copy }, files, Some(to));
                    if cut {
                        clipboard::clear();
                        self.cut.clear();
                    }
                }
            }
            Do::Rename => {
                let Some(&n) = f.picked.iter().next().filter(|_| f.picked.len() == 1) else { return };
                let item = &f.items[n];
                let stem = if item.folder { item.name.len() } else { item.name.rfind('.').filter(|i| *i > 0).unwrap_or(item.name.len()) };
                f.writing = Some((Writing::Name(n), Field::new(item.name.clone(), stem)));
            }
            Do::Trash if !chosen.is_empty() => work::work(Work::Trash, chosen, None),
            Do::NewFolder if !f.path.is_empty() => {
                let name = S::FolderName.get(self.lang);
                let Some(f) = self.pane(i).map(|p| &p.folder) else { return };
                let new = work::free_name(std::path::Path::new(&f.path), name, "");
                match std::fs::create_dir(&new) {
                    Ok(()) => {
                        let name = new.file_name().map(|n| n.to_string_lossy().into_owned());
                        self.pane_mut(i).unwrap().wanted = name;
                        self.read(i);
                    }
                    Err(e) => crate::log(&format!("new folder: {e}")),
                }
            }
            Do::Properties => {
                let what = chosen.first().cloned().unwrap_or_else(|| f.path.clone());
                desktop::properties(&what);
            }
            Do::More => chosen.first().into_iter().for_each(|c| desktop::menu(c)),
            _ => {}
        }
    }
}
