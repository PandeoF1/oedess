//! Keeping up to date: when to ask, when to put the new version in place, and what to say about it.

use oedess_core::update::{self as core, Copy, Version};

use super::*;
use crate::sys::update::{self, Answer};

/// After the start, which has enough to do, then once a day, or sooner when nobody has answered.
const SOON: Duration = Duration::from_secs(2 * 60);
const DAILY: Duration = Duration::from_secs(24 * 3600);
const AGAIN: Duration = Duration::from_secs(3600);
/// Nobody is there any more. Looked at once a minute, and only with something to put in place.
const AWAY: Duration = Duration::from_secs(10 * 60);
const MINUTE: Duration = Duration::from_secs(60);
/// The bubbles that speak of it, among the notifications of others.
pub(super) const READY: u32 = u32::MAX;
pub(super) const DONE: u32 = u32::MAX - 1;

#[derive(Default)]
pub(super) struct Updates {
    copy: Option<Copy>,
    pub next: Option<Instant>,
    job: Option<Receiver<Answer>>,
    pub ready: Option<(Version, PathBuf)>,
    /// When to see whether the user has gone.
    pub away: Option<Instant>,
    /// It was tried once and did not come through: the next time is for the user to decide.
    missed: Option<Version>,
    /// What the user has been told about.
    told: Option<Version>,
    /// The bubble that says it has arrived, once there is a screen to say it on.
    pub arrived: Option<Instant>,
}

impl App {
    /// Follows the settings.
    pub(super) fn watch_updates(&mut self) {
        let u = &mut self.updates;
        if u.next.is_none() && u.job.is_none() && u.copy.is_none() && self.model.update == Update::Unknown {
            u.copy = update::copy();
            if u.copy.is_none() {
                self.model.update = Update::Built;
            }
            match update::arrived() {
                Some((_, true)) => u.arrived = Some(Instant::now() + Duration::from_secs(4)),
                Some((v, false)) => {
                    crate::log(&format!("version {} did not get in place", core::name(v)));
                    u.missed = Some(v);
                }
                None => {}
            }
        }
        let on = u.copy.is_some() && self.cfg.updates.mode != Upgrade::Off;
        match (on, u.next) {
            (true, None) if u.job.is_none() => u.next = Some(Instant::now() + SOON),
            (false, _) => u.next = None,
            _ => {}
        }
        self.updates.away = (self.cfg.updates.mode == Upgrade::Auto && self.ripe()).then(|| Instant::now() + MINUTE);
    }

    /// There is a version to put in place that has not failed before.
    fn ripe(&self) -> bool {
        self.updates.ready.as_ref().is_some_and(|r| Some(r.0) != self.updates.missed)
    }

    pub(super) fn look_for_update(&mut self) -> Result<()> {
        self.open_settings()?;
        self.act(Action::Tab(Tab::Updates))?;
        self.ask_for_update();
        Ok(())
    }

    fn ask_for_update(&mut self) {
        let u = &mut self.updates;
        u.next = None;
        let Some(copy) = u.copy.filter(|_| u.job.is_none()) else { return };
        u.job = Some(update::look(copy, self.ctl, WM_UPDATE));
        if u.ready.is_none() {
            self.model.update = Update::Looking;
            self.redraw_settings();
        }
    }

    pub(super) fn update_came(&mut self) -> Result<()> {
        let Some(answer) = self.updates.job.as_ref().and_then(|r| r.try_recv().ok()) else { return Ok(()) };
        self.updates.job = None;
        let wait = if matches!(answer, Answer::Silent | Answer::Broken(_)) { AGAIN } else { DAILY };
        let u = &mut self.updates;
        self.model.update = match answer {
            Answer::Latest => Update::Latest,
            // What is here is still good.
            Answer::Silent | Answer::Broken(_) if u.ready.is_some() => self.model.update.clone(),
            Answer::Silent => Update::Silent,
            Answer::Broken(r) => Update::Broken(core::name(r.version)),
            Answer::Ready(r, file) => {
                u.ready = Some((r.version, file));
                let name = core::name(r.version);
                if u.missed == Some(r.version) { Update::Missed(name) } else { Update::Ready(name) }
            }
        };
        self.updates.next = (self.cfg.updates.mode != Upgrade::Off).then(|| Instant::now() + wait);
        self.watch_updates();
        self.redraw_settings();
        let new = self.updates.ready.as_ref().map(|r| r.0);
        if self.cfg.updates.mode == Upgrade::Notify && new.is_some() && self.updates.told != new {
            self.updates.told = new;
            self.say(READY, S::UpdateReady, S::UpdateReadyText, new.unwrap_or_default())?;
        }
        Ok(())
    }

    /// A bubble of our own.
    fn say(&mut self, id: u32, title: S, text: S, v: Version) -> Result<()> {
        let title = title.get(self.lang).replace("{}", &core::name(v));
        let text = text.get(self.lang).into();
        self.show_bubble(Notice { id, target: String::new(), app: "Œdess".into(), title, text, age: 0, icon: None })
    }

    pub(super) fn update_timers(&mut self) -> Result<()> {
        let now = Instant::now();
        let due = |t: Option<Instant>| t.is_some_and(|t| t <= now);
        if due(self.updates.next) {
            self.ask_for_update();
        }
        if due(self.updates.arrived) {
            self.updates.arrived = None;
            self.say(DONE, S::UpdateDone, S::UpdateDoneText, update::now())?;
        }
        if due(self.updates.away) {
            self.updates.away = Some(now + MINUTE);
            // Nor in the middle of a film.
            let busy = self.popup.is_some() || self.settings.is_some() || self.screens.iter().any(|s| s.fullscreen);
            if !busy && update::idle() >= AWAY {
                self.install_update();
            }
        }
        Ok(())
    }

    /// Another program takes over from here, and asks this one to leave.
    pub(super) fn install_update(&mut self) {
        let (Some(copy), Some((v, file))) = (self.updates.copy, &self.updates.ready) else { return };
        self.updates.away = None;
        if let Err(e) = update::start(copy, *v, file) {
            crate::log(&format!("putting version {} in place: {e}", core::name(*v)));
            self.model.update = Update::Missed(core::name(*v));
            self.updates.missed = Some(*v);
            self.redraw_settings();
        }
    }
}
