//! Menus, panels, the launcher and the settings window: opening, sizing and closing them.

use super::*;

/// Between a change of order and its writing: one goes from window to window all day.
const RECENTS: Duration = Duration::from_secs(60);

pub(super) fn recents_file() -> PathBuf {
    config_dir().join("recent.txt")
}

impl App {
    pub(super) fn open(&mut self, source: Action, content: Content, anchor: Anchor) -> Result<()> {
        self.close_popup(false);
        self.photographed();
        let screen = self.at.min(self.screens.len() - 1);
        let s = &self.screens[screen];
        let k = s.at.scale;
        let size = match &content {
            Content::Menu { entries, .. } => {
                let mut d = crate::gfx::Draw::new(&self.p.gfx, &mut self.p.atlas, &self.p.icons, k);
                menu::size(&mut d, entries, self.lang)
            }
            Content::Panel(kind) => panel::size(*kind, &self.model),
            Content::Switch(list, _) => list.size,
            Content::Power => s.size(),
        };
        let (sw, sh) = s.size();
        // Position of the pane; the surface around it is larger by the shadow margin.
        let (w, h) = (size.0 - 2.0 * MARGIN, size.1 - 2.0 * MARGIN);
        // It grows out of the drop in the middle of the bar, and takes its place.
        let drop = match &anchor {
            Anchor::Below(r) if source == Action::Panel(PanelKind::Media) && r.w > 1.0 => self.model.bar.island.and(Some(*r)),
            _ => None,
        };
        let (x, y, reveal) = match anchor {
            Anchor::Below(r) if drop.is_some() => (
                r.center().0 - w * 0.5,
                self.theme.bar_margin * (1.0 - 0.5 * self.screens[screen].bar_solid.target) + self.theme.island_inset(),
                Reveal::growing((r.w, self.theme.bar_height - 2.0 * self.theme.island_inset())),
            ),
            // The pill is in the middle of the screen, and so is what hangs from it.
            Anchor::Below(r) if source == Action::Panel(PanelKind::Media) && self.cfg.bar.center.contains(&Module::Media) => {
                (r.center().0 - w * 0.5, self.theme.bar_height + self.theme.bar_margin + 6.0, Reveal::default())
            }
            Anchor::Below(r) => (r.x, self.theme.bar_height + self.theme.bar_margin + 6.0, Reveal::default()),
            Anchor::Dock(at, glass) => {
                let (cx, cy) = at.center();
                let (x, y) = match self.theme.dock_edge {
                    Edge::Bottom => (cx - w * 0.5, glass.y - h - 10.0),
                    Edge::Left => (glass.right() + 10.0, cy - h * 0.5),
                    Edge::Right => (glass.x - w - 10.0, cy - h * 0.5),
                };
                (x, y, Reveal::rising())
            }
            // Whoever changes windows is in a hurry.
            Anchor::Middle if matches!(content, Content::Switch(..)) => ((sw - w) * 0.5, (sh - h) * 0.5, Reveal::done()),
            Anchor::Middle | Anchor::Whole => ((sw - w) * 0.5, (sh - h) * 0.42, Reveal::rising()),
            Anchor::Same(x, y) => (x, y, Reveal::done()),
        };
        let (x, y) = (x.clamp(8.0, (sw - w - 8.0).max(8.0)), y.clamp(if drop.is_some() { 0.0 } else { 8.0 }, (sh - h - 8.0).max(8.0)));
        let whole = matches!(content, Content::Power);
        let at = if whole {
            let (w, h) = s.size_px();
            [s.at.rect.left, s.at.rect.top, w, h]
        } else {
            [s.at.rect.left + s.px(x - MARGIN), s.at.rect.top + s.px(y - MARGIN), s.px(size.0), s.px(size.1)]
        };
        let title = match &content {
            Content::Menu { .. } => "Menu",
            Content::Switch(..) => S::Switcher.get(self.lang),
            Content::Power => S::DoShutDown.get(self.lang),
            Content::Panel(k) => match k {
                PanelKind::Cpu => S::Processor,
                PanelKind::Memory => S::Memory,
                PanelKind::Gpu => S::Graphics,
                PanelKind::Pads => S::Gamepads,
                PanelKind::Phone => S::Phone,
                PanelKind::Media => S::NowPlaying,
                PanelKind::Volume => S::Volume,
                PanelKind::Tray => S::HiddenIcons,
                PanelKind::Control => S::ControlCenter,
                PanelKind::Calendar => S::Clock,
                PanelKind::Network => S::Network,
                PanelKind::Battery => S::Battery,
                PanelKind::Launcher => S::Launcher,
                PanelKind::Displays => S::ScreensLabel,
                PanelKind::About => S::ThisPc,
                PanelKind::Notices => S::Notices,
                PanelKind::Timer => S::Timer,
                PanelKind::Bluetooth => S::Bluetooth,
                PanelKind::Call => S::OnCall,
            }
            .get(self.lang),
        };
        let mut surface = Surface::new(&self.p.gfx, &self.comp, title, Level::Popup, at, k)?;
        surface.exclude_from_capture(self.hidden);
        if s.bar.as_ref().is_some_and(Surface::shown) && drop.is_none() && !whole {
            surface.let_through(s.at.rect.top + s.px(self.theme.bar_height + self.theme.bar_margin) - at[1]);
        }
        if matches!(content, Content::Panel(PanelKind::Launcher)) {
            surface.input.focus = Some(launcher::query());
        }
        if whole {
            surface.input.focus = Some(view_power::sure());
        }
        // A meeting that was just moved: not at every glance either.
        let old = self.outlook_read.is_none_or(|t| t.elapsed() > Duration::from_secs(2 * 60));
        if matches!(content, Content::Panel(PanelKind::Calendar)) && self.model.outlook.on && self.outlook.is_none() && old {
            self.outlook_at = Some(Instant::now());
        }
        self.popup = Some(Popup { surface, screen, content, reveal, source, passing: self.passing });
        self.covered();
        // First frame before showing the window: it must not flash empty.
        self.frame()?;
        if let Some(p) = &mut self.popup {
            // One that opened by itself must not take the keyboard from whoever is writing.
            p.surface.show(!p.passing);
        }
        self.redraw_bar();
        self.redraw_dock();
        Ok(())
    }

