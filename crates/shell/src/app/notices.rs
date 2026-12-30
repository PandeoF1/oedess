//! Notifications: bubbles below the bar instead of those of Windows, and the list of those that wait.

use super::*;
use crate::sys::notices;
use crate::views::notices::{self as view, Bubble};

/// In case Windows no longer tells.
const ANYWAY: Duration = Duration::from_secs(5 * 60);
/// A call may ring among messages that keep coming: the bubbles of Windows are never out of sight for longer.
const HIDDEN: Duration = Duration::from_secs(15);

#[derive(Default)]
pub(super) struct Notices {
    watch: Option<notices::Watch>,
    reading: Option<Receiver<std::result::Result<Vec<Notice>, String>>>,
    /// Something came while reading.
    again: bool,
    /// Those that were there at the last look. Nothing yet: whatever is found is old.
    known: Option<Vec<u32>>,
    pub next: Option<Instant>,
    /// The bubbles of Windows are invisible until then.
    pub veiled: Option<Instant>,
    /// Since when, with a bubble of theirs behind all along.
    since: Option<Instant>,
}

/// Those on display, on the main screen.
pub(super) struct Bubbles {
    pub surface: Surface,
    pub screen: usize,
    pub list: Vec<Bubble>,
    /// When each has been there long enough, by the number of its notification.
    until: HashMap<u32, Instant>,
}

impl App {
    /// Listens, or stops, as the settings say.
    pub(super) fn watch_notices(&mut self) {
        let b = &self.cfg.bar;
        let listed = b.enabled && [&b.left, &b.center, &b.right].iter().any(|l| l.contains(&Module::Notices));
        let wanted = listed || self.cfg.notifications.bubbles;
        if !self.cfg.notifications.bubbles {
            self.unveil();
            self.bubbles = None;
        }
        if wanted == self.notices.next.is_some() {
            return;
        }
        self.unveil();
        self.notices = Notices::default();
        self.model.notices.clear();
        if wanted {
            self.notices.watch = notices::Watch::start(self.ctl, WM_NOTICES);
            if self.notices.watch.is_none() {
                crate::log("notifications: Windows does not tell when one comes");
            }
            self.notices.next = Some(Instant::now());
        }
    }

    pub(super) fn unveil(&mut self) {
        if self.notices.veiled.take().is_some() {
            notices::veil(false);
        }
    }

    /// Windows has something new, or something less.
    pub(super) fn notice_heard(&mut self) {
        // One of theirs that is still there waits for an answer: a call, an alarm. It stays in sight.
        let waits = self.notices.veiled.is_none() && notices::staged();
        // Nor is there anything to show instead of theirs before the first look, or without being allowed one.
        let able = self.notices.known.is_some() && !self.model.notices_denied;
        if self.cfg.notifications.bubbles && able && !waits && notices::welcome(self.cfg.notifications.games) {
            // Before it comes on display, which takes longer than reading what it says. It is not hidden for good: with the time
            // they are given, only those that wait for an answer are still there.
            let now = Instant::now();
            let since = self.notices.since.filter(|_| self.notices.veiled.is_some() && notices::staged()).unwrap_or(now);
            notices::veil(true);
            let long = Duration::from_secs(notices::duration() as u64) + Duration::from_millis(2500);
            self.notices.since = Some(since);
            self.notices.veiled = Some((now + long).min(since + HIDDEN.max(long)));
        }
        self.read_notices();
    }

    pub(super) fn read_notices(&mut self) {
        self.notices.next = Some(Instant::now() + ANYWAY);
        if self.notices.reading.is_some() {
            self.notices.again = true;
        } else {
            self.notices.reading = Some(notices::read(self.ctl, WM_NOTICES));
        }
    }

