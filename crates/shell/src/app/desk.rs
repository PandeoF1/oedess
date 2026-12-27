//! The desktop under our care: choosing, naming, moving and throwing away what lies on it.

use super::*;
use crate::views::desk::Band;

impl App {
    pub(super) fn is_desk(&self, h: isize) -> bool {
        self.desk_of(h).is_some()
    }

    fn desk_of(&self, h: isize) -> Option<usize> {
        self.screens.iter().position(|s| s.widgets.as_ref().is_some_and(|w| w.hwnd.0 as isize == h))
    }

    /// Whether the whole desktop is ours, rather than what we put on that of Explorer.
    fn owns_desk(&self) -> bool {
        self.cfg.desktop.icons != DeskIcons::Windows
    }

    pub(super) fn redraw_desk(&mut self) {
        self.screens.iter_mut().for_each(Screen::redraw_widgets);
    }

    /// Gives the keyboard to the desktop of monitor `i`.
    pub(super) fn focus_desk(&self, i: usize) {
        if let Some(w) = self.screens.get(i).and_then(|s| s.widgets.as_ref()).filter(|_| self.owns_desk()) {
            let _ = unsafe { SetForegroundWindow(w.hwnd) };
        }
    }

    /// A button goes down on the desktop, over `file` or not.
    pub(super) fn press_desk(&mut self, h: isize, file: Option<&str>) {
        if let Some(i) = self.desk_of(h) {
            self.focus_desk(i);
        }
        let picked = &mut self.model.picked;
        match file {
            Some(f) if several() => match picked.iter().position(|p| p == f) {
                Some(i) => drop(picked.remove(i)),
                None => picked.push(f.to_owned()),
            },
            // One of several: they may be about to be carried together.
            Some(f) if picked.iter().any(|p| p == f) => {}
            Some(f) => *picked = vec![f.to_owned()],
            None if several() => {}
            None => picked.clear(),
        }
    }

    /// Clicked and released in place.
    pub(super) fn pick_file(&mut self, path: String) {
        if several() {
            return;
        }
        let quick = Duration::from_millis(unsafe { GetDoubleClickTime() } as u64);
        if self.picked_at.take().is_some_and(|(t, p)| t.elapsed() < quick && p == path) {
            self.open_path(&path);
        } else {
            self.picked_at = Some((Instant::now(), path.clone()));
        }
        self.model.picked = vec![path];
        self.redraw_desk();
    }

    /// Follows the pointer while something is held, or while a rectangle is drawn.
    pub(super) fn drag_desk(&mut self, h: isize, at: (f32, f32)) {
        let Some(i) = self.desk_of(h) else { return };
        match &self.gesture {
            Gesture::Carry { .. } => {
                self.screens[i].desk.carry_to(at);
                let mut p = POINT::default();
                let _ = unsafe { GetCursorPos(&mut p) };
                let under = unsafe { WindowFromPoint(p) }.0 as isize;
                let files = self.screens[i].desk.carried_files();
                if !files.is_empty() && !self.is_desk(under) {
                    // Over another program, or the dock: from here on it is a matter between programs.
                    self.gesture = Gesture::None;
                    self.screens[i].desk.carry = None;
                    if let Some(w) = &mut self.screens[i].widgets {
                        w.input = Input::default();
                    }
                    self.redraw_desk();
                    let _ = self.frame();
                    let _ = unsafe { ReleaseCapture() };
                    if let Err(e) = files::carry_out(&files) {
                        crate::log(&format!("carrying files out: {e}"));
                    }
                }
            }
            Gesture::Band { kept, .. } => {
                let kept = kept.clone();
                let d = &mut self.screens[i].desk;
                if let Some(b) = &mut d.band {
                    b.pull(at);
                }
                let new = d.banded().into_iter().filter(|p| !kept.contains(p)).collect::<Vec<_>>();
                self.model.picked = [kept, new].concat();
            }
            _ => {}
        }
        self.redraw_desk();
    }

