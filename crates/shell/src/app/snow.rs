//! Snow on the real desktop: what it lands on, where it is drawn, and the hand that takes it.
//!
//! Each monitor gets two windows. The veil covers all of it, below our bar and dock, and lets every click through. The net shows
//! nothing and is cut to what can be taken in hand: clicks land there, and only there.

use oedess_core::snow::{Shelf, Weather, World};
use windows::Win32::UI::Input::KeyboardAndMouse::GetCapture;
use windows::Win32::UI::Shell::{QUNS_NOT_PRESENT, SHQueryUserNotificationState};

use super::*;
use crate::views::snow;

/// How often to draw it. Screens may ask for four times as much, and nobody would see it.
const PACE: Duration = Duration::from_millis(15);
/// How often to see whether somebody is there.
const LOOK: Duration = Duration::from_secs(3);
/// Under this height, in units, there is no room on top of a window for snow to be seen.
const ROOM: f32 = 24.0;

pub(super) struct Snowing {
    world: World,
    /// When it was last drawn.
    at: Instant,
    /// The session is locked, or the screen saver runs.
    away: bool,
    look_at: Instant,
}

impl Sheet {
    /// Above every window, but not above our own bar and dock: these come right after.
    pub(super) fn to_front(&self) {
        self.veil.raise(true);
        self.net.iter().for_each(|n| n.raise(true));
    }

    /// Returns whether something has come up, in front of the bar and the dock.
    fn show(&mut self, on: bool) -> bool {
        let mut new = false;
        for s in std::iter::once(&mut self.veil).chain(&mut self.net).filter(|s| s.shown() != on) {
            if on {
                s.show(false);
                s.raise(true);
                new = true;
            } else {
                s.hide();
            }
        }
        new
    }

    fn holds(&self, h: isize) -> bool {
        self.net.as_ref().is_some_and(|n| n.hwnd.0 as isize == h)
    }
}

impl App {
    fn weather(&self) -> Weather {
        let s = &self.cfg.snow;
        // One world for all monitors, in pixels: as large as on the main one.
        Weather { amount: s.amount, size: s.size, wind: s.wind, depth: s.depth, unit: self.screens[0].at.scale }
    }

    /// Follows the settings and the monitors.
    pub(super) fn watch_snow(&mut self) -> Result<()> {
        let c = &self.cfg.snow;
        let rooms: Vec<Rect> =
            self.screens.iter().filter(|s| c.screens == Screens::All || s.at.primary).map(|s| area(&s.at.rect)).collect();
        self.model.snows = c.enabled;
        let weather = self.weather();
        match &mut self.snow {
            // It melts first. See `let_it_snow`.
            Some(s) if !self.cfg.snow.enabled => s.world.melting = true,
            None if !self.cfg.snow.enabled => return Ok(()),
            // Another scale: nothing of it would be the right size.
            Some(s) if s.world.weather.unit == weather.unit => {
                (s.world.weather, s.world.melting) = (weather, false);
                s.world.settle_in(rooms);
            }
            _ => {
                let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
                let seed = clock.map_or(1, |t| t.subsec_nanos());
                let now = Instant::now();
                self.snow = Some(Snowing { world: World::new(rooms, weather, seed), at: now, away: false, look_at: now });
            }
        }
        let play = self.cfg.snow.play;
        for s in &mut self.screens {
            if self.cfg.snow.screens == Screens::Primary && !s.at.primary {
                s.sheet = None;
                continue;
            }
            let (r, k) = (s.at.rect, s.at.scale);
            let at = [r.left, r.top, r.right - r.left, r.bottom - r.top];
            let name = S::TabSnow.get(self.lang);
            let new = s.sheet.is_none();
            if new {
                let veil = Surface::new(&self.p.gfx, &self.comp, name, Level::Veil, at, k)?;
                s.sheet = Some(Sheet { veil, net: None });
            }
            let Some(sheet) = &mut s.sheet else { continue };
            if play != sheet.net.is_some() {
                sheet.net =
                    if play { Some(Surface::new(&self.p.gfx, &self.comp, S::SnowPlay.get(self.lang), Level::Net, at, k)?) } else { None };
                if let Some(n) = &mut sheet.net {
                    n.clip_all(&[]);
                }
            }
            for w in std::iter::once(&mut sheet.veil).chain(&mut sheet.net) {
                w.place(at)?;
            }
        }
        Ok(())
    }

    /// Whether to go on drawing it, and when to look again if not.
    pub(super) fn snow_next(&self) -> Option<Instant> {
        self.snow.as_ref().filter(|_| !self.saver).map(|s| s.look_at)
    }