    pub(super) fn notices_came(&mut self) -> Result<()> {
        let Some(answer) = self.notices.reading.as_ref().and_then(|r| r.try_recv().ok()) else { return Ok(()) };
        self.notices.reading = None;
        if std::mem::take(&mut self.notices.again) {
            self.read_notices();
        }
        let mut list = match answer {
            Ok(l) => l,
            Err(why) => {
                if !std::mem::replace(&mut self.model.notices_denied, true) {
                    crate::log(&format!("notifications: Windows does not let us read them: {why}"));
                    self.redraw_settings();
                }
                self.unveil();
                return Ok(());
            }
        };
        self.model.notices_denied = false;
        let known = self.notices.known.replace(list.iter().map(|n| n.id).collect());
        let mut jobs = Vec::new();
        for n in &mut list {
            n.icon = *self.icons.entry(n.target.clone()).or_insert_with(|| {
                jobs.push(Job::Icon { key: n.target.clone(), target: n.target.clone() });
                None
            });
        }
        self.load(jobs);
        let fresh: Vec<Notice> = match known {
            Some(k) => list.iter().filter(|n| !k.contains(&n.id) && n.age < 2).cloned().collect(),
            None => Vec::new(),
        };
        let same = self.model.notices.iter().map(|n| n.id).eq(list.iter().map(|n| n.id));
        self.model.notices = list;
        if !same {
            self.redraw_bar();
        }
        if self.panel() == Some(PanelKind::Notices) {
            self.fit_popup()?;
        }
        // Read elsewhere, or taken back by the program that sent it.
        let ours = |id: u32| matches!(id, update::READY | update::DONE | goings::RUNG);
        let there = |id: u32| ours(id) || self.model.notices.iter().any(|n| n.id == id);
        let shown = self.bubbles.iter().flat_map(|b| &b.list).map(|b| b.notice.id);
        let gone: Vec<u32> = shown.filter(|id| !there(*id)).collect();
        gone.into_iter().for_each(|id| self.close_bubble(id));
        if self.cfg.notifications.bubbles && notices::welcome(self.cfg.notifications.games) {
            // The latest ends up on top.
            for n in fresh.into_iter().rev().filter(|n| notices::may_show(&n.target)) {
                self.show_bubble(n)?;
            }
        }
        Ok(())
    }

    pub(super) fn show_bubble(&mut self, n: Notice) -> Result<()> {
        let screen = self.screens.iter().position(|s| s.at.primary).unwrap_or(0);
        let Some(s) = self.screens.get(screen) else { return Ok(()) };
        let k = s.at.scale;
        let id = n.id;
        let one = Bubble::new(&mut crate::gfx::Draw::new(&self.p.gfx, &mut self.p.atlas, &self.p.icons, k), n);
        let shown = self.bubbles.is_some();
        if !shown {
            let at = self.bubble_place(screen, &[]);
            let surface = Surface::new(&self.p.gfx, &self.comp, S::Notices.get(self.lang), Level::Fixture, at, k)?;
            surface.exclude_from_capture(self.hidden);
            self.bubbles = Some(Bubbles { surface, screen, list: Vec::new(), until: HashMap::new() });
        }
        let Some(b) = &mut self.bubbles else { return Ok(()) };
        b.list.insert(0, one);
        // One may be in the next room.
        let long = if id == goings::RUNG { 60 } else { notices::duration() as u64 + 1 };
        b.until.insert(id, Instant::now() + Duration::from_secs(long));
        b.list.iter_mut().filter(|b| !b.leaving()).skip(view::BUBBLES).for_each(Bubble::close);
        self.fit_bubbles()?;
        self.covered();
        if !shown {
            self.frame()?;
            if let Some(b) = &mut self.bubbles {
                b.surface.show(false);
            }
        }
        Ok(())
    }

    fn bubble_place(&self, screen: usize, list: &[Bubble]) -> [i32; 4] {
        let s = &self.screens[screen];
        let (w, h) = view::size(list);
        let bar = if s.bar.is_some() { self.theme.bar_height + self.theme.bar_margin + 6.0 } else { 8.0 };
        let (w, h) = (s.px(w), s.px(h));
        [s.at.rect.right - w + s.px(MARGIN - 8.0), s.at.rect.top + s.px(bar - MARGIN), w, h]
    }

    fn fit_bubbles(&mut self) -> Result<()> {
        let Some(b) = &self.bubbles else { return Ok(()) };
        let at = self.bubble_place(b.screen, &b.list);
        if let Some(b) = &mut self.bubbles {
            b.surface.place(at)?;
            b.surface.clip(view::solid(&b.list));
            b.surface.dirty = true;
        }
        Ok(())
    }