    /// The pointer has gone far enough from where it was pressed: it means to move something, or to select.
    pub(super) fn start_drag(&mut self, h: isize, from: (f32, f32), at: (f32, f32)) {
        let Some(i) = self.desk_of(h) else { return };
        self.name_done(true);
        let d = &mut self.screens[i].desk;
        if d.hit(from).is_some() {
            d.grab(from, at, &self.model.picked);
            self.gesture = Gesture::Carry { surface: h };
        } else if self.owns_desk() {
            // With no icons there is nothing to select: it is there for the pleasure of it.
            self.screens[i].desk.band = Some(Band::new(from, at));
            if let Some(w) = &mut self.screens[i].widgets
                && let Err(e) = w.wake(&self.p.gfx, true)
            {
                crate::log(&format!("selecting on the desktop: {e}"));
            }
            self.gesture = Gesture::Band { surface: h, kept: self.model.picked.clone() };
        }
    }

    pub(super) fn drop_carried(&mut self) {
        for s in &mut self.screens {
            if let Some(folder) = s.desk.under(&self.model.files) {
                let to = PathBuf::from(&folder.path);
                files::work(Work::Move, s.desk.carried_files(), Some(to));
                s.desk.carry = None;
            } else {
                self.places.extend(s.desk.drop());
            }
        }
        self.keep_places();
        self.arrange_desk();
    }

    fn keep_places(&mut self) {
        // What was deleted long ago has no place any more.
        let files = &self.model.files;
        self.places
            .retain(|k, _| !k.contains('\\') || files.is_empty() || files.iter().any(|f| f.path == *k) || std::path::Path::new(k).exists());
        desktop::save_places(&self.places);
    }

    /// Files dropped on the desktop, by another program or by us.
    pub(super) fn files_landed(&mut self, h: isize, (x, y): (i32, i32), files: Vec<String>) {
        let Some(i) = self.desk_of(h) else { return };
        let Some(folder) = desktop::folders().into_iter().next() else { return };
        let k = self.screens[i].at.scale;
        let (x, y) = (x as f32 / k - 48.0, y as f32 / k - 40.0);
        let mut there = 0;
        let mut place = |me: &mut Self, path: String| {
            if me.screens[i].at.primary {
                let step = 104.0 * there as f32;
                me.places.insert(path, (x, y + step));
                there += 1;
            }
        };
        let (mut moved, mut copied) = (Vec::new(), Vec::new());
        for f in files {
            let p = PathBuf::from(&f);
            if self.model.files.iter().any(|o| o.path == f) {
                place(self, f);
                continue;
            }
            if let Some(name) = p.file_name() {
                place(self, folder.join(name).to_string_lossy().into_owned());
            }
            let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
            if files::same_drive(&f, &folder) && !ctrl { moved.push(f) } else { copied.push(f) }
        }
        files::work(Work::Move, moved, Some(folder.clone()));
        files::work(Work::Copy, copied, Some(folder));
        desktop::save_places(&self.places);
        self.arrange_desk();
    }

    // -------------------------------------------------------------------------------------------------------------- menus

    pub(super) fn file_menu(&mut self, path: &str) -> Vec<Entry> {
        if !self.model.picked.iter().any(|p| p == path) {
            self.model.picked = vec![path.to_owned()];
            self.redraw_desk();
        }
        let one = self.model.picked.len() == 1;
        let e = |s: S, hint: &str, op| Entry::new(s.get(self.lang), hint, Action::Files(op));
        let (enter, delete) = if self.lang == Lang::Fr { ("Entrée", "Suppr") } else { ("Enter", "Del") };
        let mut v = vec![e(S::OpenTrash, enter, FileOp::Open)];
        if one {
            v.push(e(S::Pin, "", FileOp::Pin));
        }
        v.extend([Entry::rule(), e(S::Cut, "Ctrl X", FileOp::Cut), e(S::Copy, "Ctrl C", FileOp::Copy)]);
        if one {
            v.push(e(S::Rename, "F2", FileOp::Rename));
        }
        v.push(e(S::ToTrash, delete, FileOp::Trash));
        if one {
            v.extend([Entry::rule(), e(S::Properties, "", FileOp::Properties), e(S::MoreOptions, "", FileOp::More)]);
        }
        v
    }

