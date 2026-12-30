//! Alt+Tab, from the key to the window.

use oedess_core::config::Place;
use windows::Win32::Graphics::Dwm::*;

use super::*;
use crate::sys::suite::Pose;
use crate::sys::winkey::Turn;
use crate::views::switcher::{self, Card, Switcher};

/// Somebody who only wants the previous window lets go before this, and sees nothing pass.
const PATIENCE: Duration = Duration::from_millis(70);

/// The live picture of a window, drawn by Windows on one of ours.
pub struct Thumb(isize);

impl Thumb {
    fn new(on: HWND, of: HWND, at: RECT) -> Option<Self> {
        unsafe {
            let me = Self(DwmRegisterThumbnail(on, of).ok()?);
            // Without the invisible border of the window.
            let (mut whole, seen) = (RECT::default(), visible_rect(of));
            let _ = GetWindowRect(of, &mut whole);
            let source = RECT {
                left: seen.left - whole.left,
                top: seen.top - whole.top,
                right: seen.right - whole.left,
                bottom: seen.bottom - whole.top,
            };
            let p = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
                rcDestination: at,
                rcSource: source,
                opacity: 255,
                fVisible: true.into(),
                ..Default::default()
            };
            DwmUpdateThumbnailProperties(me.0, &p).ok()?;
            Some(me)
        }
    }
}

impl Drop for Thumb {
    fn drop(&mut self) {
        let _ = unsafe { DwmUnregisterThumbnail(self.0) };
    }
}

/// Between the first Tab and the end of Alt.
pub struct Switching {
    list: Switcher,
    /// When the list shows, unless Alt is up before.
    show_at: Option<Instant>,
    /// Alt is up. Windows is about to let us change the window in front, or this is when we do without its blessing.
    let_go: Option<Instant>,
    /// Some windows were asked to close: when to see whether they have, and when to stop looking.
    look: Option<(Instant, Instant)>,
    /// From the moment the list shows.
    pose: Option<Pose>,
}

impl Switching {
    pub fn next(&self) -> Option<Instant> {
        self.show_at.into_iter().chain(self.let_go).chain(self.look.map(|l| l.0)).min()
    }
}

impl App {
    /// The monitor the pointer is on.
    pub(super) fn under_pointer(&self) -> usize {
        let mut p = POINT::default();
        let _ = unsafe { GetCursorPos(&mut p) };
        let holds = |r: &RECT| (r.left..r.right).contains(&p.x) && (r.top..r.bottom).contains(&p.y);
        // Not on one that shows nothing.
        let lit = |i: &usize| !self.screens[*i].dark;
        let at = self.screens.iter().position(|s| holds(&s.at.rect)).filter(lit).unwrap_or_else(|| self.here());
        Some(at).filter(lit).or_else(|| (0..self.screens.len()).find(lit)).unwrap_or(0)
    }

    /// The list that counts now: on the screen, or still in waiting.
    fn switcher(&mut self) -> Option<&mut Switcher> {
        match &mut self.popup {
            Some(Popup { content: Content::Switch(s, _), surface, .. }) => {
                surface.dirty = true;
                Some(s)
            }
            _ => self.switching.as_mut().map(|s| &mut s.list),
        }
    }

    pub(super) fn turn(&mut self, t: Turn) -> Result<()> {
        winkey::heard();
        if self.switching.is_none() && matches!(t, Turn::Next | Turn::Previous) {
            self.begin_switch();
            if t == Turn::Previous
                && let Some(s) = self.switcher()
            {
                s.at = s.cards.len().saturating_sub(1);
            }
            return Ok(());
        }
        let Some(s) = self.switcher() else { return Ok(()) };
        match t {
            Turn::Next | Turn::Right => s.step(1),
            Turn::Previous | Turn::Left => s.step(-1),
            Turn::Up => s.climb(-1.0),
            Turn::Down => s.climb(1.0),
            Turn::Cancel => {
                self.switching = None;
                self.close_popup(true);
            }
            Turn::Close => {
                if let Some(h) = s.cards.get(s.at).map(|c| c.hwnd) {
                    self.close_card(h);
                }
            }
            Turn::Done => {
                if let Some(s) = &mut self.switching {
                    s.let_go = Some(Instant::now() + Duration::from_millis(60));
                    s.show_at = None;
                }
            }
        }
        Ok(())
    }

    /// A window has come to the front. A dialog counts for the window it belongs to.
    pub(super) fn used(&mut self, h: isize) {
        let owner = unsafe { GetAncestor(HWND(h as _), GA_ROOTOWNER) }.0 as isize;
        for h in [owner, h].into_iter().filter(|h| *h != 0) {
            self.recent.retain(|r| *r != h);
            self.recent.insert(0, h);
        }
        self.recent.truncate(128);
    }

    fn begin_switch(&mut self) {
        self.close_popup(false);
        self.wins = self.windows.list();
        let shape = |r: RECT| (r.right - r.left).max(1) as f32 / (r.bottom - r.top).max(1) as f32;
        let mut cards: Vec<Card> = self
            .wins
            .iter()
            .map(|w| {
                let h = HWND(w.hwnd as _);
                let minimized = unsafe { IsIconic(h) }.as_bool();
                let shape = if minimized { 1.5 } else { shape(visible_rect(h)) };
                let icon = self.icons.get(&w.key).copied().flatten();
                Card { hwnd: w.hwnd, title: apps::title(w.hwnd), icon, shape, minimized, leaving: false, cell: Rect::default() }
            })
            .collect();
        let front = unsafe { GetForegroundWindow() }.0 as isize;
        // News of it may still be on its way.
        if cards.iter().any(|c| c.hwnd == front) {
            self.used(front);
        }
        switcher::by_use(&mut cards, &self.recent);
        let at = if cards.first().is_some_and(|c| c.hwnd == front) && cards.len() > 1 { 1 } else { 0 };
        let now = Instant::now();
        self.switching = Some(Switching {
            list: Switcher { cards, at, size: (0.0, 0.0) },
            show_at: Some(now + PATIENCE),
            let_go: None,
            look: None,
            pose: None,
        });
    }