    /// The island opens while the pointer stays on it, and closes when it has left.
    pub(super) fn pass(&mut self, h: isize, at: Option<(f32, f32)>) {
        let now = Instant::now();
        if let Some(p) = self.popup.as_ref().filter(|p| p.passing) {
            if p.surface.hwnd.0 as isize == h {
                let (w, h) = p.surface.size();
                let on = at.is_some_and(|(x, y)| Rect::new(0.0, 0.0, w, h).inset(MARGIN - 6.0).contains(x, y));
                self.pass_at = if on { None } else { self.pass_at.or(Some(now + Duration::from_millis(320))) };
            }
            return;
        }
        let bar = self.screens.iter().filter_map(|s| s.bar.as_ref()).find(|b| b.hwnd.0 as isize == h);
        let Some(bar) = bar.filter(|_| self.cfg.bar.island_hover && self.model.bar.island.is_some() && self.popup.is_none()) else {
            return;
        };
        let drop = |n: &Node| n.action == Some(Action::Panel(PanelKind::Media));
        let on = at.is_some_and(|(x, y)| bar.nodes.iter().find(|n| n.rect.contains(x, y)).is_some_and(drop));
        // Long enough for those who only cross it.
        let on = on && matches!(self.gesture, Gesture::None);
        self.pass_at = if on { self.pass_at.or(Some(now + Duration::from_millis(200))) } else { None };
    }

    /// The pointer has stayed, or stayed away.
    pub(super) fn passed(&mut self) -> Result<()> {
        self.pass_at = None;
        match &self.popup {
            Some(p) if p.passing => {
                if matches!(self.gesture, Gesture::Slide { .. }) {
                    self.pass_at = Some(Instant::now() + Duration::from_millis(320));
                } else {
                    let ours = unsafe { GetForegroundWindow() } == p.surface.hwnd;
                    self.close_popup(ours);
                }
            }
            Some(_) => {}
            None => {
                self.at = self.under_pointer();
                self.passing = true;
                let done = self.act(Action::Panel(PanelKind::Media));
                self.passing = false;
                done?;
                // Unless the pointer shows up on it.
                self.pass_at = Some(Instant::now() + Duration::from_millis(700));
            }
        }
        Ok(())
    }