    pub(super) fn desk_menu(&self) -> Vec<Entry> {
        let l = self.lang;
        let e = |s: S, op| Entry::new(s.get(l), "", Action::Files(op));
        let own = self.cfg.desktop.icons == DeskIcons::Own;
        let mut v = Vec::new();
        if own {
            v.extend([
                e(S::NewFolder, FileOp::NewFolder),
                e(S::NewFile, FileOp::NewText),
                Entry { hint: "Ctrl V".into(), ..e(S::Paste, FileOp::Paste) }.enabled(clipboard::has_files()),
                Entry::rule(),
                Entry::new(S::ResetPlaces.get(l), "", Action::TidyDesk),
            ]);
        }
        let (label, icons) = if own { (S::HideDeskIcons, DeskIcons::None) } else { (S::ShowDeskIcons, DeskIcons::Own) };
        v.push(Entry::new(label.get(l), "", Action::Set("desktop.icons", Setting::Text(icons.key().into()))));
        let on = self.cfg.widgets.enabled;
        v.push(Entry::new(S::ShowWidgetsMenu.get(l), "", Action::Set("widgets.enabled", Setting::Flag(!on))).checked(on));
        v.extend([
            Entry::new(S::ChooseWidgets.get(l), "", Action::ChooseWidgets),
            Entry::rule(),
            Entry::new(S::ChangeWallpaper.get(l), "", Action::System(SystemOp::WallpaperSettings)),
            Entry::new(S::DisplaySettings.get(l), "", Action::System(SystemOp::DisplaySettings)),
            Entry::new(S::SettingsMenu.get(l), "", Action::OpenSettings),
            Entry::rule(),
            e(S::MoreOptions, FileOp::More),
        ]);
        v
    }

    /// What a right click opens at this point of a desktop, away from any file.
    pub(super) fn menu_at(&self, h: isize, at: (f32, f32)) -> MenuKind {
        match self.desk_of(h).and_then(|i| self.screens[i].desk.hit(at)).map(|s| s.what) {
            Some(Thing::Widget(w)) => MenuKind::Card(w),
            _ if self.desk_of(h).is_some() && self.owns_desk() => MenuKind::Desk,
            _ => MenuKind::Quick,
        }
    }

    pub(super) fn file_op(&mut self, op: FileOp) {
        let picked = self.model.picked.clone();
        let here = desktop::folders().into_iter().next();
        let owner = self.ctl;
        match op {
            // Dozens of windows at once are never what was meant.
            FileOp::Open => picked.iter().take(15).for_each(|p| self.open_path(p)),
            FileOp::Cut | FileOp::Copy if !picked.is_empty() => clipboard::set_files(owner, &picked, op == FileOp::Cut),
            FileOp::Paste => {
                if let (Some((files, cut)), Some(to)) = (clipboard::files(), here) {
                    files::work(if cut { Work::Move } else { Work::Copy }, files, Some(to));
                    if cut {
                        clipboard::clear();
                    }
                }
            }
            FileOp::Rename => self.name_file(),
            FileOp::Trash => files::work(Work::Trash, picked, None),
            FileOp::Pin => {
                if let Some(p) = picked.first().and_then(|p| apps::resolve(p)).filter(|p| !self.pins.iter().any(|o| o.key == p.key)) {
                    if let Some(n) = &p.name {
                        self.windows.set_name(&p.key, n.clone());
                    }
                    self.pins.push(p);
                    self.save_pins();
                }
            }
            FileOp::Properties => picked.iter().take(1).for_each(|p| desktop::properties(p)),
            FileOp::NewFolder | FileOp::NewText => {
                let Some(folder) = here else { return };
                let dir = op == FileOp::NewFolder;
                let (name, ext) = if dir { (S::FolderName, "") } else { (S::TextName, ".txt") };
                let path = files::free_name(&folder, name.get(self.lang), ext);
                let made = if dir { std::fs::create_dir(&path) } else { std::fs::File::create_new(&path).map(drop) };
                match made {
                    Ok(()) => {
                        let path = path.to_string_lossy().into_owned();
                        if let Some(at) = self.menu_place.take() {
                            self.places.insert(path.clone(), (at.0 - 48.0, at.1 - 40.0));
                            desktop::save_places(&self.places);
                        }
                        self.name_next = Some(path);
                        self.read_files();
                    }
                    Err(e) => crate::log(&format!("a new file on the desktop: {e}")),
                }
            }
            FileOp::More => desktop::menu(picked.first().map_or("", String::as_str)),
            _ => {}
        }
    }

