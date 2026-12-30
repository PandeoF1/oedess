//! The glass of the windows the dock opens itself: settings, task manager, diagnostics. Like terminals and folders, they look at
//! the windows behind them one by one, and never hide from captures: that is how they see each other, whichever is in front.
//!
//! Where a monitor cannot be copied as a whole, see `Screen::alone`, the bar, the dock and the panels there do the same.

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

/// A monitor: where it is, and what its desktop looks like.
#[derive(Clone, Copy)]
pub(super) struct Ground<'a> {
    pub at: RECT,
    pub wall: Option<&'a Backdrop>,
}

/// A part of the desktop, and the picture of it.
type Seen<'a> = (RECT, Option<&'a Backdrop>);

impl<'a> Ground<'a> {
    pub fn of(s: &'a Screen) -> Self {
        Self { at: s.at.rect, wall: s.desktop() }
    }
}

/// `r` with room for a shadow around it, as our windows and panels have.
pub(super) fn grown(r: RECT, scale: f32) -> RECT {
    shrink(r, -MARGIN * scale)
}

impl Pane {
    pub fn next(&self) -> Option<Instant> {
        self.look_at.into_iter().chain(self.take_at).min()
    }

    pub fn again(&mut self) {
        self.behind.again();
    }

    fn sees(&self) -> bool {
        self.behind.some() && !self.behind.film && self.has()
    }

    fn has(&self) -> bool {
        self.behind.picture.is_some() && self.behind.area.right > self.behind.area.left
    }

    /// The same for one of the windows that pose for a picture, or not: see `Pose`.
    pub fn posed<'a>(panes: &'a mut [Self], posing: bool, s: &Surface, on: Ground<'a>, gfx: &Gfx, frost: f32) -> Result<Seen<'a>> {
        if posing && on.wall.is_some() { Ok((on.at, on.wall)) } else { Self::picture(panes, s, s.screen_rect(), on, gfx, frost) }
    }

    /// What to draw through the glass of `s`, which covers `whole`, and the part of the desktop that it holds.
    pub fn picture<'a>(panes: &'a mut [Self], s: &Surface, whole: RECT, on: Ground<'a>, gfx: &Gfx, frost: f32) -> Result<Seen<'a>> {
        let Some(p) = panes.iter_mut().find(|p| p.hwnd == s.hwnd.0 as isize && p.has()).filter(|_| s.picture.target > 0.0) else {
            return Ok((on.at, on.wall));
        };
        // It may have moved since. As long as none of the windows there has come, what was seen last does better than the bare
        // wallpaper: that would be a flash of colour.
        let (own, area) = reach(whole, s.scale, on.at);
        // Before it is drawn there, not after: another window may have come into view.
        let looked = p.behind.looked == area || p.behind.look(s.hwnd, own, area, false).is_ok();
        if looked && p.sees() && !p.behind.resting {
            p.behind.compose(gfx, on.wall.map(|w| (w, on.at)), area, short(on.at), frost)?;
        }
        Ok((p.behind.area, p.behind.picture.as_ref()))
    }
}

/// The pane that `whole`, a window and its shadow, is about; and the part of the desktop that shows through it, as far as its
/// glass reaches past its edges.
fn reach(whole: RECT, scale: f32, m: RECT) -> (RECT, RECT) {
    let own = shrink(whole, MARGIN * scale);
    let r = shrink(own, -100.0 * scale);
    let area = RECT {
        left: r.left.max(m.left).min(whole.left),
        top: r.top.max(m.top).min(whole.top),
        right: r.right.min(m.right).max(whole.right),
        bottom: r.bottom.min(m.bottom).max(whole.bottom),
    };
    (own, area)
}

fn short(m: RECT) -> u32 {
    (m.right - m.left).min(m.bottom - m.top) as u32
}