    /// `refocus`: give the keyboard back to the application the menu was opened from.
    pub(super) fn close_popup(&mut self, refocus: bool) {
        self.end_fetch(false);
        let Some(mut p) = self.popup.take() else { return };
        p.reveal.close();
        if let Content::Switch(_, thumbs) = &mut p.content {
            thumbs.clear();
            self.switching = None;
            winkey::turned();
        }
        p.surface.dirty = true;
        p.surface.input = Input::default();
        if matches!(p.source, Action::DeskMenu(_) | Action::Menu(MenuKind::Desk | MenuKind::Card(_))) {
            if refocus {
                self.focus_desk(p.screen);
            }
        } else if refocus && self.front != 0 {
            let _ = unsafe { SetForegroundWindow(HWND(self.front as _)) };
        }
        let detail = matches!(p.content, Content::Panel(PanelKind::Cpu | PanelKind::Memory | PanelKind::Gpu));
        self.helper = None;
        self.finder = None;
        (self.model.arranging, self.model.held) = (false, None);
        self.model.pulled = None;
        if self.month != 0 || self.day.is_some() {
            (self.month, self.day) = (0, None);
            self.read_calendar();
        }
        let screen = p.screen;
        self.leave_at = None;
        self.closing.push(p);
        if detail {
            self.forget_processes();
            self.sample_at = self.sample_at.max(Instant::now() + Duration::from_secs(1));
        }
        self.trim_at = Some(Instant::now() + Duration::from_secs(2));
        self.leave(screen);
        // Dismissed on purpose, with the pointer elsewhere: everything goes together.
        if refocus && let Some(s) = self.screens.get_mut(screen) {
            let held = s.bar.iter().chain(&s.dock).any(|f| f.input.pointer.is_some());
            if s.hide_at.is_some() && !held {
                s.hide_at = Some(Instant::now());
            }
        }
        self.redraw_bar();
        self.redraw_dock();
    }