    // ------------------------------------------------------------------------------------------------------------- naming

    /// Lets the user write another name for the file that is selected.
    pub(super) fn name_file(&mut self) {
        let [path] = &self.model.picked[..] else { return };
        let Some(f) = self.model.files.iter().find(|f| f.path == *path) else { return };
        // Without the extension: changing it is rarely meant.
        let stem = if f.folder { f.name.len() } else { f.name.rfind('.').filter(|i| *i > 0).unwrap_or(f.name.len()) };
        self.model.naming = Some((f.path.clone(), Field::new(f.name.clone(), stem)));
        if let Some(i) = self.screens.iter().position(|s| s.at.primary) {
            self.focus_desk(i);
        }
        self.redraw_desk();
    }

    /// The end of it. `keep`: with the new name.
    pub(super) fn name_done(&mut self, keep: bool) {
        let Some((path, field)) = self.model.naming.take() else { return };
        self.redraw_desk();
        let Some(f) = self.model.files.iter().find(|f| f.path == path) else { return };
        let name = files::proper(&field.text);
        if !keep || name.is_empty() || name == f.name {
            return;
        }
        let old = PathBuf::from(&path);
        // Shortcuts are shown without their extension.
        let bare = old.file_name().is_some_and(|n| n.to_string_lossy() != f.name);
        let ext = old.extension().filter(|_| bare).map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        let new = old.with_file_name(format!("{name}{ext}"));
        let to = new.to_string_lossy().into_owned();
        if let Some(at) = self.places.get(&path).copied() {
            self.places.insert(to.clone(), at);
            desktop::save_places(&self.places);
        }
        self.picked_later = Some(to);
        files::work(Work::Rename, vec![path], Some(new));
    }

    /// Keys while the desktop has the keyboard. Returns true if they were for it.
    pub(super) fn desk_key(&mut self, h: isize, vk: VIRTUAL_KEY) -> bool {
        let Some(i) = self.desk_of(h).filter(|_| self.owns_desk()) else { return false };
        let step = match vk {
            VK_LEFT => (-1.0, 0.0),
            VK_RIGHT => (1.0, 0.0),
            VK_UP => (0.0, -1.0),
            VK_DOWN => (0.0, 1.0),
            VK_F2 => {
                self.name_file();
                return true;
            }
            VK_DELETE => {
                self.file_op(FileOp::Trash);
                return true;
            }
            VK_RETURN => {
                self.file_op(FileOp::Open);
                return true;
            }
            VK_F5 => {
                self.read_files();
                return true;
            }
            VK_ESCAPE => {
                self.model.picked.clear();
                self.redraw_desk();
                return true;
            }
            _ => return false,
        };
        let next = self.screens[i].desk.next(self.model.picked.last(), step).map(str::to_owned);
        if let Some(p) = next {
            self.model.picked = vec![p];
            self.redraw_desk();
        }
        true
    }

    /// Ctrl and a letter, while the desktop has the keyboard.
    pub(super) fn desk_shortcut(&mut self, c: char) {
        match c {
            '\u{1}' => {
                self.model.picked = self.model.files.iter().map(|f| f.path.clone()).collect();
                self.redraw_desk();
            }
            '\u{3}' => self.file_op(FileOp::Copy),
            '\u{16}' if self.cfg.desktop.icons == DeskIcons::Own => self.file_op(FileOp::Paste),
            '\u{18}' => self.file_op(FileOp::Cut),
            _ => {}
        }
    }
}

/// Ctrl or Shift is held: what is clicked joins the selection, or leaves it.
fn several() -> bool {
    [VK_CONTROL, VK_SHIFT].iter().any(|k| unsafe { GetKeyState(k.0 as i32) } < 0)
}
