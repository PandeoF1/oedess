//! The glass of the windows the dock opens itself: settings, task manager, diagnostics. Like terminals and folders, they look at
//! the windows behind them one by one, and never hide from captures: that is how they see each other, whichever is in front.

use super::*;
use crate::behind::{self, Behind};
use crate::gfx::Gfx;

/// They are looked at no more often than this: a film has fewer pictures.
const PACE: Duration = Duration::from_millis(32);

pub(super) struct Pane {
    hwnd: isize,
    behind: Behind,
    look_at: Option<Instant>,
    take_at: Option<Instant>,
    taken: Instant,
}

impl Pane {
    pub fn next(&self) -> Option<Instant> {
        self.look_at.into_iter().chain(self.take_at).min()
    }

    pub fn again(&mut self) {
        self.behind.again();
    }

    fn sees(&self) -> bool {
        self.behind.some() && self.has()
    }

    fn has(&self) -> bool {
        self.behind.picture.is_some() && self.behind.area.right > self.behind.area.left
    }

    /// What to draw through the glass, and the part of the desktop that it holds.
    pub fn picture<'a>(panes: &'a mut [Self], s: &Surface, on: &'a Screen, gfx: &Gfx, frost: f32) -> Result<(RECT, Option<&'a Backdrop>)> {
        let wall = on.desktop();
        let Some(p) = panes.iter_mut().find(|p| p.hwnd == s.hwnd.0 as isize && p.has()).filter(|_| s.picture.target > 0.0) else {
            return Ok((on.at.rect, wall));
        };
        // It may have moved since. As long as none of the windows there has come, what was seen last does better than the bare
        // wallpaper: that would be a flash of colour.
        let (own, area) = reach(s.screen_rect(), s.scale, on);
        // Before it is drawn there, not after: another window may have come into view.
        let looked = p.behind.looked == area || p.behind.look(s.hwnd, own, area).is_ok();
        if looked && p.sees() && !p.behind.resting {
            p.behind.compose(gfx, wall.map(|w| (w, on.at.rect)), area, short(on), frost)?;
        }
        Ok((p.behind.area, p.behind.picture.as_ref()))
    }
}

/// The pane that `whole`, a window and its shadow, is about; and the part of the desktop that shows through it, as far as its
/// glass reaches past its edges.
fn reach(whole: RECT, scale: f32, on: &Screen) -> (RECT, RECT) {
    let (own, m) = (shrink(whole, MARGIN * scale), on.at.rect);
    let r = shrink(own, -100.0 * scale);
    let area = RECT {
        left: r.left.max(m.left).min(whole.left),
        top: r.top.max(m.top).min(whole.top),
        right: r.right.min(m.right).max(whole.right),
        bottom: r.bottom.min(m.bottom).max(whole.bottom),
    };
    (own, area)
}

fn short(on: &Screen) -> u32 {
    let (w, h) = on.size_px();
    w.min(h) as u32
}

impl App {
    fn own_windows(&mut self) -> impl Iterator<Item = &mut Surface> {
        let (a, b, c) = (&mut self.settings, &mut self.tasks, &mut self.probe);
        a.iter_mut().map(|s| &mut s.0).chain(b.iter_mut().map(|t| &mut t.0)).chain(c.iter_mut().map(|t| &mut t.0))
    }

    /// Chooses what shows through them. `over`: those that have a window behind them, which Windows blurs until we have its picture.
    pub(super) fn glaze(&mut self, over: &[isize], blur: bool) {
        let see = self.may_live() && !self.blind;
        let now = Instant::now();
        let all: Vec<isize> = self.own_windows().map(|s| s.hwnd.0 as isize).collect();
        self.panes.retain(|p| see && all.contains(&p.hwnd));
        for h in all {
            if see && self.panes.iter().all(|p| p.hwnd != h) {
                match Behind::new(&self.p.gfx, self.ctl, h as usize) {
                    Ok(behind) => self.panes.push(Pane { hwnd: h, behind, look_at: None, take_at: None, taken: now }),
                    Err(e) => crate::log(&format!("the windows behind: {e}")),
                }
            }
            if let Some(p) = self.panes.iter_mut().find(|p| p.hwnd == h) {
                p.look_at.get_or_insert(now + Duration::from_millis(16));
            }
            let seen = self.panes.iter().any(|p| p.hwnd == h && p.sees());
            let target = if blur && !seen && over.contains(&h) { 0.0 } else { 1.0 };
            let Some(s) = self.own_windows().find(|s| s.hwnd.0 as isize == h) else { continue };
            s.live = false;
            if s.picture.target != target {
                s.picture.target = target;
                s.dirty = true;
                if !s.shown() {
                    s.picture.jump(target);
                }
            }
        }
    }

