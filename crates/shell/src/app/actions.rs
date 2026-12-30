//! What a click does.

use super::*;

impl App {
    fn glass_spot(&self) -> Spot {
        self.settings.as_ref().map_or(Spot::All, |s| s.1.spot)
    }

    pub(super) fn act(&mut self, a: Action) -> Result<()> {
        match a {
            Action::Menu(_) | Action::Panel(_) | Action::DockMenu(_) | Action::DeskMenu(_) => {
                if self.popup.as_ref().is_some_and(|p| p.source == a) {
                    self.close_popup(true);
                    return Ok(());
                }
                let mut anchor = self.anchor(&a);
                let content = match &a {
                    Action::Menu(MenuKind::App(i)) => match menus::top(self.front, *i) {
                        Some(Action::AppMenu(path)) => {
                            let entries = menus::entries(self.front, &path, S::BackMenu.get(self.lang));
                            if entries.is_empty() {
                                return Ok(());
                            }
                            Content::Menu { entries, armed: None }
                        }
                        // Some titles are commands of their own.
                        Some(command) => return self.act(command),
                        None => return Ok(()),
                    },
                    Action::Menu(MenuKind::Input) => {
                        let list = look::layouts(self.front).into_iter();
                        let mut entries: Vec<Entry> =
                            list.map(|(h, name, on)| Entry::new(name, "", Action::Layout(h)).checked(on)).collect();
                        entries.push(Entry::rule());
                        let s = S::LanguageSettings.get(self.lang);
                        entries.push(Entry::new(s, "", Action::System(SystemOp::LanguageSettings)));
                        Content::Menu { entries, armed: None }
                    }
                    Action::Menu(MenuKind::Desk) => Content::Menu { entries: self.desk_menu(), armed: None },
                    Action::DeskMenu(path) => Content::Menu { entries: self.file_menu(path), armed: None },
                    Action::Menu(k) => {
                        let key = self.wins.iter().find(|w| w.hwnd == self.front).map(|w| w.key.clone());
                        let own = !self.model.bar.menus.is_empty();
                        if let (MenuKind::Front, false, Some(key)) = (k, own, key) {
                            let entries = self.dock_menu(&key);
                            return self.open(a, Content::Menu { entries, armed: None }, anchor);
                        }
                        // Next to its own menus, the application's name gives access to the window commands.
                        let k = if *k == MenuKind::Front { &MenuKind::Window } else { k };
                        let space = Space {
                            wide: self.screens[self.here()].is_wide(),
                            screens: self.screens.len(),
                            on_top: self.model.bar.on_top,
                            islands: self.theme.bar_shape == BarShape::Islands,
                            twice: self.cfg.power.confirm == Confirm::Click,
                            update: self.updates.ready.as_ref().map(|r| r.0),
                        };
                        Content::Menu { entries: menu::entries(*k, self.lang, space), armed: None }
                    }
                    Action::DockMenu(key) => {
                        let entries = self.dock_menu(key);
                        if entries.is_empty() {
                            return Ok(());
                        }
                        Content::Menu { entries, armed: None }
                    }
                    Action::Panel(k) => {
                        match k {
                            PanelKind::Tray => {
                                let (from, to) = self.screens[self.at].zone(self.cfg.bar.ultrawide);
                                self.model.bar.tray_room = crate::views::bar::app_room(to - from);
                            }
                            PanelKind::Memory | PanelKind::About if self.model.stats.modules.is_empty() => {
                                self.model.stats.modules = stats::modules()
                            }
                            PanelKind::Launcher => self.open_launcher(),
                            PanelKind::Displays => {
                                self.model.disable = self.cfg.displays.disable;
                                self.read_displays();
                            }
                            PanelKind::Media => self.find_voice(),
                            PanelKind::Pads => self.pads_at = Some(Instant::now()),
                            PanelKind::Phone => self.phone_at = Some(Instant::now()),
                            // How long ago they came.
                            PanelKind::Notices => self.read_notices(),
                            // Quick enough to open with. The rest of the time, a thread looks.
                            PanelKind::Bluetooth => self.model.devices = bluetooth::list(),
                            PanelKind::Call => self.mic_changed(),
                            _ => {}
                        }
                        if *k == PanelKind::About {
                            self.read_about();
                            self.model.stats.mem_total = stats::memory().1;
                        }
                        if *k == PanelKind::Gpu {
                            self.sample_at = Instant::now() + Duration::from_millis(350);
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
                let below = matches!(a, Action::Panel(PanelKind::Network | PanelKind::Bluetooth | PanelKind::Timer));
                if let Some(p) = self.popup.as_ref().filter(|p| below && p.source == Action::Panel(PanelKind::Control)) {
                    // Reached from the control center: take its place.
                    anchor = self.same_place(p);
                }
                if a == Action::Panel(PanelKind::Control) {
                    self.model.control = helper::last(self.screens[self.at.min(self.screens.len() - 1)].at.monitor);
                }
                let topic = match &a {
                    Action::Panel(PanelKind::Control) => Some(Topic::Control(self.screens[self.at.min(self.screens.len() - 1)].at.monitor)),
                    Action::Panel(PanelKind::Network) => Some(Topic::Network),
                    Action::Panel(PanelKind::Bluetooth) => Some(Topic::Bluetooth),
                    _ => None,
                };
                self.open(a, content, anchor)?;
                self.helper = topic.map(|t| Helper::start(t, self.ctl, WM_HELPER));
                return Ok(());
            }
            Action::AppMenu(path) => {
                let Some(p) = &self.popup else { return Ok(()) };
                let (source, anchor) = (p.source.clone(), self.same_place(p));
                let entries = menus::entries(self.front, &path, S::BackMenu.get(self.lang));
                return if entries.is_empty() { Ok(()) } else { self.open(source, Content::Menu { entries, armed: None }, anchor) };
            }
            Action::Power(op) => return self.power(op),
            Action::Cancel => {
                self.close_popup(true);
                return Ok(());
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
            Action::Brightness(v) => {
                self.model.control.brightness = Some(v);
                self.ask(Ask::Brightness(v));
                return Ok(());
            }
            Action::Radio(k, on) => {
                // Shown at once; the helper corrects it if the radio disagrees.
                let c = &mut self.model.control;
                *match k {
                    RadioKind::Wifi => &mut c.wifi,
                    RadioKind::Bluetooth => &mut c.bluetooth,
                } = Some(on);
                self.ask(Ask::Radio(k, on));
                return Ok(());
            }
            Action::Media(op) => {
                match (&self.player, &self.model.playing) {
                    (Some(p), Some(m)) => p.tell(Note::Do(m.track.source.clone(), op)),
                    _ => self.ask(Ask::Media(op)),
                }
                return Ok(());
            }
            Action::Timer(op) => return self.tick(op),
            Action::Tiles(op) => return self.tile_op(op),
            Action::Focus => {
                self.turn_quiet();
                if self.panel() == Some(PanelKind::Launcher) {
                    self.close_popup(true);
                }
                return Ok(());
            }
            Action::Link(id, on) => {
                if let Some(d) = self.model.devices.iter_mut().find(|d| d.id == id) {
                    d.waits = true;
                    let d = d.clone();
                    self.ask(Ask::Link(d, on));
                    self.redraw_popup();
                }
                return Ok(());
            }
            Action::Call(op) => {
                self.call_op(op);
                return Ok(());
            }
            Action::CallVolume(v) => {
                self.call_volume(v);
                return Ok(());
            }
            Action::Only(o) => {
                (self.model.launcher.only, self.model.launcher.page) = (o, 0);
                self.load_program_icons();
                return Ok(());
            }
            Action::SwitchTo(i) => return self.switch_to(i),
            Action::CloseCard(h) => {
                self.close_card(h);
                return Ok(());
            }
            Action::OtherToggle(source) => {
                if let Some(p) = &self.player {
                    p.tell(Note::Do(source, MediaOp::Toggle));
                }
                return Ok(());
            }
            Action::ShowPlayer(source) => {
                if let Some(p) = &self.player {
                    p.tell(Note::Show(source));
                }
                return Ok(());
            }
            Action::Seek(v) => {
                if let (Some(p), Some(m)) = (&self.player, &mut self.model.playing) {
                    // Shown at once; the player will say where it really went.
                    (m.track.position, m.since) = (v * m.track.length, Instant::now());
                    p.tell(Note::Seek(m.track.source.clone(), v));
                    self.redraw_desk();
                    self.redraw_popup();
                }
                return Ok(());
            }
            Action::DeskPick(path) => {
                self.pick_file(path);
                return Ok(());
            }
            Action::TidyDesk => {
                self.close_popup(false);
                // Each stays on its monitor.
                self.places.of.retain(|k, p| k.contains('\\') && !p.screen.is_empty());
                self.places.of.values_mut().for_each(|p| p.at = None);
                desktop::save_places(&self.places);
                self.arrange_desk();
                return Ok(());
            }
            Action::EditCity => return self.edit_field(Tab::Widgets, Written::City),
            Action::Outlook(on) => return self.sign_in(on),
            Action::EditAgenda => return self.edit_field(Tab::Plugins, Written::Agenda),
            Action::Connect(name) => {
                self.ask(Ask::Connect(name));
                return Ok(());
            }
            Action::DarkMode(on) => {
                look::set_dark(on);
                return Ok(());
            }
            Action::Month(by) => {
                self.month = if by == 0 { 0 } else { self.month + by };
                if by == 0 {
                    self.day = None;
                }
                self.read_calendar();
                return self.fit_popup();
            }
            Action::Day(d) => {
                self.day = Some(d);
                let today = self.model.calendar.today;
                self.month = (d.year - today.year) * 12 + d.month as i32 - today.month as i32;
                self.read_calendar();
                return self.fit_popup();
            }
            Action::PlayerVolume(v) => {
                let v = v.clamp(0.0, 1.0);
                if let (Some(voice), Some(p)) = (&self.voice, &mut self.model.playing) {
                    voice.set(v);
                    p.volume = Some(v);
                }
                self.redraw_desk();
                self.redraw_popup();
                return Ok(());
            }
            Action::PadShake(i) => {
                self.model.bar.pads.get(i).inspect(|p| pads::shake(p));
                return Ok(());
            }
            Action::Notice(op) => return self.notice(op),
            Action::PhoneOpen(i, photos) => {
                if let Some(p) = self.model.bar.phones.get(i) {
                    apps::open_aside(&format!("{}{}", phone::SCHEME, p.id), if photos { phone::PHOTOS } else { "" });
                }
                self.close_popup(false);
                return Ok(());
            }
            Action::PadOff(i) => {
                let done = self.model.bar.pads.get(i).is_some_and(pads::disconnect);
                self.pads_at = Some(Instant::now() + Duration::from_millis(1500));
                if !done {
                    // Windows has a button for it.
                    commands::system(SystemOp::BluetoothSettings);
                    self.close_popup(false);
                }
                return Ok(());
            }
            Action::Page(by) => {
                self.turn_page(by);
                return Ok(());
            }
            // From the launcher, which stays open: the icon shows up in the dock.
            Action::Pin(target, true) if self.panel() == Some(PanelKind::Launcher) => {
                if let Some(p) = apps::resolve(&target).filter(|p| !self.pins.iter().any(|o| o.key == p.key)) {
                    if let Some(n) = &p.name {
                        self.windows.set_name(&p.key, n.clone());
                    }
                    self.pins.push(p);
                    self.save_pins();
                }
                return Ok(());
            }
            Action::Favorite(target) => {
                self.turn_favorite(target);
                return Ok(());
            }
            Action::Widget(w) => {
                // From the menu of the card.
                self.close_popup(false);
                let mut items = self.cfg.widgets.items.clone();
                match items.iter().position(|x| *x == w) {
                    Some(i) => drop(items.remove(i)),
                    None => items.push(w),
                }
                let list: toml_edit::Array = Widget::ALL.iter().filter(|w| items.contains(w)).map(|w| w.key()).collect();
                self.edit(|src| config::edit(src, "widgets.items", Some(list.clone().into())));
                return Ok(());
            }
            Action::TuneWidget(w) => {
                // From the menu of the card.
                self.close_popup(false);
                self.open_settings()?;
                if let Some((s, v)) = &mut self.settings {
                    (v.tab, v.widget, s.dirty) = (Tab::Widgets, w, true);
                }
                self.feed();
                self.sample_at = Instant::now();
                return Ok(());
            }
            Action::Dress(key, v) => {
                if let Some(w) = self.tried() {
                    self.set(&format!("widgets.looks.{}.{key}", w.key()), v);
                }
                return Ok(());
            }
            Action::City(c) => {
                let mut cities = self.cfg.widgets.cities.clone();
                match cities.iter().position(|x| *x == c) {
                    Some(i) => drop(cities.remove(i)),
                    None => {
                        cities.truncate(3);
                        cities.push(c);
                    }
                }
                let list: toml_edit::Array = City::ALL.iter().filter(|c| cities.contains(c)).map(|c| c.key()).collect();
                self.edit(|src| config::edit(src, "widgets.cities", Some(list.clone().into())));
                return Ok(());
            }
            Action::Piece(m) => {
                let b = &mut self.cfg.bar;
                let lists = [&mut b.left, &mut b.center, &mut b.right];
                if lists.iter().any(|l| l.contains(&m)) {
                    lists.into_iter().for_each(|l| l.retain(|x| *x != m));
                } else {
                    // Back where it belongs among those that are still there.
                    let all = config::Bar::default();
                    let (list, usual) = if all.left.contains(&m) { (&mut b.left, all.left) } else { (&mut b.right, all.right) };
                    let rank = |x: &Module| usual.iter().position(|u| u == x);
                    let at = list.iter().position(|x| rank(x) > rank(&m)).unwrap_or(list.len());
                    list.insert(at, m);
                }
                self.save_bar();
                return Ok(());
            }
            Action::Set(path, v) => {
                self.close_popup(false);
                self.set(path, v);
                return Ok(());
            }
            Action::TrayShow(program, on) => {
                self.set(&format!("bar.apps.{program}"), Setting::Flag(on));
                return Ok(());
            }
            Action::GlassAt(spot) => {
                if let Some((s, v)) = &mut self.settings {
                    (v.tab, v.spot) = (Tab::Glass, spot);
                    s.dirty = true;
                }
                return Ok(());
            }
            Action::GlassKnob(k, v) => {
                let path = Glass::path(self.glass_spot(), k);
                self.set(&path, Setting::Number((v * 100.0).round() / 100.0));
                return Ok(());
            }
            Action::GlassTint(color) => {
                let path = Glass::path(self.glass_spot(), Knob::TintColor);
                self.set(&path, Setting::Text(color.into()));
                return Ok(());
            }
            Action::GlassLike(recipe) => {
                let spot = self.glass_spot();
                self.edit(|src| {
                    let mut numbers = recipe.into_iter().flatten();
                    Knob::ALL.iter().try_fold(src.to_owned(), |s, k| {
                        // The colour is another matter.
                        if *k == Knob::TintColor && recipe.is_some() {
                            return Ok(s);
                        }
                        let v = if *k == Knob::TintColor { None } else { numbers.next().map(|v| f64::from((v * 100.0).round()) / 100.0) };
                        config::edit(&s, &Glass::path(spot, *k), v.map(Into::into))
                    })
                });
                return Ok(());
            }
            Action::Firefox(on) => {
                let done = firefox::dress(on);
                if let Err(e) = &done {
                    crate::log(&format!("the theme of Firefox: {e}"));
                }
                (self.model.firefox, self.model.firefox_failed) = (firefox::present(), done.is_err());
                self.redraw_settings();
                return Ok(());
            }
            Action::Discord(what) => {
                self.model.discord_waits = match what {
                    Dress::Warn => Some(discord::Wait::Warned),
                    Dress::On | Dress::Off => discord::dress(what == Dress::On),
                };
                self.model.discord = discord::present();
                self.redraw_settings();
                if self.model.discord_waits == Some(discord::Wait::Vencord) {
                    return self.act(Action::Open(discord::PAGE.into()));
                }
                return Ok(());
            }
            Action::Steam(what) => {
                self.model.steam_waits = match what {
                    Dress::Warn => Some(steam::Wait::Warned),
                    Dress::On => steam::dress(self.shade()),
                    Dress::Off => steam::undress(),
                };
                self.model.steam = steam::present(self.shade());
                self.clear_others();
                self.redraw_settings();
                if self.model.steam_waits == Some(steam::Wait::Missing) {
                    return self.act(Action::Open(steam::PAGE.into()));
                }
                return Ok(());
            }
            Action::Tab(t) => {
                if t == Tab::Plugins {
                    (self.model.firefox, self.model.firefox_failed) = (firefox::present(), false);
                    (self.model.discord, self.model.discord_waits) = (discord::present(), None);
                    (self.model.steam, self.model.steam_waits) = (steam::present(self.shade()), None);
                }
                if let Some((s, v)) = &mut self.settings {
                    v.tab = t;
                    s.dirty = true;
                }
                self.feed();
                return Ok(());
            }
            Action::TaskPick(name) => {
                if let Some((s, v)) = &mut self.tasks {
                    (v.picked, v.armed, v.refused, s.dirty) = (Some(name), false, false, true);
                }
                return Ok(());
            }
            Action::TaskSort(by_memory) => {
                if let Some((_, v)) = &mut self.tasks {
                    (v.by_memory, v.first) = (by_memory, 0);
                }
                self.arrange_tasks();
                return Ok(());
            }
            Action::TaskEnd => {
                let Some((s, v)) = &mut self.tasks else { return Ok(()) };
                s.dirty = true;
                if !std::mem::replace(&mut v.armed, true) {
                    return Ok(());
                }
                v.armed = false;
                let Some(name) = v.picked.clone() else { return Ok(()) };
                if name.eq_ignore_ascii_case("oedess") {
                    // There is a proper way.
                    self.quit = true;
                } else {
                    v.refused = !stats::end(&name);
                    self.sample_at = Instant::now() + Duration::from_millis(200);
                }
                return Ok(());
            }
            Action::OwnHeat(on) => {
                // The panel stays: Windows only shows its question in front of the window in use. From anywhere else it waits
                // in the taskbar, which we hide.
                thermometer::ask(self.ctl.0 as isize, on);
                if on && !self.cfg.monitor.cpu_temperature {
                    self.act(Action::Set("monitor.cpu_temperature", Setting::Flag(true)))?;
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
        let refocus =
            matches!(a, Action::CopySum | Action::Keys(_) | Action::Window(_) | Action::Command(_) | Action::Layout(_) | Action::Files(_));
        let query = if matches!(a, Action::SearchFiles | Action::SearchWeb) { self.model.launcher.query.clone() } else { String::new() };
        self.close_popup(refocus);
        match a {
            Action::Activate(k) => self.activate(&k),
            Action::Launch(k) => self.launch(&k),
            Action::ShowInFolder(k) => match prism::id_of(&k) {
                Some(id) => {
                    if let Some(p) = prism::place(id) {
                        self.open_path(&p.to_string_lossy());
                    }
                }
                None => drop(std::process::Command::new("explorer.exe").arg(format!("/select,{k}")).spawn()),
            },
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
            // It may be running already.
            Action::Open(target) => {
                self.opened(&target);
                if prism::id_of(&target).is_none() {
                    apps::open(&target);
                } else {
                    match self.wins.iter().find(|w| w.key == target) {
                        Some(w) => apps::focus(w.hwnd),
                        None => self.launch(&target),
                    }
                }
            }
            Action::SearchFiles => {
                let encoded: String = query.trim().bytes().map(|b| format!("%{b:02X}")).collect();
                apps::open(&format!("search-ms:query={encoded}"));
            }
            Action::SearchWeb => {
                if let Some(page) = self.cfg.launcher.web.page(&query) {
                    apps::open(&page);
                }
            }
            Action::OpenFile(path) => self.open_path(&path),
            // The tool of Windows, as its own shortcut starts it.
            Action::Record => commands::press(&[VK_LWIN.0, VK_SHIFT.0, b'R' as u16]),
            Action::CopySum => {
                if let Some(v) = self.model.launcher.sum {
                    clipboard::set_text(self.ctl, &sum::plain(v, self.lang));
                }
            }
            Action::Command(c) => menus::run(c),
            Action::Layout(h) => look::set_layout(self.front, h),
            Action::Keys(k) => commands::press(k),
            Action::Window(WindowOp::OnTop) => return self.act(Action::OnTop(self.front)),
            Action::Window(op) => commands::window(op, self.front),
            Action::System(SystemOp::TaskManager) if self.cfg.apps.task_manager => self.open_tasks()?,
            Action::System(op) => {
                // No key tells us about this one.
                if op == SystemOp::Screenshot && self.may_live() && self.cfg.glass.screenshots {
                    self.photograph();
                }
                commands::system(op)
            }
            Action::TrayClick(key, right) => {
                self.tray_click = Some(Instant::now());
                let bar = self.screens.get(self.at).and_then(|s| s.bar.as_ref());
                let own = bar.and_then(|b| b.place_of(&Action::TrayClick(key, false)));
                // Behind the arrows: what opens hangs from them.
                let place = own.or_else(|| bar?.place_of(&Action::Panel(PanelKind::Tray)));
                if let Some(t) = &self.tray {
                    t.click(key, right, place, own.is_some());
                }
            }
            Action::OpenConfig => {
                let path: PathBuf = config_dir().join("config.toml");
                let _ = std::process::Command::new("notepad.exe").arg(path).spawn();
            }
            Action::Files(op) => self.file_op(op),
            Action::OpenSettings => self.open_settings()?,
            Action::LookForUpdate => self.look_for_update()?,
            Action::InstallUpdate => self.install_update(),
            Action::Sweep => self.sweep_snow(),
            Action::SnowSettings => {
                self.open_settings()?;
                self.act(Action::Tab(Tab::Snow))?;
            }
            Action::SettingsPage(t) => {
                self.open_settings()?;
                self.act(Action::Tab(t))?;
            }
            Action::ChooseWidgets => {
                self.open_settings()?;
                self.act(Action::Tab(Tab::Widgets))?;
            }
            Action::CloseSettings => {
                if let Some((s, v)) = &mut self.settings {
                    v.reveal.close();
                    s.dirty = true;
                }
            }
            Action::CloseTasks => {
                if let Some((s, v)) = &mut self.tasks {
                    v.reveal.close();
                    s.dirty = true;
                }
            }
            Action::TurnDisplay(device) => self.turn_display(&device),
            Action::TurnOthers => self.turn_others(),
            Action::OpenProbe => self.open_probe()?,
            Action::CloseProbe => {
                if let Some((s, v)) = &mut self.probe {
                    v.reveal.close();
                    s.dirty = true;
                }
            }
            Action::CopyProbe => self.copy_probe(),
            Action::OpenLog => {
                if let Some(p) = crate::log_file().filter(|p| p.is_file()) {
                    let _ = std::process::Command::new("notepad.exe").arg(p).spawn();
                }
            }
            Action::OnTop(h) => {
                commands::window(WindowOp::OnTop, h);
                // The window answers in its own time.
                self.refresh_at = Some(Instant::now() + Duration::from_millis(80));
            }
            Action::Quit => self.quit = true,
            _ => {}
        }
        Ok(())
    }
}