    /// What it can settle on: the foot of the monitors, windows, and the dock.
    fn shelves(&self, world: &World) -> Vec<Shelf> {
        let unit = world.weather.unit;
        let up = |h: HWND| !unsafe { IsIconic(h) }.as_bool() && !see_through(h);
        // From the one in front to the one at the back.
        let mut stack: Vec<(isize, RECT)> =
            self.wins.iter().filter(|w| up(HWND(w.hwnd as _))).map(|w| (w.hwnd, visible_rect(HWND(w.hwnd as _)))).collect();
        let own = self.settings.iter().map(|s| &s.0).chain(self.tasks.iter().map(|t| &t.0)).chain(self.probe.iter().map(|t| &t.0));
        for s in own.filter(|s| s.shown()) {
            let mut before = Some(s.hwnd);
            let place = loop {
                before = before.and_then(|h| unsafe { GetWindow(h, GW_HWNDPREV) }.ok()).filter(|h| !h.is_invalid());
                let Some(h) = before else { break 0 };
                if let Some(i) = stack.iter().position(|w| w.0 == h.0 as isize) {
                    break i + 1;
                }
            };
            stack.insert(place, (s.hwnd.0 as isize, shrink(s.screen_rect(), MARGIN * s.scale)));
        }

        let mut all = World::grounds(world.rooms());
        for g in &mut all {
            for (_, r) in &stack {
                let foot = g.y as i32;
                // Only a dusting in front of a window that somebody may be working in.
                if r.bottom as f32 > g.y - 8.0 * unit && (r.top as f32) < g.y - 60.0 * unit && r.top < foot {
                    g.low.push((r.left as f32, r.right as f32, 0.12));
                }
            }
        }
        for s in self.screens.iter().filter(|s| s.sheet.is_some() && !s.fullscreen && s.dock_seen()) {
            if let Some(r) = s.dock_rect() {
                let (x, y, w) = (r.left as f32, r.top as f32, (r.right - r.left) as f32);
                // Its corners are round.
                let round = self.theme.dock_radius.min(18.0) * 0.5 * s.at.scale;
                let mut low: Vec<_> =
                    stack.iter().filter(|(_, o)| hides(o, r.top, unit)).map(|(_, o)| (o.left as f32, o.right as f32, 0.0)).collect();
                low.push((x, x + w, 0.6));
                all.push(Shelf { id: DOCK - s.at.monitor.abs() % 1000, x: x + round, y, w: w - 2.0 * round, ground: false, low });
            }
        }
        for (i, (h, r)) in stack.iter().enumerate() {
            let above =
                |s: &&Screen| (s.at.rect.top..s.at.rect.bottom).contains(&r.top) && r.left < s.at.rect.right && r.right > s.at.rect.left;
            let Some(s) = self.screens.iter().find(above) else { continue };
            let top = s.at.rect.top + s.px(s.bar_height(&self.theme));
            if s.fullscreen || s.sheet.is_none() || (r.top as f32) < top as f32 + ROOM * unit || r.right - r.left < s.px(80.0) {
                continue;
            }
            let low = stack[..i].iter().filter(|(_, o)| hides(o, r.top, unit)).map(|(_, o)| (o.left as f32, o.right as f32, 0.0)).collect();
            // Windows 11 rounds the corners.
            let round = 4.0 * s.at.scale;
            let (x, w) = (r.left as f32 + round, (r.right - r.left) as f32 - 2.0 * round);
            all.push(Shelf { id: *h, x, y: r.top as f32, w, ground: false, low });
        }
        all
    }