    /// One of them has moved, or comes before others: what is behind it is not the same.
    pub(super) fn pane_placed(&mut self, h: isize) {
        if self.own_windows().any(|s| s.hwnd.0 as isize == h && s.moved()) {
            return self.covered();
        }
        let soon = Instant::now() + Duration::from_millis(16);
        for p in &mut self.panes {
            p.look_at.get_or_insert(soon);
        }
    }

    /// Something has changed behind one of them. `list`: the windows there have to be listed again.
    pub(super) fn behind_changed(&mut self, id: usize, list: bool) {
        let now = Instant::now();
        let Some(p) = self.panes.iter_mut().find(|p| p.hwnd as usize == id) else { return };
        if list {
            p.look_at = Some(now + Duration::from_millis(50));
        } else {
            p.take_at.get_or_insert(now.max(p.taken + PACE));
        }
    }

    pub(super) fn pane_timers(&mut self) {
        let now = Instant::now();
        let due = |t: Option<Instant>| t.is_some_and(|t| t <= now);
        if behind::moved() {
            self.panes.iter_mut().for_each(|p| p.look_at = Some(now));
        }
        for i in 0..self.panes.len() {
            let (h, look) = (self.panes[i].hwnd, due(self.panes[i].look_at));
            if !look && !due(self.panes[i].take_at) {
                continue;
            }
            let Some((hwnd, whole, scale)) =
                self.own_windows().find(|s| s.hwnd.0 as isize == h).map(|s| (s.hwnd, s.screen_rect(), s.scale))
            else {
                self.panes[i].look_at = None;
                self.panes[i].take_at = None;
                continue;
            };
            if look {
                let (own, area) = reach(whole, scale, &self.screens[home(&self.screens, &whole)]);
                self.panes[i].look_at = None;
                if let Err(e) = self.panes[i].behind.look(hwnd, own, area) {
                    crate::log(&format!("the windows behind cannot be seen, Windows blurs instead: {e}"));
                    self.blind = true;
                    return self.covered();
                }
            }
            self.take_behind(i);
        }
    }

    fn take_behind(&mut self, i: usize) {
        let h = self.panes[i].hwnd;
        let p = &mut self.panes[i];
        (p.taken, p.take_at) = (Instant::now(), None);
        if p.behind.resting {
            return;
        }
        let before = p.sees();
        let changed = p.behind.take(&self.p.gfx);
        if let Some(t) = p.behind.doubt() {
            p.look_at = Some(p.look_at.map_or(t, |l| l.min(t)));
        }
        if !changed || !p.behind.some() {
            return;
        }
        let frost = self.theme.frost;
        let Self { p, panes, screens, settings, tasks, probe, .. } = self;
        let mut all =
            settings.iter_mut().map(|s| &mut s.0).chain(tasks.iter_mut().map(|t| &mut t.0)).chain(probe.iter_mut().map(|t| &mut t.0));
        let Some(s) = all.find(|s| s.hwnd.0 as isize == h) else { return };
        let on = &screens[home(screens, &s.screen_rect())];
        let wall = on.desktop().map(|w| (w, on.at.rect));
        if let Err(e) = panes[i].behind.compose(&p.gfx, wall, reach(s.screen_rect(), s.scale, on).1, short(on), frost) {
            crate::log(&format!("the windows behind: {e}"));
        }
        if !before || s.picture.target != 1.0 {
            s.picture.target = 1.0;
        }
        s.dirty = true;
    }

    /// The wallpaper has changed, or how glass is blurred.
    pub(super) fn panes_again(&mut self) {
        self.panes.iter_mut().for_each(|p| p.behind.again());
    }
}