    pub(super) fn dock_menu(&mut self, key: &str) -> Vec<Entry> {
        let l = self.lang;
        if key == "launcher" {
            return vec![
                Entry::new(S::TaskManager.get(l), "", Action::System(SystemOp::TaskManager)),
                Entry::rule(),
                Entry::new(S::OpenTrash.get(l), "", Action::Panel(PanelKind::Launcher)),
                Entry::new(S::SettingsMenu.get(l), "", Action::OpenSettings),
            ];
        }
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
        // A game runs once.
        if open == 0 || prism::id_of(key).is_none() {
            v.push(Entry::new(if open > 0 { S::NewWindow } else { S::OpenTrash }.get(l), "", Action::Launch(key.into())));
        }
        // The window that is in front, or the only one there is.
        let mut own = self.wins.iter().filter(|w| w.key == key);
        if let Some(w) = own.clone().find(|w| w.hwnd == self.front).or_else(|| own.next()) {
            v.push(Entry::new(S::OnTop.get(l), "", Action::OnTop(w.hwnd)).checked(commands::is_on_top(w.hwnd)));
        }
        if self.screens.len() > 1 && self.wins.iter().any(|w| w.key == key && w.hwnd == self.front) {
            v.push(Entry::new(S::NextScreen.get(l), "", Action::Window(WindowOp::NextScreen)));
        }
        if !key.starts_with("shell:") && suite::of(key).is_none() {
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

    /// Place of the control that triggered `a`, on the monitor in use.
    pub(super) fn anchor(&self, a: &Action) -> Anchor {
        let s = &self.screens[self.at.min(self.screens.len() - 1)];
        let find = |s: &Option<Surface>, f: &dyn Fn(&Node) -> bool| s.as_ref().and_then(|s| s.nodes.iter().find(|n| f(n)).map(|n| n.rect));
        if matches!(a, Action::Panel(PanelKind::Launcher | PanelKind::About | PanelKind::Displays)) {
            return Anchor::Middle;
        }
        if matches!(
            a,
            Action::DeskMenu(_) | Action::Menu(MenuKind::Quick | MenuKind::Desk | MenuKind::Card(_) | MenuKind::Title | MenuKind::Snow)
        ) {
            let mut p = POINT::default();
            let _ = unsafe { GetCursorPos(&mut p) };
            let k = s.at.scale;
            let at = Rect::new((p.x - s.at.rect.left) as f32 / k, (p.y - s.at.rect.top) as f32 / k, 0.0, 0.0);
            if matches!(a, Action::Menu(MenuKind::Title | MenuKind::Snow)) || s.widgets.as_ref().is_some_and(|w| w.input.pointer.is_some())
            {
                return Anchor::Same(at.x, at.y);
            }
            return match &s.dock {
                Some(d) if d.input.pointer.is_some() => Anchor::Dock(
                    at,
                    s.dock_view.glass.translate((d.pos.0 - s.at.rect.left) as f32 / k, (d.pos.1 - s.at.rect.top) as f32 / k),
                ),
                _ => Anchor::Below(Rect { y: 0.0, ..at }),
            };
        }
        if let (Some(r), Some(d)) = (find(&s.dock, &|n| n.alt.as_ref() == Some(a) || n.action.as_ref() == Some(a)), &s.dock) {
            let (left, top) = ((d.pos.0 - s.at.rect.left) as f32 / d.scale, (d.pos.1 - s.at.rect.top) as f32 / d.scale);
            let glass = s.dock_view.drop.map_or(s.dock_view.glass, |x| x.union(&s.dock_view.glass));
            return Anchor::Dock(r.translate(left, top), glass.translate(left, top));
        }
        if matches!(a, Action::Panel(PanelKind::Timer | PanelKind::Bluetooth | PanelKind::Call)) {
            return Anchor::Middle;
        }
        let first = Rect::new(s.zone(self.cfg.bar.ultrawide).0 + 12.0, 0.0, 0.0, 0.0);
        Anchor::Below(find(&s.bar, &|n| n.action.as_ref() == Some(a)).unwrap_or(first))
    }

    /// Gives an open panel the size its new content needs.
    pub(super) fn fit_popup(&mut self) -> Result<()> {
        let Some(p) = &mut self.popup else { return Ok(()) };
        let Content::Panel(kind) = p.content else { return Ok(()) };
        let s = &self.screens[p.screen];
        let (w, h) = panel::size(kind, &self.model);
        let (w, h) = (s.px(w), s.px(h));
        p.surface.dirty = true;
        p.surface.place([p.surface.pos.0, p.surface.pos.1.min(s.at.rect.bottom - h), w, h])
    }

    // ----------------------------------------------------------------------------------------------------------- launcher

    pub(super) fn open_launcher(&mut self) {
        let l = &mut self.model.launcher;
        l.query.clear();
        l.selected = false;
        l.only = Only::All;
        self.search();
        // What was installed since last time will slip in when the new list arrives.
        self.load(vec![Job::Programs(self.cfg.plugins.prism)]);
    }

    /// Finds what answers the query, and asks for the pictures of the page on display.
    pub(super) fn search(&mut self) {
        let l = &mut self.model.launcher;
        l.page = 0;
        let q = search::fold(&l.query);
        let programs = l.programs.iter().enumerate();
        let mut found: Vec<(i32, Hit)> = programs.filter_map(|(i, p)| Some((launcher::score(p, &q)?, Hit::Program(i)))).collect();
        if l.commands {
            found.extend(Tool::ALL.into_iter().filter_map(|t| Some((t.score(&q, self.lang)?, Hit::Tool(t)))));
        }
        // Those that do as well stay in the order they came in.
        found.sort_by_key(|(s, _)| -s);
        l.found = found.into_iter().map(|f| f.1).collect();
        l.sum = if self.cfg.launcher.sums { sum::solve(&l.query) } else { None };
        l.timer = if l.commands { timer::asked(&q) } else { None };
        // The program list may also arrive once it is closed.
        l.looking =
            l.finds && q.trim().chars().count() > 1 && matches!(&self.popup, Some(p) if p.source == Action::Panel(PanelKind::Launcher));
        if l.looking {
            let q = l.query.clone();
            let (ctl, lang) = (self.ctl, self.lang);
            self.finder.get_or_insert_with(|| Finder::start(ctl, WM_FOUND, lang)).ask(&q);
        } else {
            self.show_files(Vec::new());
        }
        self.fill_home();
        self.load_program_icons();
    }

    /// The index has answered.
    pub(super) fn files_found(&mut self) {
        let Some((q, files)) = self.finder.as_ref().and_then(|f| f.answers.try_iter().last()) else { return };
        // To what was typed before: the next answer is on its way.
        if q == self.model.launcher.query {
            self.model.launcher.looking = false;
            self.show_files(files);
            self.load_program_icons();
        }
    }

    /// Their pictures leave with them: one types a lot of words that are only the beginning of another.
    fn show_files(&mut self, files: Vec<Found>) {
        let l = &mut self.model.launcher;
        let old = std::mem::replace(&mut l.files, files);
        for f in old.iter().filter(|o| !l.files.iter().any(|n| n.path == o.path)) {
            self.asked.remove(&f.path);
            if let Some(id) = l.icons.remove(&f.path) {
                self.p.icons.remove(id);
            }
        }
    }

    /// The first page of the launcher: favorites, then what was opened last and is not one of them.
    pub(super) fn fill_home(&mut self) {
        let l = &mut self.model.launcher;
        let at = |target: &str| l.programs.iter().position(|p| p.target == target);
        let favorites: Vec<usize> = self.cfg.launcher.favorites.iter().filter_map(|f| at(f)).take(launcher::FAVORITES).collect();
        let room = launcher::room(favorites.len());
        let mut recent = Vec::new();
        for r in &self.recents {
            let own = |p: &Program| p.key == r.key;
            let i = at(&r.target).filter(|i| own(&l.programs[*i])).or_else(|| l.programs.iter().position(own));
            if let Some(i) = i.filter(|i| recent.len() < room && !favorites.contains(i) && !recent.contains(i)) {
                recent.push(i);
            }
        }
        (l.favorites, l.recent) = (favorites, recent);
    }

    pub(super) fn turn_favorite(&mut self, target: String) {
        let mut all = self.cfg.launcher.favorites.clone();
        match all.iter().position(|f| *f == target) {
            Some(i) => drop(all.remove(i)),
            None => all.push(target),
        }
        let list: toml_edit::Array = all.iter().map(String::as_str).collect();
        self.edit(|src| config::edit(src, "launcher.favorites", Some(list.clone().into())));
        self.fill_home();
        self.turn_page(0);
        self.load_program_icons();
    }

    /// Remembers a program that was opened from here.
    pub(super) fn opened(&mut self, target: &str) {
        if let Some(p) = self.model.launcher.programs.iter().find(|p| p.target == target).filter(|_| self.cfg.launcher.recent) {
            recent::opened(&mut self.recents, &p.key, &p.target);
            self.recents_at.get_or_insert(Instant::now() + RECENTS);
        }
    }

    /// Remembers the program in front. At first, all those that are open.
    pub(super) fn in_front(&mut self, key: Option<&str>) {
        if !self.cfg.launcher.recent {
            return;
        }
        let mut new = false;
        if self.recents.is_empty() {
            self.wins.iter().rev().for_each(|w| new |= recent::used(&mut self.recents, &w.key));
        }
        new |= key.is_some_and(|k| recent::used(&mut self.recents, k));
        if new {
            self.recents_at.get_or_insert(Instant::now() + RECENTS);
        }
    }

    pub(super) fn save_recents(&mut self) {
        if self.recents_at.take().is_some() {
            let _ = std::fs::write(recents_file(), recent::write(&self.recents));
        }
    }

    /// What was opened is nobody's business any more.
    pub(super) fn forget_recents(&mut self) {
        self.recents_at = None;
        if !std::mem::take(&mut self.recents).is_empty() {
            let _ = std::fs::remove_file(recents_file());
        }
    }

    pub(super) fn load_program_icons(&mut self) {
        let l = &self.model.launcher;
        let page = launcher::shown(l).into_iter();
        let page = page.filter_map(|h| match h {
            Hit::Program(i) => l.programs.get(i).map(|p| &p.target),
            Hit::File(i) => l.files.get(i).map(|f| &f.path),
            _ => None,
        });
        let missing: Vec<Job> = page.filter(|t| self.asked.insert((*t).clone())).map(|t| Job::ProgramIcon(t.clone())).collect();
        self.load(missing);
        self.redraw_popup();
    }

    pub(super) fn turn_page(&mut self, by: i32) {
        let l = &mut self.model.launcher;
        let last = launcher::pages(l) as i32 - 1;
        let page = (l.page as i32 + by).clamp(0, last) as usize;
        if page != l.page {
            l.page = page;
            self.load_program_icons();
        }
    }

    /// The names stay, so that the next opening is instant. The pictures are what weighs.
    pub(super) fn forget_programs(&mut self) {
        self.asked.clear();
        for (_, id) in self.model.launcher.icons.drain() {
            self.p.icons.remove(id);
        }
    }

    /// Text typed into the launcher, or into the settings.
    pub(super) fn typed(&mut self, h: isize, c: char) {
        let owner = self.ctl;
        if let Some((f, dirty)) = self.field(h) {
            match c {
                '\u{8}' => f.backspace(),
                '\u{7f}' => f.backspace_word(),
                '\u{1}' => f.select_all(),
                '\u{3}' | '\u{18}' if !f.selected().is_empty() => {
                    clipboard::set_text(owner, f.selected());
                    if c == '\u{18}' {
                        f.cut();
                    }
                }
                '\u{16}' => f.insert(clipboard::text().unwrap_or_default().trim()),
                c => f.insert(c.encode_utf8(&mut [0; 4])),
            }
            *dirty = true;
            return;
        }
        if self.is_desk(h) {
            return self.desk_shortcut(c);
        }
        let Some(p) = self.popup.as_mut().filter(|p| p.surface.hwnd.0 as isize == h) else { return };
        if !matches!(p.content, Content::Panel(PanelKind::Launcher)) {
            return;
        }
        let l = &mut self.model.launcher;
        if c == '\u{1}' {
            l.selected = !l.query.is_empty();
            p.surface.dirty = true;
            return;
        }
        if std::mem::take(&mut l.selected) && (!c.is_control() || matches!(c, '\u{8}' | '\u{7f}')) {
            l.query.clear();
        }
        let q = &mut l.query;
        match c {
            '\u{8}' => drop(q.pop()),
            // Ctrl+Backspace: the whole word.
            '\u{7f}' => q.truncate(q.trim_end().rfind(' ').map_or(0, |i| i + 1)),
            c if !c.is_control() && q.len() < 64 && !(c == ' ' && q.is_empty()) => q.push(c),
            _ => return,
        }
        (p.surface.input.focus, p.surface.input.keyboard) = (Some(launcher::query()), false);
        self.search();
    }

    /// Keys the launcher treats in its own way. Returns true if it did.
    pub(super) fn launcher_key(&mut self, vk: VIRTUAL_KEY) -> Result<bool> {
        let Some(p) = self.popup.as_mut().filter(|p| matches!(p.content, Content::Panel(PanelKind::Launcher))) else { return Ok(false) };
        if matches!(vk, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN) {
            self.model.launcher.selected = false;
        }
        let answer = |n: &&Node| matches!(n.action, Some(Action::Open(_))) || n.role == Role::MenuItem;
        let programs: Vec<Node> = p.surface.nodes.iter().filter(answer).cloned().collect();
        let on = p.surface.input.keyboard.then_some(p.surface.input.focus).flatten();
        let at = programs.iter().position(|n| Some(n.id) == on);
        let step = match vk {
            VK_LEFT => -1,
            VK_RIGHT => 1,
            VK_UP | VK_DOWN => 0,
            VK_PRIOR | VK_NEXT => {
                self.turn_page(if vk == VK_NEXT { 1 } else { -1 });
                return Ok(true);
            }
            // The rest of the word. Once it is there, the key goes on to what follows.
            VK_TAB if on.is_none() || on == Some(launcher::query()) => {
                let Some((whole, _)) = launcher::rest(&self.model.launcher, self.lang).filter(|r| r.0 != self.model.launcher.query) else {
                    return Ok(false);
                };
                self.model.launcher.query = whole;
                self.search();
                return Ok(true);
            }
            VK_ESCAPE if !self.model.launcher.query.is_empty() => {
                self.model.launcher.query.clear();
                self.search();
                return Ok(true);
            }
            // The first answer, unless something else was picked.
            VK_RETURN if on.is_none() || on == Some(launcher::query()) => {
                // From the list rather than from the screen, which a fast typist is ahead of.
                let l = &self.model.launcher;
                let first = || launcher::shown(l).first().and_then(|h| launcher::action(*h, &self.model));
                let a = match (l.sum, l.timer) {
                    (Some(_), _) => Some(Action::CopySum),
                    (_, Some(s)) => Some(Action::Timer(Tick::Start(s))),
                    // The files are about to say whether there is any need to go that far.
                    _ => first().filter(|a| *a != Action::SearchWeb || !l.looking),
                };
                if let Some(a) = a {
                    self.act(a)?;
                }
                return Ok(true);
            }
            // A space is part of the text.
            VK_SPACE => return Ok(true),
            _ => return Ok(false),
        };
        let next = match at {
            None => Some(0),
            // The rows are not all as long: the nearest one in the next.
            Some(i) if step == 0 => {
                let from = programs[i].rect;
                let far = |n: &Node| if vk == VK_DOWN { n.rect.y - from.y } else { from.y - n.rect.y };
                let rows = programs.iter().enumerate().filter(|(_, n)| far(n) > 1.0);
                let by = |n: &Node| (far(n), (n.rect.x - from.x).abs());
                rows.min_by(|a, b| by(a.1).partial_cmp(&by(b.1)).unwrap_or(std::cmp::Ordering::Equal)).map(|r| r.0)
            }
            Some(i) => usize::try_from(i as isize + step).ok().filter(|i| *i < programs.len()),
        };
        match next.and_then(|i| programs.get(i)) {
            Some(n) => (p.surface.input.focus, p.surface.input.keyboard, p.surface.dirty) = (Some(n.id), true, true),
            None if step > 0 || vk == VK_DOWN => self.turn_page(1),
            None => self.turn_page(-1),
        }
        Ok(true)
    }

    // ----------------------------------------------------------------------------------------------------------- settings

    /// The line being written on this surface, and the flag that has it drawn again.
    fn field(&mut self, h: isize) -> Option<(&mut Field, &mut bool)> {
        if let Some(i) = self.screens.iter().position(|s| s.widgets.as_ref().is_some_and(|w| w.hwnd.0 as isize == h)) {
            let named = |n: &(String, Field)| self.screens[i].desk.holds(&n.0);
            if !self.model.naming.as_ref().is_some_and(named) {
                return None;
            }
            let dirty = &mut self.screens[i].widgets.as_mut()?.dirty;
            return self.model.naming.as_mut().map(|n| (&mut n.1, dirty));
        }
        let (s, v) = self.settings.as_mut().filter(|(s, _)| s.hwnd.0 as isize == h)?;
        v.edit.as_mut().map(|e| (&mut e.1, &mut s.dirty))
    }

    /// Keys while something is being written. Returns true if they are for it.
    pub(super) fn field_key(&mut self, h: isize, vk: VIRTUAL_KEY) -> bool {
        let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        let desk = self.is_desk(h);
        let Some((f, dirty)) = self.field(h) else { return false };
        *dirty = true;
        match vk {
            VK_LEFT => f.go(Go::Left, shift),
            VK_RIGHT => f.go(Go::Right, shift),
            VK_HOME => f.go(Go::Start, shift),
            VK_END => f.go(Go::End, shift),
            VK_DELETE => f.delete(),
            VK_ESCAPE | VK_RETURN | VK_TAB if desk => self.name_done(vk != VK_ESCAPE),
            VK_RETURN | VK_TAB => self.keep_edit(),
            VK_ESCAPE => {
                if let Some((_, v)) = &mut self.settings {
                    v.edit = None;
                }
            }
            _ => {}
        }
        true
    }

    /// Opens the settings where this is written, ready for it.
    pub(super) fn edit_field(&mut self, tab: Tab, what: Written) -> Result<()> {
        self.close_popup(false);
        self.open_settings()?;
        let now = match what {
            Written::City => &self.cfg.weather.city,
            Written::Agenda => &self.cfg.calendar.address,
        };
        if let Some((s, v)) = &mut self.settings {
            v.tab = tab;
            if what == Written::City && !matches!(v.widget, Widget::Weather | Widget::Sun) {
                v.widget = Widget::Weather;
            }
            if v.edit.as_ref().is_none_or(|e| e.0 != what) {
                v.edit = Some((what, Field::new(now.clone(), now.len())));
            }
            s.dirty = true;
        }
        Ok(())
    }

    /// What was written in the settings counts from now on.
    pub(super) fn keep_edit(&mut self) {
        let Some((what, f)) = self.settings.as_mut().and_then(|(_, v)| v.edit.take()) else { return };
        let path = match what {
            Written::City => "weather.city",
            Written::Agenda => "calendar.address",
        };
        self.set(path, Setting::Text(f.text.trim().to_owned()));
        self.redraw_settings();
    }

    /// Where a window of this size goes when it opens, and the scale there.
    fn middle(&self, (w, h): (f32, f32)) -> ([i32; 4], f32) {
        let s = &self.screens[self.at.min(self.screens.len() - 1)];
        let k = s.at.scale;
        let (w, h) = ((w * k) as i32, (h * k) as i32);
        let (sw, sh) = s.size_px();
        ([s.at.rect.left + (sw - w) / 2, s.at.rect.top + ((sh - h) as f32 * 0.42) as i32, w, h], k)
    }

    pub(super) fn read_about(&mut self) {
        let sizes: Vec<String> = self.screens.iter().map(|s| format!("{} × {}", s.size_px().0, s.size_px().1)).collect();
        self.model.about = about::read(self.p.gfx.name.clone(), sizes.join(" · "));
    }

    pub(super) fn open_tasks(&mut self) -> Result<()> {
        if let Some((s, v)) = &mut self.tasks {
            v.reveal = Reveal::done();
            let _ = unsafe { SetForegroundWindow(s.hwnd) };
            return Ok(());
        }
        let (at, k) = self.middle(tasks::size());
        let s = Surface::new(&self.p.gfx, &self.comp, S::TaskManager.get(self.lang), Level::Window, at, k)?;
        s.exclude_from_capture(self.hidden);
        self.tasks = Some((s, TasksView::default()));
        // The first sample only gives a point to measure from.
        self.sample();
        self.sample_at = Instant::now() + Duration::from_millis(400);
        self.covered();
        self.frame()?;
        if let Some((s, _)) = &mut self.tasks {
            s.show(true);
        }
        Ok(())
    }

    pub(super) fn open_settings(&mut self) -> Result<()> {
        if let Some((s, _)) = &self.settings {
            let _ = unsafe { SetForegroundWindow(s.hwnd) };
            return Ok(());
        }
        let (at, k) = self.middle(settings::size());
        let title = format!("Œdess — {}", S::Settings.get(self.lang));
        let s = Surface::new(&self.p.gfx, &self.comp, &title, Level::Window, at, k)?;
        s.exclude_from_capture(self.hidden);
        self.settings = Some((s, SettingsView::default()));
        self.covered();
        self.frame()?;
        if let Some((s, _)) = &mut self.settings {
            s.show(true);
        }
        Ok(())
    }
}
