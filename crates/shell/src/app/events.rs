//! What the system and the user send us.

use super::*;

impl App {
    pub(super) fn surface(&mut self, h: isize) -> Option<&mut Surface> {
        // Popups on their way out no longer listen.
        self.screens
            .iter_mut()
            .flat_map(Screen::fixtures)
            .chain(self.settings.iter_mut().map(|s| &mut s.0))
            .chain(self.tasks.iter_mut().map(|t| &mut t.0))
            .chain(self.probe.iter_mut().map(|t| &mut t.0))
            .chain(self.popup.iter_mut().map(|p| &mut p.surface))
            .chain(self.bubbles.iter_mut().map(|b| &mut b.surface))
            .find(|s| s.hwnd.0 as isize == h)
    }

    /// One of our windows, as opposed to what hangs from the edges.
    fn window(&mut self, h: isize) -> Option<&mut Surface> {
        let all = self
            .settings
            .iter_mut()
            .map(|s| &mut s.0)
            .chain(self.tasks.iter_mut().map(|t| &mut t.0))
            .chain(self.probe.iter_mut().map(|t| &mut t.0));
        all.into_iter().find(|s| s.hwnd.0 as isize == h)
    }

    /// The screen whose dock this is.
    pub(super) fn dock_of(&mut self, h: isize) -> Option<&mut Screen> {
        self.screens.iter_mut().find(|s| s.dock.as_ref().is_some_and(|s| s.hwnd.0 as isize == h))
    }

    pub(super) fn ask(&mut self, a: Ask) {
        if let Some(h) = &self.helper {
            h.ask(a);
        }
        self.redraw_popup();
    }

    /// Where a popup is, for another to open in its place.
    pub(super) fn same_place(&self, p: &Popup) -> Anchor {
        let (s, pos) = (&self.screens[p.screen], p.surface.pos);
        let k = s.at.scale;
        Anchor::Same((pos.0 - s.at.rect.left) as f32 / k + MARGIN, (pos.1 - s.at.rect.top) as f32 / k + MARGIN)
    }

    pub(super) fn event(&mut self, e: Event) -> Result<()> {
        if self.snow_event(&e)? {
            return Ok(());
        }
        match e {
            Event::Move(h, x, y) => self.pointer_moved(h, x, y)?,
            Event::Leave(h) => {
                self.pass(h, None);
                if let Some(s) = self.surface(h) {
                    s.input.pointer = None;
                    s.dirty = true;
                }
                if let Some(i) = self.screens.iter().position(|s| s.holds(h)) {
                    self.leave(i);
                }
            }
            Event::Down(h, right) => self.pointer_down(h, right),
            Event::Up(h, right) => self.pointer_up(h, right)?,
            Event::Wheel(h, d) if self.popup.as_ref().is_some_and(|p| p.surface.hwnd.0 as isize == h) && self.leafs() => {
                // A touchpad sends dozens of small steps where a wheel sends one.
                self.wheel += d;
                if self.wheel.abs() >= 1.0 {
                    let by = -self.wheel.signum() as i32;
                    self.wheel = 0.0;
                    self.act(if self.panel() == Some(PanelKind::Launcher) { Action::Page(by) } else { Action::Month(by) })?;
                }
            }
            Event::Wheel(h, d) if self.settings.as_ref().is_some_and(|(s, _)| s.hwnd.0 as isize == h) => {
                if let Some((s, v)) = &mut self.settings {
                    s.dirty |= v.wheel(d);
                }
            }
            Event::Wheel(h, d) if self.tasks.as_ref().is_some_and(|(s, _)| s.hwnd.0 as isize == h) => {
                self.wheel += d * 3.0;
                let by = self.wheel.trunc();
                self.wheel -= by;
                if let Some((_, v)) = &mut self.tasks {
                    v.scroll(-by as i32, self.model.tasks.len());
                }
                self.arrange_tasks();
            }
            Event::Wheel(h, d) => {
                let over = self.surface(h).and_then(|s| {
                    let (x, y) = s.input.pointer?;
                    s.nodes.iter().find(|n| n.rect.contains(x, y)).map(|n| n.action.clone())
                });
                let at = self.surface(h).and_then(|s| s.input.pointer);
                let card = at.is_some_and(|at| self.menu_at(h, at) == MenuKind::Card(Widget::Media));
                if (card || over == Some(Some(Action::Panel(PanelKind::Media))) || self.panel() == Some(PanelKind::Media))
                    && let Some(v) = self.model.playing.as_ref().and_then(|p| p.volume)
                {
                    return self.act(Action::PlayerVolume(v + d * 0.04));
                }
                let volume = Some(Some(Action::Panel(PanelKind::Volume)));
                if (over == volume || self.panel() == Some(PanelKind::Volume))
                    && let Some(s) = self.model.bar.sound
                {
                    self.act(Action::Volume(s.level + d * 0.02))?;
                }
            }
            Event::Key(h, vk) => self.key(h, vk)?,
            Event::Char(h, c) => self.typed(h, c),
            Event::Blur(h) => {
                if self.popup.as_ref().is_some_and(|p| p.surface.hwnd.0 as isize == h) {
                    self.close_popup(false);
                } else if self.is_desk(h) {
                    self.name_done(true);
                } else if let Some(s) = self.surface(h) {
                    (s.input.focus, s.input.keyboard) = (None, false);
                    s.dirty = true;
                    if let Some(i) = self.screens.iter().position(|s| s.holds(h)) {
                        self.leave(i);
                    }
                }
            }
            Event::Access(h, r) => self.assist(h, r)?,
            Event::Files(h, at, files) if self.is_desk(h) => self.files_landed(h, at, files),
            Event::Files(h, at, files) => self.drop_files(h, at, files),
            // Also sent when one of our windows moves to a monitor with another scale: nothing to do then.
            Event::Dpi => {
                if self.screens.iter().map(|s| s.at).ne(places()) {
                    push(Event::Message(WM_DISPLAYCHANGE, 0, 0));
                }
            }
            Event::Message(m, wp, lp) => self.message(m, wp, lp)?,
            Event::Placed(h, _) => self.pane_placed(h),
            // Only ordinary windows send these, and we have none here.
            Event::Focus(_) | Event::AltChar(..) | Event::Close(_) => {}
        }
        Ok(())
    }

    /// The maximised window that hangs from this bar, when their title bars are ours.
    fn hanging(&self, h: isize) -> Option<isize> {
        let i = self.screens.iter().position(|s| s.bar.as_ref().is_some_and(|b| b.hwnd.0 as isize == h))?;
        let under = |w: isize| {
            let w = HWND(w as _);
            let up = unsafe { IsZoomed(w).as_bool() && !IsIconic(w).as_bool() };
            up && home(&self.screens, &visible_rect(w)) == i
        };
        let known = |w: &isize| self.wins.iter().any(|o| o.hwnd == *w);
        let front = Some(self.front).filter(|w| known(w) && under(*w));
        let found = front.or_else(|| self.wins.iter().map(|w| w.hwnd).find(|w| under(*w)));
        found.filter(|_| self.cfg.bar.merge_titles && !self.screens[i].fullscreen)
    }