    fn close_bubble(&mut self, id: u32) {
        if let Some(b) = &mut self.bubbles {
            b.list.iter_mut().filter(|b| b.notice.id == id).for_each(Bubble::close);
            b.surface.dirty = true;
        }
    }

    /// When the next of them has been there long enough. Not while the pointer is on them.
    pub(super) fn bubbles_next(&self) -> Option<Instant> {
        let b = self.bubbles.as_ref()?;
        if b.list.iter().any(Bubble::gone) {
            return Some(Instant::now());
        }
        if b.surface.input.pointer.is_some() {
            return None;
        }
        b.list.iter().filter(|b| !b.leaving()).filter_map(|o| b.until.get(&o.notice.id)).min().copied()
    }

    pub(super) fn notice_timers(&mut self) -> Result<()> {
        let now = Instant::now();
        if self.notices.next.is_some_and(|t| t <= now) {
            self.read_notices();
        }
        if self.notices.veiled.is_some_and(|t| t <= now) {
            self.unveil();
        }
        if let Some(b) = &mut self.bubbles {
            if b.surface.input.pointer.is_some() {
                // Time to read on, once the pointer has left.
                let long = now + Duration::from_secs(2);
                b.until.values_mut().for_each(|t| *t = (*t).max(long));
            } else {
                let until = &b.until;
                for o in b.list.iter_mut().filter(|o| !o.leaving() && until.get(&o.notice.id).is_none_or(|t| *t <= now)) {
                    o.close();
                    b.surface.dirty = true;
                }
            }
        }
        self.bubbles_gone()
    }

    /// Lets go of those that have left, after they were drawn for the last time.
    fn bubbles_gone(&mut self) -> Result<()> {
        let Some(b) = self.bubbles.as_mut().filter(|b| b.list.iter().any(Bubble::gone)) else { return Ok(()) };
        b.list.retain(|b| !b.gone());
        let left = &b.list;
        b.until.retain(|id, _| left.iter().any(|b| b.notice.id == *id));
        if b.list.is_empty() {
            self.bubbles = None;
            self.covered();
            return Ok(());
        }
        self.fit_bubbles()
    }

    pub(super) fn notice(&mut self, op: NoticeOp) -> Result<()> {
        if let NoticeOp::Open(id @ goings::RUNG) | NoticeOp::Drop(id @ goings::RUNG) = op {
            self.hush();
            self.close_bubble(id);
            return Ok(());
        }
        if let NoticeOp::Open(id @ (update::READY | update::DONE)) | NoticeOp::Drop(id @ (update::READY | update::DONE)) = op {
            self.close_bubble(id);
            match op {
                NoticeOp::Open(update::READY) => self.install_update(),
                NoticeOp::Open(_) => apps::open(crate::sys::update::PAGE),
                _ => {}
            }
            return Ok(());
        }
        let ids = match op {
            NoticeOp::Open(id) | NoticeOp::Drop(id) => vec![id],
            NoticeOp::Clear => self.model.notices.iter().map(|n| n.id).collect(),
        };
        let bubble = self.bubbles.iter().flat_map(|b| &b.list).map(|b| &b.notice);
        let target = bubble.chain(&self.model.notices).find(|n| ids.contains(&n.id)).map(|n| n.target.clone());
        ids.iter().for_each(|id| self.close_bubble(*id));
        self.model.notices.retain(|n| !ids.contains(&n.id));
        self.redraw_bar();
        notices::remove(ids);
        match (op, target) {
            (NoticeOp::Open(_), Some(t)) => {
                self.close_popup(false);
                // A classic program is known by its executable.
                let key = apps::resolve(&t).map(|p| p.key);
                match self.wins.iter().find(|w| w.key == t || Some(&w.key) == key.as_ref()) {
                    Some(w) => apps::focus(w.hwnd),
                    None => apps::open(&t),
                }
            }
            _ if self.panel() == Some(PanelKind::Notices) => {
                if self.model.notices.is_empty() {
                    self.close_popup(true);
                } else {
                    self.fit_popup()?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}