impl App {
    pub(super) fn own_windows(&mut self) -> impl Iterator<Item = &mut Surface> {
        let (a, b, c) = (&mut self.settings, &mut self.tasks, &mut self.probe);
        a.iter_mut().map(|s| &mut s.0).chain(b.iter_mut().map(|t| &mut t.0)).chain(c.iter_mut().map(|t| &mut t.0))
    }

    /// All that looks for itself, with what it covers, shadow included, and its scale.
    pub(super) fn lookers(&self) -> Vec<(HWND, RECT, f32)> {
        let mine = |s: &Surface| (s.hwnd, s.screen_rect(), s.scale);
        let windows = self.settings.iter().map(|s| &s.0).chain(self.tasks.iter().map(|t| &t.0)).chain(self.probe.iter().map(|t| &t.0));
        let mut all: Vec<_> = windows.map(mine).collect();
        if !self.may_live() || !self.screens.iter().any(Screen::alone) {
            return all;
        }
        for s in self.screens.iter().filter(|s| s.alone()) {
            // Without islands there is no glass up there.
            let bar = s.bar.iter().filter(|b| b.shown() && self.theme.bar_shape == BarShape::Islands);
            all.extend(bar.map(|b| (b.hwnd, grown(b.screen_rect(), b.scale), b.scale)));
            // The surface is much larger than the dock it holds.
            if let (Some(d), Some(r)) = (s.dock.as_ref().filter(|_| s.dock_seen()), s.dock_glass()) {
                all.push((d.hwnd, grown(r, d.scale), d.scale));
            }
        }
        let floating = self.popup.iter().chain(&self.closing).map(|p| &p.surface).chain(self.bubbles.iter().map(|b| &b.surface));
        all.extend(floating.filter(|s| self.screens[home(&self.screens, &s.screen_rect())].alone()).map(mine));
        all
    }

    /// Chooses what shows through them. `over`: those that have a window behind them, which Windows blurs until we have its picture.
    pub(super) fn glaze(&mut self, all: &[(HWND, RECT, f32)], over: &[isize], blur: bool) {
        let see = self.may_live() && !self.blind;
        let now = Instant::now();
        let all: Vec<isize> = all.iter().map(|l| l.0.0 as isize).collect();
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
            let Some(s) = self.surfaces().find(|s| s.hwnd.0 as isize == h) else { continue };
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
        if !self.panes.iter().any(|p| due(p.look_at) || due(p.take_at)) {
            return;
        }
        let all = self.lookers();
        for i in 0..self.panes.len() {
            let (h, look) = (self.panes[i].hwnd, due(self.panes[i].look_at));
            if !look && !due(self.panes[i].take_at) {
                continue;
            }
            let Some(&(hwnd, whole, scale)) = all.iter().find(|l| l.0.0 as isize == h) else {
                self.panes[i].look_at = None;
                self.panes[i].take_at = None;
                continue;
            };
            if look {
                let (own, area) = reach(whole, scale, self.screens[home(&self.screens, &whole)].at.rect);
                self.panes[i].look_at = None;
                let film = self.panes[i].behind.film;
                if let Err(e) = self.panes[i].behind.look(hwnd, own, area, false) {
                    crate::log(&format!("the windows behind cannot be seen, Windows blurs instead: {e}"));
                    self.blind = true;
                    return self.covered();
                }
                if self.panes[i].behind.film != film {
                    self.covered();
                }
            }
            self.take_behind(i, whole, scale);
        }
    }

    fn take_behind(&mut self, i: usize, whole: RECT, scale: f32) {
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
        if !changed || !p.behind.some() || p.behind.film {
            return;
        }
        let frost = self.theme.frost;
        let on = Ground::of(&self.screens[home(&self.screens, &whole)]);
        let wall = on.wall.map(|w| (w, on.at));
        if let Err(e) = self.panes[i].behind.compose(&self.p.gfx, wall, reach(whole, scale, on.at).1, short(on.at), frost) {
            crate::log(&format!("the windows behind: {e}"));
        }
        let Some(s) = self.surfaces().find(|s| s.hwnd.0 as isize == h) else { return };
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