    fn haul(&mut self) {
        let Gesture::Haul { window, from, held, moved } = &mut self.gesture else { return };
        let (h, mut p) = (HWND(*window as _), POINT::default());
        let _ = unsafe { GetCursorPos(&mut p) };
        match held {
            // Down, not along: the bar is thin, and a hand slips.
            None if p.y - from.y > 10 => {
                *held = caption::lift(h, p);
                if held.is_none() {
                    self.gesture = Gesture::None;
                }
            }
            // The mouse speaks up to a thousand times a second, and a game has better to do than to move that often.
            Some(at) if moved.elapsed() > Duration::from_millis(7) => {
                *moved = Instant::now();
                caption::carry(h, p.x - at.0, p.y - at.1);
            }
            _ => {}
        }
    }

    /// Let go: against the top it fills the screen again, against a side it takes half of it.
    fn hauled(&mut self, window: isize, at: (i32, i32)) {
        let mut p = POINT::default();
        let _ = unsafe { GetCursorPos(&mut p) };
        caption::carry(HWND(window as _), p.x - at.0, p.y - at.1);
        let s = &self.screens[home(&self.screens, &RECT { left: p.x, top: p.y, right: p.x, bottom: p.y })];
        let r = s.at.rect;
        if p.y < r.top + s.px(s.bar_height(&self.theme)) {
            caption::fill(HWND(window as _));
        } else if p.x <= r.left + 1 {
            commands::window(WindowOp::Tile(oedess_core::tiling::Tile::Left), window);
        } else if p.x >= r.right - 2 {
            commands::window(WindowOp::Tile(oedess_core::tiling::Tile::Right), window);
        }
        self.refresh_at = Some(Instant::now() + Duration::from_millis(80));
    }