    /// Lets time go by out there, and draws it. Returns whether there is more to come.
    pub(super) fn let_it_snow(&mut self) -> Result<bool> {
        let now = Instant::now();
        thread_local!(static STAGE: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });
        let stage = |n: u32, s: &str| {
            if STAGE.get() < n && self.snow.is_some() {
                STAGE.set(n);
                crate::log(&format!("snow {n}: {s}"));
            }
        };
        if self.snow.is_some() {
            stage(1, "asked");
            if self.p.gfx.can_snow(false) {
                stage(2, "can");
            }
            let s = &self.screens[0];
            let q = unsafe { SHQueryUserNotificationState() };
            if STAGE.get() == 2 {
                stage(3, &format!("saver {} full {} dark {} state {q:?} sheet {}", self.saver, s.fullscreen, s.dark, s.sheet.is_some()));
            }
        }
        let Some(mut snow) = self.snow.take() else { return Ok(false) };
        if snow.world.gone() {
            self.screens.iter_mut().for_each(|s| s.sheet = None);
            self.p.gfx.no_more_snow();
            self.trim_at = Some(now + Duration::from_secs(5));
            return Ok(false);
        }
        if !self.p.gfx.can_snow(false) {
            snow.look_at = now + Duration::from_millis(200);
            self.snow = Some(snow);
            return Ok(false);
        }
        if snow.look_at <= now {
            snow.away = unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_NOT_PRESENT);
            snow.look_at = now + LOOK;
        }
        let rests = self.saver || snow.away;
        let mut seen = false;
        for s in &mut self.screens {
            let on = !(rests || s.fullscreen || s.dark);
            if let Some(sheet) = &mut s.sheet {
                if sheet.show(on) {
                    s.to_front();
                    if let Some(p) = &self.popup {
                        p.surface.raise(true);
                    }
                }
                seen |= on;
            }
        }
        let gone = now - snow.at;
        // In hand it must not trail behind the pointer.
        if !seen || gone < PACE && !snow.world.holding() {
            self.snow = Some(snow);
            return Ok(seen);
        }
        snow.at = now;
        let mut p = POINT::default();
        let _ = unsafe { GetCursorPos(&mut p) };
        snow.world.point(p.x as f32, p.y as f32);
        if snow.world.holding() && unsafe { GetCapture() }.is_invalid() {
            // Somebody else has taken the mouse away: a dialog, or Ctrl+Alt+Del.
            snow.world.release();
        }
        let dt = gone.as_secs_f32().min(0.05);
        let shelves = self.shelves(&snow.world);
        crate::log_once("shelves");
        snow.world.place(&shelves, dt);
        crate::log_once("placed");
        snow.world.step(dt);
        crate::log_once("stepped");
        let reach = if snow.world.holding() { None } else { Some(snow.world.reach()) };
        let high = snow::Heights::of(&snow.world);
        high.send(&self.p.gfx)?;
        crate::log_once("sent");
        let (world, theme, lang) = (&snow.world, &self.theme, self.lang);
        for s in &mut self.screens {
            let (r, Some(sheet)) = (s.at.rect, &mut s.sheet) else { continue };
            if !sheet.veil.shown() {
                continue;
            }
            let (at, size) = ((r.left as f32, r.top as f32), ((r.right - r.left) as f32, (r.bottom - r.top) as f32));
            let env = SurfaceEnv { backdrop: None, theme, lang, dt, still: true };
            sheet.veil.paint(&mut self.p, r, env, |ui| snow::draw(&mut ui.d, world, &high, at, size))?;
            crate::log_once("painted");
            if let (Some(net), Some(reach)) = (&mut sheet.net, &reach) {
                let mine = reach
                    .iter()
                    .map(|b| b.translate(-at.0, -at.1))
                    .filter(|b| b.right() > 0.0 && b.bottom() > 0.0 && b.x < size.0 && b.y < size.1);
                net.clip_all(&mine.map(|b| b.scale(1.0 / net.scale)).collect::<Vec<_>>());
            }
        }
        self.snow = Some(snow);
        Ok(true)
    }

    /// What happens on a net. Returns false if it was somewhere else.
    pub(super) fn snow_event(&mut self, e: &Event) -> Result<bool> {
        let (Event::Move(h, ..) | Event::Down(h, _) | Event::Up(h, _) | Event::Leave(h) | Event::Wheel(h, _)) = *e else {
            return Ok(false);
        };
        let Some(i) = self.screens.iter().position(|s| s.sheet.as_ref().is_some_and(|s| s.holds(h))) else { return Ok(false) };
        let Some(snow) = &mut self.snow else { return Ok(true) };
        match *e {
            Event::Move(_, x, y) => {
                let r = self.screens[i].at.rect;
                snow.world.point((r.left + x) as f32, (r.top + y) as f32);
            }
            Event::Down(_, false) => {
                let (x, y) = snow.world.pointer();
                snow.world.press(x, y);
                self.close_popup(false);
            }
            Event::Down(_, true) => {
                self.at = i;
                // Once more, and it closes.
                self.act(Action::Menu(MenuKind::Snow))?;
            }
            Event::Up(_, false) => snow.world.release(),
            _ => {}
        }
        Ok(true)
    }

    /// Clears it away: what is still falling goes on.
    pub(super) fn sweep_snow(&mut self) {
        if let Some(s) = &mut self.snow {
            s.world.sweep();
        }
    }
}

/// Of the shelf that is the dock, one per monitor. No window has it, and the feet of the monitors are far from there.
const DOCK: isize = -1_000_000;

fn area(r: &RECT) -> Rect {
    Rect::new(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32)
}

/// Whether this window, in front of another one that starts at `top`, covers what lies on it.
fn hides(o: &RECT, top: i32, unit: f32) -> bool {
    o.top < top + (2.0 * unit) as i32 && o.bottom > top - (10.0 * unit) as i32
}