    /// What has come due while the user was choosing.
    pub(super) fn switch_timers(&mut self, now: Instant) -> Result<()> {
        let due = |t: Option<Instant>| t.is_some_and(|t| t <= now);
        let posing = self.switching.as_ref().is_some_and(|s| s.pose.is_some());
        if self.posing != posing {
            self.posing = posing;
            self.own_windows().for_each(|s| s.dirty = true);
        }
        let Some(s) = &mut self.switching else { return Ok(()) };
        if due(s.let_go) {
            return self.finish_switch();
        }
        if let Some((_, end)) = s.look.filter(|l| due(Some(l.0))) {
            s.look = (now < end).then_some((now + Duration::from_millis(60), end));
            self.closed_cards(now >= end)?;
        }
        let Some(s) = &mut self.switching else { return Ok(()) };
        if due(s.show_at) {
            s.show_at = None;
            if s.list.cards.is_empty() {
                return Ok(());
            }
            s.pose = Some(Pose::new());
            let mut list = std::mem::take(&mut s.list);
            // The main one may be turned off.
            let main = self.screens.iter().position(|s| s.at.primary && !s.dark);
            self.at = main.filter(|_| self.cfg.apps.switcher_screen == Place::Primary).unwrap_or_else(|| self.under_pointer());
            let (w, h) = self.screens[self.at].size();
            list.arrange((w * 0.86, h * 0.80));
            self.open(Action::SwitchTo(0), Content::Switch(list, Vec::new()), Anchor::Middle)?;
            self.take_pictures();
        }
        Ok(())
    }

    fn take_pictures(&mut self) {
        let Some(Popup { surface, content: Content::Switch(list, thumbs), .. }) = &mut self.popup else { return };
        let k = surface.scale;
        let of = |c: &Card| {
            let p = c.picture();
            let at = |v: f32| (v * k).round() as i32;
            let r = RECT { left: at(p.x), top: at(p.y), right: at(p.right()), bottom: at(p.bottom()) };
            Thumb::new(surface.hwnd, HWND(c.hwnd as _), r)
        };
        *thumbs = list.cards.iter().filter(|c| !c.minimized).filter_map(of).collect();
    }

    /// Asks a window of the list to close. It may have something to say first: its card stays until it is gone.
    pub(super) fn close_card(&mut self, h: isize) {
        let Some(c) = self.switcher().and_then(|s| s.cards.iter_mut().find(|c| c.hwnd == h)) else { return };
        if std::mem::replace(&mut c.leaving, true) {
            return;
        }
        apps::close(h);
        let now = Instant::now();
        if let Some(s) = &mut self.switching {
            s.look = Some((now + Duration::from_millis(40), now + Duration::from_secs(3)));
        }
    }

    /// Takes away the cards of the windows that have closed. `late`: those still there are not going to.
    fn closed_cards(&mut self, late: bool) -> Result<()> {
        let Some(s) = self.switcher() else { return Ok(()) };
        let gone = |c: &Card| {
            let h = HWND(c.hwnd as _);
            c.leaving && !unsafe { IsWindow(Some(h)).as_bool() && IsWindowVisible(h).as_bool() }
        };
        let changed = s.forget(gone);
        if late {
            s.cards.iter_mut().for_each(|c| c.leaving = false);
        }
        let (empty, busy) = (s.cards.is_empty(), s.cards.iter().any(|c| c.leaving));
        if let Some(s) = self.switching.as_mut().filter(|_| !busy) {
            s.look = None;
        }
        if empty {
            self.switching = None;
            self.close_popup(true);
            return Ok(());
        }
        let Some(p) = self.popup.as_mut().filter(|_| changed) else { return Ok(()) };
        let Content::Switch(list, _) = &mut p.content else { return Ok(()) };
        let s = &self.screens[p.screen];
        let (w, h) = s.size();
        list.arrange((w * 0.86, h * 0.80));
        let at = [(w - list.size.0) * 0.5, (h - list.size.1) * 0.5];
        p.surface.place([s.at.rect.left + s.px(at[0]), s.at.rect.top + s.px(at[1]), s.px(list.size.0), s.px(list.size.1)])?;
        p.surface.dirty = true;
        self.take_pictures();
        Ok(())
    }

    /// Alt is up, and Windows has just told us so itself: whatever window we name now comes to the front.
    pub(super) fn finish_switch(&mut self) -> Result<()> {
        if self.switching.as_ref().is_none_or(|s| s.let_go.is_none()) {
            return Ok(());
        }
        let to = self.switcher().and_then(|s| Some(s.cards.get(s.at)?.hwnd));
        self.switching = None;
        // First the window, then ours away: the other way round, Windows would choose the next one itself.
        if let Some(h) = to {
            apps::focus(h);
        }
        self.close_popup(false);
        Ok(())
    }

    pub(super) fn switch_to(&mut self, i: usize) -> Result<()> {
        if let Some(s) = self.switcher() {
            s.at = i;
        }
        if let Some(s) = &mut self.switching {
            s.let_go = Some(Instant::now());
        }
        self.finish_switch()
    }
}