    pub(super) fn pointer_moved(&mut self, h: isize, x: i32, y: i32) -> Result<()> {
        if let Gesture::Haul { .. } = self.gesture {
            self.haul();
            return Ok(());
        }
        if let Gesture::Move { from, origin } = self.gesture {
            let mut p = POINT::default();
            let _ = unsafe { GetCursorPos(&mut p) };
            let windows = self
                .settings
                .iter_mut()
                .map(|s| &mut s.0)
                .chain(self.tasks.iter_mut().map(|t| &mut t.0))
                .chain(self.probe.iter_mut().map(|t| &mut t.0));
            if let Some(s) = windows.into_iter().find(|s| s.hwnd.0 as isize == h) {
                let (w, hh) = s.px;
                // Repainted at every step: the glass bends what it passes over.
                s.place([origin.0 + p.x - from.x, origin.1 + p.y - from.y, w as i32, hh as i32])?;
                let k = self.screens[home(&self.screens, &s.screen_rect())].at.scale;
                if k != s.scale {
                    // Another monitor, another density: resize around the pointer.
                    let by = k / s.scale;
                    let near = |at: i32, pos: i32| at - ((at - pos) as f32 * by) as i32;
                    let origin = (near(p.x, s.pos.0), near(p.y, s.pos.1));
                    s.scale = k;
                    s.place([origin.0, origin.1, (w as f32 * by).round() as i32, (hh as f32 * by).round() as i32])?;
                    self.gesture = Gesture::Move { from: p, origin };
                }
            }
            self.covered();
            return Ok(());
        }
        let Some(s) = self.surface(h) else { return Ok(()) };
        let at = (x as f32 / s.scale, y as f32 / s.scale);
        let was = s.input.pointer.replace(at);
        let entered = was.is_none();
        // Windows also reports a pointer that has not moved, each time that something moves anywhere on the screen.
        s.dirty |= was != Some(at) || s.input.keyboard;
        s.input.keyboard = false;
        let hovered = s.nodes.iter().find(|n| n.rect.contains(at.0, at.1)).and_then(|n| n.action.clone());
        self.pass(h, Some(at));

        let gesture = match self.gesture {
            Gesture::Click { surface, right: false, at, id } if surface == h => Some((at, id)),
            _ => None,
        };
        let raise = entered && self.popup.is_none() && !self.yields();
        if let Some(s) = self.screens.iter_mut().find(|s| s.holds(h)) {
            if raise {
                s.to_front();
            }
            s.hide_at = None;
        }
        // Between two monitors the pointer crosses the edge all the time: only staying there calls the dock.
        let through = self.screens.iter().position(|s| s.dock.as_ref().is_some_and(|d| d.hwnd.0 as isize == h)).is_some_and(|i| {
            let all: Vec<RECT> = self.screens.iter().map(|s| s.at.rect).collect();
            let pos = self.screens[i].dock.as_ref().map_or((0, 0), |d| d.pos);
            leads_on(&all, i, self.theme.dock_edge, (pos.0 + x, pos.1 + y))
        });
        if let Some(Screen { dock: Some(s), dock_view: v, call_at, .. }) = self.dock_of(h) {
            if through && v.shown.target == 0.0 {
                call_at.get_or_insert(Instant::now() + Duration::from_millis(150));
                return Ok(());
            }
            v.shown.target = 1.0;
            if let Some((from, id)) = gesture {
                let x = v.along(s.size(), at);
                let up = v.away(s.size(), at);
                if let Some(d) = &mut v.drag {
                    (d.x, d.up) = (x, up);
                } else if (at.0 - from.0).hypot(at.1 - from.1) > 6.0
                    && let Some(Node { action: Some(Action::Activate(key)), rect, .. }) = s.nodes.iter().find(|n| n.id == id)
                {
                    let grab = v.along(s.size(), rect.center()) - v.along(s.size(), from);
                    let pinned = v.is_pinned(key);
                    v.drag = Some(Drag { key: key.clone(), x, up, grab, pinned, away: false });
                }
                return Ok(());
            }
        }
        if let Gesture::Fetch { surface, .. } = self.gesture {
            if surface == h {
                self.fetch(at);
            }
            return Ok(());
        }
        if self.panel() == Some(PanelKind::Launcher)
            && let Some((_, id)) = gesture.filter(|(from, _)| (at.0 - from.0).hypot(at.1 - from.1) > 8.0)
            && let Some(p) = self.popup.as_ref().filter(|p| p.surface.hwnd.0 as isize == h)
            && let Some(Action::Pin(target, _)) = p.surface.nodes.iter().find(|n| n.id == id).and_then(|n| n.alt.clone())
            && self.start_fetch(h, target)
        {
            self.fetch(at);
            return Ok(());
        }
        if let Gesture::Tile { surface } = self.gesture {
            if surface == h {
                self.carry_tile(h, at);
            }
            return Ok(());
        }
        if self.model.arranging
            && let Some((_, id)) = gesture.filter(|(from, _)| (at.0 - from.0).hypot(at.1 - from.1) > 7.0)
            && let Some(p) = self.popup.as_mut().filter(|p| p.surface.hwnd.0 as isize == h)
            && let Some(Action::Tiles(TileOp::Take(t))) = p.surface.nodes.iter().find(|n| n.id == id).and_then(|n| n.action.clone())
        {
            p.surface.input.pressed = None;
            self.gesture = Gesture::Tile { surface: h };
            self.model.held = Some(t);
            self.carry_tile(h, at);
            return Ok(());
        }
        if self.panel() == Some(PanelKind::Tray)
            && let Some((_, id)) = gesture.filter(|(from, _)| (at.0 - from.0).hypot(at.1 - from.1) > 7.0)
            && let Some(p) = self.popup.as_ref().filter(|p| p.surface.hwnd.0 as isize == h)
            && let Some(Action::TrayClick(key, _)) = p.surface.nodes.iter().find(|n| n.id == id).and_then(|n| n.action.clone())
            && let Some(t) = self.model.bar.tray.iter().find(|t| t.key == key)
        {
            self.gesture = Gesture::Pull { surface: h, program: t.program.clone() };
            self.model.pulled = Some(Pulled { key, at });
            return Ok(());
        }
        if let (Gesture::Pull { surface, .. }, Some(p)) = (&self.gesture, &mut self.model.pulled)
            && *surface == h
        {
            p.at = at;
            return Ok(());
        }
        if let Some((from, id)) = gesture.filter(|(from, _)| (at.0 - from.0).abs() > 7.0)
            && let Some(what) = self.movable(h, id)
        {
            self.close_popup(false);
            self.gesture = Gesture::Arrange { surface: h, what };
            let _ = from;
        }
        // By the name of the application, or anything else there that does not move by itself.
        if let Some((_, id)) = gesture.filter(|(from, _)| at.1 - from.1 > 10.0 && at.1 - from.1 > (at.0 - from.0).abs())
            && let Some(window) = self.hanging(h).filter(|_| self.movable(h, id).is_none())
        {
            self.close_popup(false);
            if let Some(s) = self.surface(h) {
                s.input.pressed = None;
            }
            let mut p = POINT::default();
            let _ = unsafe { GetCursorPos(&mut p) };
            self.gesture = Gesture::Haul { window, from: POINT { y: p.y - 11, ..p }, held: None, moved: Instant::now() };
            self.haul();
            return Ok(());
        }
        if self.is_desk(h) {
            if let Some((from, _)) = gesture.filter(|(from, _)| (at.0 - from.0).hypot(at.1 - from.1) > 6.0) {
                self.start_drag(h, from, at);
            }
            if let Gesture::Carry { surface, .. } | Gesture::Band { surface, .. } = &self.gesture
                && *surface == h
            {
                self.drag_desk(h, at);
                return Ok(());
            }
        }
        if let Gesture::Arrange { surface, what } = &self.gesture
            && *surface == h
        {
            let what = what.clone();
            self.arrange(h, &what, at.0);
            return Ok(());
        }
        match self.gesture {
            Gesture::Slide { surface, id } if surface == h => self.slide(h, id, at.0)?,
            // With one menu open, sliding along the bar opens its neighbours.
            Gesture::None if matches!(&self.popup, Some(Popup { source: Action::Menu(_), .. })) => {
                // Passing over a title that is a command must not run it.
                let runs = matches!(hovered, Some(Action::Menu(MenuKind::App(i))) if !matches!(menus::top(self.front, i), Some(Action::AppMenu(_))));
                if let Some(a @ Action::Menu(_)) = hovered
                    && !runs
                    && self.popup.as_ref().is_some_and(|p| p.source != a)
                {
                    self.at = self.screen_of(h).unwrap_or(self.at);
                    self.act(a)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn pointer_down(&mut self, h: isize, right: bool) {
        let popup = self.popup.as_ref().is_some_and(|p| p.surface.hwnd.0 as isize == h);
        let desk = self.is_desk(h);
        if desk {
            self.close_popup(false);
        }
        let Some(s) = self.surface(h) else { return };
        let Some(at) = s.input.pointer else { return };
        s.dirty = true;
        let hit = s.nodes.iter().find(|n| (n.action.is_some() || n.range.is_some()) && n.rect.contains(at.0, at.1)).cloned();
        let size = s.size();
        let origin = s.pos;
        // Writing ends with a click anywhere else.
        if !matches!(&hit, Some(n) if n.role == Role::Field) {
            self.keep_edit();
            self.name_done(true);
        }
        if desk && !matches!(&hit, Some(n) if n.role == Role::Field) {
            let file = hit.as_ref().and_then(|n| if let Some(Action::DeskPick(p)) = &n.action { Some(p.as_str()) } else { None });
            self.press_desk(h, file);
        }
        let Some(s) = self.surface(h) else { return };
        match hit {
            Some(n) => {
                s.input.pressed = Some(n.id);
                s.input.focus = Some(n.id);
                if n.range.is_some() && !right {
                    self.gesture = Gesture::Slide { surface: h, id: n.id };
                    let _ = self.slide(h, n.id, at.0);
                } else {
                    self.gesture = Gesture::Click { surface: h, id: n.id, right, at };
                }
            }
            None if desk => {
                if !right {
                    self.gesture = Gesture::Click { surface: h, id: 0, right, at };
                }
            }
            None if popup => {
                // The transparent margin around a menu looks like the desktop: treat it as such. Next to the buttons of a whole
                // screen there is nothing to miss.
                let whole = self.popup.as_ref().is_some_and(|p| matches!(p.content, Content::Power));
                if whole || !Rect::new(0.0, 0.0, size.0, size.1).inset(MARGIN).contains(at.0, at.1) {
                    self.close_popup(true);
                }
            }
            None if self.window(h).is_some() => {
                if at.1 < MARGIN + settings::GRIP {
                    let mut from = POINT::default();
                    let _ = unsafe { GetCursorPos(&mut from) };
                    self.gesture = Gesture::Move { from, origin };
                }
            }
            None => {
                self.close_popup(false);
                if let Some(window) = self.hanging(h).filter(|_| !right) {
                    let mut from = POINT::default();
                    let _ = unsafe { GetCursorPos(&mut from) };
                    self.gesture = Gesture::Haul { window, from, held: None, moved: Instant::now() };
                }
            }
        }
    }

    pub(super) fn pointer_up(&mut self, h: isize, right: bool) -> Result<()> {
        let gesture = std::mem::replace(&mut self.gesture, Gesture::None);
        let Some(s) = self.surface(h) else { return Ok(()) };
        s.input.pressed = None;
        s.dirty = true;
        let at = s.input.pointer.unwrap_or_default();
        if matches!(gesture, Gesture::Fetch { .. }) {
            self.gesture = gesture;
            self.end_fetch(true);
            return Ok(());
        }
        if let Gesture::Tile { .. } = gesture {
            self.model.held = None;
            self.save_tiles();
            return Ok(());
        }
        if let Gesture::Pull { program, .. } = gesture {
            self.model.pulled = None;
            let mut p = POINT::default();
            let _ = unsafe { GetCursorPos(&mut p) };
            let on_bar = self.screens.iter().filter(|s| s.bar.is_some()).any(|s| {
                let (r, thick) = (s.at.rect, s.px(s.bar_height(&self.theme)));
                (r.left..r.right).contains(&p.x) && (r.top..r.top + thick).contains(&p.y)
            });
            if on_bar {
                self.act(Action::TrayShow(program, true))?;
            }
            return Ok(());
        }
        if let Gesture::Haul { window, held, .. } = gesture {
            if let Some(at) = held {
                self.hauled(window, at);
            }
            return Ok(());
        }
        if let Gesture::Carry { .. } = gesture {
            self.drop_carried();
            return Ok(());
        }
        if let Gesture::Band { .. } = gesture {
            // It goes by itself: see `DeskView::advance`.
            self.redraw_desk();
            return Ok(());
        }
        if let Gesture::Arrange { what, .. } = gesture {
            let arrows = s.nodes.iter().any(|n| n.action == Some(Action::Panel(PanelKind::Tray)) && n.rect.contains(at.0, at.1));
            self.save_bar();
            if let (true, Moved::Program(p)) = (arrows, what) {
                self.act(Action::TrayShow(p, false))?;
            }
            return Ok(());
        }
        if let Some(Screen { dock: Some(s), dock_view: v, .. }) = self.dock_of(h)
            && let Some(landing) = v.landing()
            && let Some(d) = v.drag.take()
        {
            let pulled = v.pulled(s.size(), at);
            self.drop_icon(&d.key, landing, pulled);
            return Ok(());
        }
        let desk = self.is_desk(h);
        let Some(s) = self.surface(h) else { return Ok(()) };
        if let Gesture::Click { surface, id, right: r, .. } = gesture
            && (surface, r) == (h, right)
            && let Some(n) = s.nodes.iter().find(|n| n.id == id && n.rect.contains(at.0, at.1)).cloned()
            && (!right || n.alt.is_some() || !desk)
        {
            self.trigger(h, &n, right)?;
        } else if right
            && matches!(gesture, Gesture::None | Gesture::Click { right: true, .. })
            // The buttons of a card belong to it, and so does its menu.
            && (desk || !s.nodes.iter().any(|n| n.action.is_some() && n.rect.contains(at.0, at.1)))
            && let Some(i) = self.screens.iter().position(|s| s.holds(h) || s.widgets.as_ref().is_some_and(|w| w.hwnd.0 as isize == h))
        {
            self.at = i;
            self.menu_place = Some(at);
            self.act(Action::Menu(self.menu_at(h, at)))?;
        }
        Ok(())
    }

    /// Clicks a control, whether with the mouse, the keyboard or a screen reader.
    pub(super) fn trigger(&mut self, h: isize, n: &Node, alternate: bool) -> Result<()> {
        let Some(a) = (if alternate { n.alt.clone() } else { n.action.clone() }) else { return Ok(()) };
        self.at = self.screen_of(h).unwrap_or(self.at);
        // Entries that destroy something ask twice.
        if let Some(p) = self.popup.as_mut().filter(|p| p.surface.hwnd.0 as isize == h)
            && let Content::Menu { entries, armed } = &mut p.content
        {
            let i = entries.iter().position(|e| e.action.as_ref() == Some(&a));
            if i.is_some_and(|i| entries[i].confirm) && *armed != i {
                *armed = i;
                p.surface.dirty = true;
                return Ok(());
            }
        }
        self.act(a)
    }

    pub(super) fn drop_icon(&mut self, key: &str, Landing { order, pinned }: Landing, pulled: bool) {
        let was = self.pins.iter().any(|p| p.key == key);
        if pulled {
            // Pulled out of the dock.
            self.pins.retain(|p| p.key != key);
        } else {
            if pinned && !was && !apps::is_host(key) {
                self.pins.extend(apps::resolve(key));
            }
            if !pinned && was {
                self.pins.retain(|p| p.key != key);
                self.extras.push(key.to_owned());
            }
            self.pins.sort_by_key(|p| order.iter().position(|k| *k == p.key));
            self.extras.sort_by_key(|e| order.iter().position(|k| k == e));
        }
        self.save_pins();
        // Put back where it was, nothing has changed, but the icon is still in the air.
        self.sync_dock();
    }

    /// A program of the launcher is taken in hand: the dock below makes room for it at once. Returns whether there is one.
    fn start_fetch(&mut self, surface: isize, target: String) -> bool {
        let Some(screen) = self.popup.as_ref().map(|p| p.screen).filter(|i| self.screens[*i].dock.is_some()) else { return false };
        let Some(pin) = apps::resolve(&target) else { return false };
        let key = pin.key.clone();
        let new = !self.pins.iter().any(|p| p.key == key);
        if new {
            if let Some(n) = &pin.name {
                self.windows.set_name(&key, n.clone());
            }
            self.pins.push(pin);
            self.refresh();
        }
        self.screens[screen].dock_view.drag = Some(Drag { key: key.clone(), x: 0.0, up: f32::MAX, grab: 0.0, pinned: false, away: true });
        self.gesture = Gesture::Fetch { surface, screen, target, key, new };
        true
    }

    /// It follows the pointer, on the launcher and then on the dock.
    fn fetch(&mut self, at: (f32, f32)) {
        let Gesture::Fetch { screen, target, .. } = &self.gesture else { return };
        let mut p = POINT::default();
        let _ = unsafe { GetCursorPos(&mut p) };
        let mut held = Some((target.clone(), at));
        if let Some(Screen { dock: Some(s), dock_view: v, .. }) = self.screens.get_mut(*screen) {
            let on = ((p.x - s.pos.0) as f32 / s.scale, (p.y - s.pos.1) as f32 / s.scale);
            let (x, up, away) = (v.along(s.size(), on), v.away(s.size(), on), v.pulled(s.size(), on));
            if let Some(d) = &mut v.drag {
                (d.x, d.up, d.away) = (x, up, away);
            }
            if !away {
                v.shown.target = 1.0;
                held = None;
            }
            s.dirty = true;
        }
        self.model.launcher.held = held;
        self.redraw_popup();
    }

    /// Let go of, or lost with the launcher. Anywhere else than on the dock, nothing has happened.
    pub(super) fn end_fetch(&mut self, dropped: bool) {
        let Gesture::Fetch { screen, key, new, .. } = std::mem::replace(&mut self.gesture, Gesture::None) else { return };
        self.model.launcher.held = None;
        self.redraw_popup();
        let Some(v) = self.screens.get_mut(screen).map(|s| &mut s.dock_view) else { return };
        let landing = v.landing();
        let on = dropped && v.drag.take().is_some_and(|d| !d.away);
        v.drag = None;
        if let Some(landing) = landing.filter(|_| on) {
            return self.drop_icon(&key, landing, false);
        }
        if new {
            self.pins.retain(|p| p.key != key);
        }
        self.refresh();
        self.sync_dock();
    }

    /// Files dropped on the dock stay in it.
    fn drop_files(&mut self, h: isize, (x, y): (i32, i32), files: Vec<String>) {
        let Some(Screen { dock: Some(s), dock_view: v, .. }) = self.dock_of(h) else { return };
        let at = (x as f32 / s.scale, y as f32 / s.scale);
        if s.nodes.iter().any(|n| n.action == Some(Action::OpenTrash) && n.rect.contains(at.0, at.1)) {
            return files::work(Work::Trash, files, None);
        }
        let mut at = v.rank(v.along(s.size(), at));
        for p in files.iter().filter_map(|f| apps::resolve(f)) {
            if self.pins.iter().any(|o| o.key == p.key) {
                continue;
            }
            if let Some(n) = &p.name {
                self.windows.set_name(&p.key, n.clone());
            }
            at = at.min(self.pins.len());
            self.pins.insert(at, p);
            at += 1;
        }
        self.save_pins();
    }

    /// What of the bar follows the pointer when this control is dragged.
    fn movable(&self, h: isize, id: Id) -> Option<Moved> {
        let bar = self.screens.iter().find_map(|s| s.bar.as_ref().filter(|b| b.hwnd.0 as isize == h))?;
        if let Some(Action::TrayClick(key, _)) = bar.nodes.iter().find(|n| n.id == id)?.action {
            return self.model.bar.tray.iter().find(|t| t.key == key).map(|t| Moved::Program(t.program.clone()));
        }
        let b = &self.cfg.bar;
        b.right.iter().chain(&b.center).find(|m| crate::views::bar::module_id(**m) == id).map(|m| Moved::Piece(*m))
    }

    /// Whatever is dragged takes the place of its neighbour as soon as the pointer is halfway through it.
    fn arrange(&mut self, h: isize, what: &Moved, x: f32) {
        let Some(bar) = self.screens.iter().find_map(|s| s.bar.as_ref().filter(|b| b.hwnd.0 as isize == h)) else { return };
        let program = |a: &Option<Action>| match a {
            Some(Action::TrayClick(key, _)) => self.model.bar.tray.iter().find(|t| t.key == *key).map(|t| t.program.clone()),
            _ => None,
        };
        // Everything the pointer can be over, from left to right, as one rectangle each.
        let mut spots: Vec<(Moved, Rect)> = Vec::new();
        for n in &bar.nodes {
            let m = match (what, program(&n.action)) {
                (Moved::Program(_), Some(p)) => Moved::Program(p),
                (Moved::Piece(_), Some(_)) => Moved::Piece(Module::Tray),
                (Moved::Piece(_), None) => match Module::ALL.iter().find(|m| crate::views::bar::module_id(**m) == n.id) {
                    Some(m) => Moved::Piece(*m),
                    None => continue,
                },
                _ => continue,
            };
            match spots.iter_mut().find(|s| s.0 == m) {
                Some(s) => s.1 = s.1.union(&n.rect),
                None => spots.push((m, n.rect)),
            }
        }
        let Some((other, r)) = spots.into_iter().find(|(m, r)| m != what && (r.x..r.right()).contains(&x)) else { return };
        let past = x > r.center().0;
        fn step<T: PartialEq>(list: &mut Vec<T>, what: &T, other: &T, past: bool) -> bool {
            let place = |v: &T| list.iter().position(|x| x == v);
            let (Some(from), Some(to)) = (place(what), place(other)) else { return false };
            if (to > from) != past {
                return false;
            }
            let v = list.remove(from);
            list.insert(to, v);
            true
        }
        let moved = match (what, &other) {
            (Moved::Piece(a), Moved::Piece(b)) => step(&mut self.cfg.bar.right, a, b, past) || step(&mut self.cfg.bar.center, a, b, past),
            (Moved::Program(a), Moved::Program(b)) => {
                let mut order: Vec<String> = Vec::new();
                for t in &self.model.bar.tray {
                    if !order.contains(&t.program) {
                        order.push(t.program.clone());
                    }
                }
                let moved = step(&mut order, a, b, past);
                if moved {
                    self.model.bar.tray.sort_by_key(|t| order.iter().position(|p| *p == t.program));
                    self.cfg.bar.order = order;
                }
                moved
            }
            _ => false,
        };
        if moved {
            self.redraw_bar();
        }
    }

    pub(super) fn slide(&mut self, h: isize, id: Id, x: f32) -> Result<()> {
        let Some(n) = self.surface(h).and_then(|s| s.nodes.iter().find(|n| n.id == id)) else { return Ok(()) };
        let Some((r, on)) = n.range else { return Ok(()) };
        // The node is 4 px larger than the track on each side, and the knob has a radius.
        let (left, width) = (n.rect.x + 13.0, n.rect.w - 26.0);
        self.act(on(r.min + ((x - left) / width).clamp(0.0, 1.0) * (r.max - r.min)))
    }

    pub(super) fn key(&mut self, h: isize, vk: u16) -> Result<()> {
        if self.popup.as_ref().is_some_and(|p| p.surface.hwnd.0 as isize == h) && self.launcher_key(VIRTUAL_KEY(vk))? {
            return Ok(());
        }
        if self.field_key(h, VIRTUAL_KEY(vk)) || self.desk_key(h, VIRTUAL_KEY(vk)) {
            return Ok(());
        }
        let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        let media = self.panel() == Some(PanelKind::Media) && self.popup.as_ref().is_some_and(|p| p.surface.hwnd.0 as isize == h);
        let Some(s) = self.surface(h) else { return Ok(()) };
        // As in any player, unless the keyboard has gone to a button.
        if media && VIRTUAL_KEY(vk) == VK_SPACE && !(s.input.keyboard && s.input.focus.is_some()) {
            return self.act(Action::Media(MediaOp::Toggle));
        }
        let usable: Vec<Node> = s.nodes.iter().filter(|n| n.action.is_some() || n.range.is_some()).cloned().collect();
        let at = s.input.focus.and_then(|f| usable.iter().position(|n| n.id == f));
        let mut go = |step: isize| {
            if !usable.is_empty() {
                let n = usable.len() as isize;
                let i = at.map_or(if step > 0 { 0 } else { n - 1 }, |i| (i as isize + step).rem_euclid(n));
                s.input.focus = Some(usable[i as usize].id);
            }
            s.input.keyboard = true;
            s.dirty = true;
        };
        match VIRTUAL_KEY(vk) {
            VK_TAB => go(if shift { -1 } else { 1 }),
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN => {
                let step = if matches!(VIRTUAL_KEY(vk), VK_RIGHT | VK_DOWN) { 1 } else { -1 };
                match at.and_then(|i| usable[i].range) {
                    Some((r, on)) if matches!(VIRTUAL_KEY(vk), VK_LEFT | VK_RIGHT) => {
                        s.input.keyboard = true;
                        let v = (r.value + step as f32 * (r.max - r.min) * 0.05).clamp(r.min, r.max);
                        self.act(on(v))?;
                    }
                    _ => go(step),
                }
            }
            VK_RETURN | VK_SPACE => {
                if let Some(i) = at {
                    self.trigger(h, &usable[i], false)?;
                    self.focus_first();
                }
            }
            VK_APPS | VK_F10 => {
                if let Some(i) = at {
                    self.trigger(h, &usable[i], true)?;
                    self.focus_first();
                }
            }
            VK_ESCAPE => {
                if self.popup.is_some() {
                    self.close_popup(true);
                } else if self.settings.as_ref().is_some_and(|(s, _)| s.hwnd.0 as isize == h) {
                    self.act(Action::CloseSettings)?;
                } else if self.tasks.as_ref().is_some_and(|(s, _)| s.hwnd.0 as isize == h) {
                    self.act(Action::CloseTasks)?;
                } else if self.probe.as_ref().is_some_and(|(s, _)| s.hwnd.0 as isize == h) {
                    self.act(Action::CloseProbe)?;
                } else {
                    apps::focus(self.front);
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// A menu opened from the keyboard starts with its first entry selected.
    pub(super) fn focus_first(&mut self) {
        if let Some(p) = self.popup.as_mut().filter(|p| !matches!(p.content, Content::Panel(PanelKind::Launcher))) {
            p.surface.input.keyboard = true;
            let first = p.surface.nodes.iter().find(|n| n.action.is_some() || n.range.is_some()).map(|n| n.id);
            p.surface.input.focus = if matches!(p.content, Content::Power) { Some(view_power::sure()) } else { first };
            p.surface.dirty = true;
        }
    }

    pub(super) fn assist(&mut self, h: isize, r: Request) -> Result<()> {
        let (Request::Click(id) | Request::Menu(id) | Request::Focus(id) | Request::Set(id, _) | Request::Step(id, _)) = r;
        let Some(s) = self.surface(h) else { return Ok(()) };
        let Some(n) = s.nodes.iter().find(|n| n.id == id).cloned() else { return Ok(()) };
        match (r, n.range) {
            (Request::Click(_), _) => self.trigger(h, &n, false)?,
            (Request::Menu(_), _) => self.trigger(h, &n, true)?,
            (Request::Focus(_), _) => {
                (s.input.focus, s.input.keyboard, s.dirty) = (Some(id), true, true);
            }
            (Request::Set(_, v), Some((r, on))) => self.act(on(v.clamp(r.min, r.max)))?,
            (Request::Step(_, d), Some((r, on))) => self.act(on((r.value + d * (r.max - r.min) * 0.05).clamp(r.min, r.max)))?,
            _ => {}
        }
        Ok(())
    }

    pub(super) fn focus_fixture(&mut self, dock: bool) {
        let here = self.here();
        // With the bar or the dock on the main monitor only, that is where the keyboard goes.
        for i in [here, 0] {
            let Some(s) = self.screens.get_mut(i) else { continue };
            let Some(f) = (if dock { &mut s.dock } else { &mut s.bar }) else { continue };
            f.input.keyboard = true;
            f.input.focus = f.nodes.iter().find(|n| n.action.is_some()).map(|n| n.id);
            f.dirty = true;
            let _ = unsafe { SetForegroundWindow(f.hwnd) };
            self.at = i;
            self.call(i);
            return;
        }
    }

    /// The open panel has pages that the wheel turns.
    pub(super) fn leafs(&self) -> bool {
        matches!(self.panel(), Some(PanelKind::Launcher | PanelKind::Calendar))
    }

    /// What the helper found out.
    pub(super) fn hear(&mut self) -> Result<()> {
        let answers: Vec<Answer> = self.helper.iter().flat_map(|h| h.answers.try_iter()).collect();
        let sliding = matches!(self.gesture, Gesture::Slide { .. });
        for a in answers {
            match a {
                Answer::Control(c) => {
                    // An echo of the slider being dragged would pull it back.
                    let brightness = if sliding { self.model.control.brightness } else { c.brightness };
                    self.model.control = Control { brightness, ..c };
                }
                Answer::Connection(c) => {
                    self.model.traffic.push(c.down as f32);
                    self.model.connection = c;
                }
                Answer::Devices(on, list) => (self.model.control.bluetooth, self.model.devices) = (on, list),
            }
        }
        self.fit_popup()
    }

    pub(super) fn message(&mut self, m: u32, wp: usize, lp: isize) -> Result<()> {
        thread_local! {
            static SHELL: u32 = unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) };
            static TASKBAR: u32 = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        }
        let soon = |t: &mut Option<Instant>, ms| {
            t.get_or_insert(Instant::now() + Duration::from_millis(ms));
        };
        match m {
            WM_CLOSE => {
                self.quit = true;
                crate::sys::suite::hush();
            }
            WM_LOADED => {
                while let Ok(d) = self.loader.rx.try_recv() {
                    match d {
                        Done::Icon { key, px } if key.starts_with(DESK) => {
                            let path = &key[DESK.len()..];
                            // It may have been deleted meanwhile.
                            if self.model.files.iter().any(|f| f.path == path) {
                                let id = self.p.icons.insert(&self.p.gfx, &px)?;
                                if let Some(old) = self.model.desk_icons.insert(path.to_owned(), id) {
                                    self.p.icons.remove(old);
                                }
                                self.redraw_desk();
                            }
                        }
                        // The window has already given a better one.
                        Done::Icon { key, .. } if self.dressed.contains(&key) => {}
                        Done::Icon { key, px } => self.icon_found(key, &px)?,
                        Done::Missing { key, why } if self.icons.contains_key(&key) => {
                            // What the taskbar would show.
                            let own = self.wins.iter().filter(|w| w.key == key).find_map(|w| pictures::of_window(HWND(w.hwnd as _)));
                            match own {
                                Some(px) => self.icon_found(key, &px)?,
                                None => crate::log(&format!("no icon for {key}: {why}")),
                            }
                        }
                        // An entry of the launcher: it keeps the generic picture.
                        Done::Missing { .. } => {}
                        Done::Wallpaper { image, screens } => {
                            let b = Rc::new(Backdrop::from_image(&self.p.gfx, &image, self.theme.frost)?);
                            for s in self.screens.iter_mut().filter(|s| screens.contains(&s.at.monitor)) {
                                s.wallpaper = Some(b.clone());
                            }
                            self.panes_again();
                            self.surfaces().for_each(|s| s.dirty = true);
                        }
                        Done::Programs(mut list) => {
                            // Ours are added here: whoever made the list knows neither the language nor what is switched on.
                            list.extend(suite::programs(self.lang, self.cfg.plugins.pterodactyl));
                            let l = &mut self.model.launcher;
                            l.loaded = true;
                            let same = l.programs.len() == list.len() && l.programs.iter().zip(&list).all(|(a, b)| a.target == b.target);
                            l.programs = list;
                            if !same && self.panel() == Some(PanelKind::Launcher) {
                                self.search();
                            }
                        }
                        Done::ProgramIcon { target, px } => {
                            // Too late if the launcher has closed in the meantime.
                            if self.asked.contains(&target) {
                                let id = self.p.icons.insert(&self.p.gfx, &px)?;
                                if let Some(old) = self.model.launcher.icons.insert(target, id) {
                                    self.p.icons.remove(old);
                                }
                            }
                        }
                    }
                }
                self.sync_dock();
                if let Some(p) = &mut self.popup {
                    p.surface.dirty = true;
                }
            }
            WM_LIVE => {
                let Some(i) = self.screens.iter().position(|s| s.at.monitor == wp as isize) else { return Ok(()) };
                let s = &mut self.screens[i];
                if lp == crate::live::FAILED {
                    s.stop_live();
                    s.live_failed = true;
                    self.covered();
                    return Ok(());
                }
                if lp == crate::live::HELD {
                    // What it holds gets older and older.
                    s.live_held = true;
                    s.live_seen.clear();
                    self.covered();
                    return Ok(());
                }
                let mut new = Vec::new();
                if let Some(l) = &s.live {
                    new = l.handled();
                    self.counts.captures += 1;
                }
                if std::mem::take(&mut s.live_held) {
                    // Our glass is on this one: it could be seen until now. The next one comes as soon as it is not.
                    self.covered();
                    return Ok(());
                }
                let at = s.at.rect;
                let new: Vec<RECT> = new
                    .iter()
                    .map(|r| RECT { left: r.left + at.left, top: r.top + at.top, right: r.right + at.left, bottom: r.bottom + at.top })
                    .collect();
                // A picture that has just begun has never been blurred.
                let whole = s.live_waiting.is_some();
                let touched = |a: &RECT| whole || new.iter().any(|n| overlap(n, a));
                // Sent before it was told to rest.
                if s.live_areas.is_empty() || self.shot_until.is_some() {
                    return Ok(());
                }
                if let Some(b) = s.live_waiting.take() {
                    s.live_picture = Some(b);
                }
                if let Some(b) = &s.live_picture {
                    // A film behind the dock is no reason to blur what is behind a menu.
                    for a in s.live_areas.iter().filter(|a| touched(a)) {
                        let _t = trace::span(|| "blur".into());
                        b.blur(&self.p.gfx, self.theme.frost, s.share(a))?;
                    }
                }
                if s.live.as_ref().is_some_and(crate::live::Live::served) && s.live_seen != s.live_areas {
                    s.live_seen = s.live_areas.clone();
                    self.covered();
                }
                self.surfaces().filter(|s| s.live && touched(&s.screen_rect())).for_each(|s| s.dirty = true);
            }
            crate::behind::WM_BEHIND => self.behind_changed(wp, lp != 0),
            WM_SHOT => self.photograph(),
            WM_PLAYER => self.track_came()?,
            WM_WEATHER => self.weather_came(),
            WM_EXPLORER => self.explorer_said(),
            WM_UPDATE => self.update_came()?,
            WM_AGENDA => {
                self.agenda_came()?;
                self.outlook_came()?;
            }
            WM_PHONE => self.phones_came()?,
            WM_NOTICES if wp == 1 => self.notices_came()?,
            WM_NOTICES => self.notice_heard(),
            WM_LAYOUT => {
                self.read_layout();
                self.layout_at = Some(Instant::now() + Duration::from_millis(250));
            }
            WM_HELPER => self.hear()?,
            WM_FOUND => self.files_found(),
            WM_MIC => self.mic_changed(),
            WM_AUDIO => {
                if let Some(a) = &mut self.audio {
                    if wp != 0 {
                        a.reconnect();
                        self.voice = None;
                    }
                    self.model.bar.sound = a.state();
                    self.redraw_bar();
                    if let Some(p) = &mut self.popup {
                        p.surface.dirty = true;
                    }
                }
            }
            WM_NETWORK => {
                self.model.bar.link = net::link();
                self.redraw_bar();
            }
            WM_TRAY => {
                // Some programs animate their icon: ten pictures a second are plenty.
                if self.tray_at.is_none() {
                    self.tray_at = Some(Instant::now() + Duration::from_millis(100));
                }
            }
            WM_WINEVENT => {
                match wp as u32 {
                    EVENT_OBJECT_SHOW => {
                        if self.taskbar_state.is_some() {
                            taskbar::rehide();
                        }
                        return Ok(());
                    }
                    // It takes its place and its size after that. And it is no longer one of the windows we know.
                    EVENT_OBJECT_PARENTCHANGE => soon(&mut self.films_at, 600),
                    // Windows hides the keys from us while a program that runs as an administrator is in front, such as the Task
                    // Manager: its own menu answers. Ours takes its place, and it goes as it loses the keyboard.
                    EVENT_OBJECT_UNCLOAKED if self.cfg.launcher.windows_key && is_start(HWND(lp as _)) => {
                        winkey::tap();
                        return Ok(());
                    }
                    EVENT_SYSTEM_FOREGROUND => {
                        self.used(lp);
                        if let Some(t) = &self.tray {
                            t.raise();
                        }
                        // Before a menu of ours, which must stay in front of them.
                        if self.popup.is_none() && !self.yields() {
                            self.screens.iter().for_each(Screen::to_front);
                        }
                        self.keep_dark();
                        // A game sets its hook as it starts, or as it comes to the front: let it finish.
                        self.winkey_at = Some(Instant::now() + Duration::from_millis(900));
                        self.clear_others();
                        self.refresh_at = Some(Instant::now());
                    }
                    EVENT_OBJECT_LOCATIONCHANGE if lp != self.front => {
                        // A film may fill another monitor without ever being in front.
                        if self.wins.iter().any(|w| w.hwnd == lp) {
                            soon(&mut self.refresh_at, 250);
                        }
                        return Ok(());
                    }
                    EVENT_OBJECT_LOCATIONCHANGE => self.glance(),
                    _ => {}
                }
                soon(&mut self.refresh_at, 60);
            }
            WM_DAWN => self.dawn(wp),
            WM_TURNED => self.displays_turned(),
            WM_HEAT => {
                self.model.stats.cpu_own = thermometer::state();
                self.sample_at = Instant::now();
                self.redraw_popup();
                self.redraw_settings();
            }
            WM_SWITCH => {
                if let Some(t) = winkey::Turn::from(wp) {
                    self.turn(t)?;
                }
            }
            WM_HOTKEY if wp == HOTKEY_SWITCH || wp == HOTKEY_SWITCH + 1 => self.finish_switch()?,
            WM_HOTKEY if matches!(wp, HOTKEY_WINDOWS | HOTKEY_TITLE) && winkey::folders() => suite::open(suite::Kind::Files, ""),
            WM_HOTKEY if matches!(wp, HOTKEY_LAUNCHER | HOTKEY_WINDOWS) || wp == HOTKEY_TITLE && winkey::tapped() => {
                // Where the user is looking, not where the last window happens to be.
                self.at = self.under_pointer();
                if self.panel() != Some(PanelKind::Launcher) {
                    self.call(self.at);
                }
                self.act(Action::Panel(PanelKind::Launcher))?;
            }
            WM_HOTKEY if wp == HOTKEY_TITLE => {
                if let Some(h) = title::take() {
                    // As with any click on a title bar, the window comes first.
                    apps::focus(h);
                    self.front = h;
                    self.model.bar.on_top = commands::is_on_top(h);
                    self.close_popup(false);
                    self.at = self.under_pointer();
                    self.act(Action::Menu(MenuKind::Title))?;
                }
            }
            WM_HOTKEY if wp == HOTKEY_LIGHTS => {
                self.at = self.under_pointer();
                self.read_displays();
                self.turn_others();
            }
            WM_HOTKEY if wp == HOTKEY_ON_TOP => self.act(Action::OnTop(self.front))?,
            WM_HOTKEY => self.focus_fixture(wp == HOTKEY_DOCK),
            WM_POWERBROADCAST => self.read_power(),
            WM_DEVICECHANGE => {
                self.pads_at = Some(Instant::now() + Duration::from_millis(700));
                // Its driver comes a little later.
                self.phone_at = Some(Instant::now() + Duration::from_millis(1500));
            }
            WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
                let wallpaper = m == WM_SETTINGCHANGE && wp as u32 == SPI_SETDESKWALLPAPER.0;
                if m == WM_SETTINGCHANGE && wp as u32 == SPI_SETWORKAREA.0 {
                    self.check_strips();
                }
                let sys = look::system();
                let text = look::text_scale();
                if wallpaper || sys != self.sys || text != self.text_scale {
                    if text != self.text_scale {
                        self.text_scale = text;
                        self.new_atlas();
                    }
                    self.sys = sys;
                    self.configure(wallpaper)?;
                }
            }
            WM_DISPLAYCHANGE => {
                self.close_popup(false);
                self.closing.clear();
                self.bubbles = None;
                self.gesture = Gesture::None;
                self.find_screens();
                self.screens.iter_mut().for_each(Screen::stop_live);
                self.read_displays();
                let windows = self.settings.iter_mut().map(|s| (&mut s.0, settings::size()));
                let windows = windows.chain(self.tasks.iter_mut().map(|t| (&mut t.0, tasks::size())));
                for (s, (w, h)) in windows.chain(self.probe.iter_mut().map(|(s, v)| (s, v.size()))) {
                    // Its monitor may be gone.
                    let on = &self.screens[home(&self.screens, &s.screen_rect())];
                    let k = on.at.scale;
                    let (w, h) = ((w * k) as i32, (h * k) as i32);
                    let r = on.at.rect;
                    let x = s.pos.0.clamp(r.left, (r.right - w).max(r.left));
                    let y = s.pos.1.clamp(r.top, (r.bottom - h).max(r.top));
                    s.scale = k;
                    s.place([x, y, w, h])?;
                }
                self.configure(true)?;
                self.refresh_at = Some(Instant::now() + Duration::from_millis(300));
            }
            taskbar::NOTIFY => match wp as u32 {
                // It does not say which monitor: look again.
                ABN_FULLSCREENAPP => soon(&mut self.refresh_at, 0),
                ABN_POSCHANGED if self.taskbar_state.is_some() => taskbar::rehide(),
                _ => {}
            },
            _ if m == SHELL.with(|s| *s) => match wp as u32 & 0x7fff {
                // Created, destroyed, activated, title changed, replaced, language.
                1 | 2 | 4 | 6 | 8 | 13 => soon(&mut self.refresh_at, 40),
                _ => {}
            },
            _ if m == TASKBAR.with(|t| *t) => {
                if !std::mem::take(&mut self.echo) {
                    self.follow_explorer();
                    self.explorer_restarted()?;
                }
            }
            // A second copy was started: that is how one reaches the settings when the menu bar is off.
            crate::REPORT => crate::trace::report(wp != 0),
            crate::OPEN_SETTINGS => {
                self.at = self.here();
                self.open_settings()?
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn redraw_bar(&mut self) {
        self.screens.iter_mut().for_each(Screen::redraw_bar);
    }

    pub(super) fn redraw_dock(&mut self) {
        self.screens.iter_mut().for_each(Screen::redraw_dock);
    }

    pub(super) fn redraw_popup(&mut self) {
        if let Some(p) = &mut self.popup {
            p.surface.dirty = true;
        }
    }

    pub(super) fn redraw_settings(&mut self) {
        if let Some((s, _)) = &mut self.settings {
            s.dirty = true;
        }
    }

    /// Leaves the desktop as we found it.
    pub fn restore(&mut self) {
        if self.save_at.take().is_some() {
            let _ = std::fs::write(config_dir().join("config.toml"), &self.cfg_src);
        }
        self.tray = None;
        self.helper = None;
        self.unveil();
        // While our strip is still there: without it, they would cover the monitor.
        caption::give_back();
        if self.icons_hidden {
            desktop::show_explorers();
        }
        for s in &mut self.screens {
            s.stop_live();
            (s.bar_strip, s.dock_strip) = (None, None);
        }
        if let Some(state) = self.taskbar_state.take() {
            taskbar::show(state);
        }
    }
}
