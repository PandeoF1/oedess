//! What goes on beside the dock: a timer, a call.

use std::time::SystemTime;

use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_LOOP, SND_NODEFAULT};

use super::*;
use crate::sys::call::{self, Caller};
use crate::sys::{local_dir, quiet};

/// The bubble that says that time is up. See `update::READY`.
pub(super) const RUNG: u32 = u32::MAX - 2;
/// How long it rings, and how long after the end that is still worth it.
const RINGS: Duration = Duration::from_secs(20);
const LATE: u64 = 10 * 60 * 1000;
/// A program takes the microphone first, and starts to listen a little later.
const LOOKS: [u64; 4] = [300, 1000, 2500, 6000];

fn now() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn timer_file() -> PathBuf {
    local_dir().join("timer.txt")
}

#[derive(Default)]
pub(super) struct Goings {
    timer: Option<Timer>,
    rings: Option<Instant>,
    /// Somebody watches the microphone for us.
    watched: bool,
    call: Option<Caller>,
    mouth: Option<Voice>,
    /// When to look for a call, and how many times that was done.
    look: Option<(Instant, usize)>,
}

impl App {
    /// Follows the settings, and takes up the timer that was running.
    pub(super) fn watch_goings(&mut self) {
        if self.goings.timer.is_none() && !self.goings.watched {
            self.goings.timer = std::fs::read_to_string(timer_file()).ok().and_then(|s| Timer::read(&s));
        }
        let wanted = self.cfg.notifications.calls;
        if wanted && !self.goings.watched {
            // For as long as we run. Without the setting, nobody listens to what it says.
            self.goings.watched = true;
            call::watch(self.ctl, WM_MIC);
            self.mic_changed();
        } else if wanted != self.goings.call.is_some() && self.goings.watched {
            self.mic_changed();
        }
    }

    /// Whether what counts the seconds can be seen.
    fn counted(&self) -> bool {
        let bar = self.model.bar.counts && self.screens.iter().any(|s| s.bar.is_some() && !s.fullscreen);
        let panel = matches!(self.panel(), Some(PanelKind::Timer | PanelKind::Call | PanelKind::Media));
        bar || panel || self.screens.iter().any(Screen::dock_seen)
    }

    pub(super) fn goings_next(&self) -> Option<Instant> {
        let g = &self.goings;
        let from = Instant::now();
        let seen = self.counted();
        let end = g.timer.and_then(|t| {
            let ms = now();
            if seen { t.next(ms) } else { t.next(ms).map(|_| t.left(ms).saturating_sub(1) as u64 * 1000 + t.next(ms).unwrap_or(0)) }
        });
        let end = end.map(|ms| from + Duration::from_millis(ms));
        let second = self.model.call.as_ref().filter(|_| seen).map(|c| {
            let lasted = c.since.elapsed();
            from + Duration::from_millis(1001 - lasted.subsec_millis() as u64)
        });
        [end, second, g.rings, g.look.map(|l| l.0)].into_iter().flatten().min()
    }

    pub(super) fn goings_timers(&mut self) -> Result<()> {
        let at = Instant::now();
        if self.goings.rings.is_some_and(|t| t <= at) {
            self.hush();
        }
        if let Some((_, n)) = self.goings.look.filter(|l| l.0 <= at) {
            self.goings.look = LOOKS.get(n).map(|ms| (at + Duration::from_millis(*ms), n + 1));
            self.find_call();
        }
        let ms = now();
        if let Some(late) = self.goings.timer.and_then(|t| t.late(ms)) {
            let total = self.goings.timer.take().map_or(0, |t| t.total);
            self.keep_timer();
            // It may have ended while the computer was off.
            if late < LATE {
                self.ring(total)?;
            }
        }
        let shown = self.goings.timer.map(|t| Ticking { left: t.left(ms), total: t.total, runs: t.runs() });
        let lasted = self.model.call.as_ref().map(Call::lasted);
        if shown != self.model.timer || lasted != self.lasted {
            let came = shown.is_some() != self.model.timer.is_some();
            (self.model.timer, self.lasted) = (shown, lasted);
            self.redraw_dock();
            if self.model.bar.counts {
                self.redraw_bar();
            }
            if self.panel() == Some(PanelKind::Media) {
                // It has a line of its own there.
                if came { self.fit_popup()? } else { self.redraw_popup() }
            }
            if matches!(self.panel(), Some(PanelKind::Timer | PanelKind::Call)) {
                self.redraw_popup();
            }
        }
        Ok(())
    }

    fn keep_timer(&self) {
        let _ = match &self.goings.timer {
            Some(t) => std::fs::create_dir_all(local_dir()).and_then(|_| std::fs::write(timer_file(), t.write())),
            None => std::fs::remove_file(timer_file()),
        };
    }

    pub(super) fn tick(&mut self, op: Tick) -> Result<()> {
        let ms = now();
        match (op, &mut self.goings.timer) {
            (Tick::Aim(up), _) => {
                self.model.aim = timer::step(self.model.aim, up);
                self.redraw_popup();
                return Ok(());
            }
            (Tick::Start(s), t) => *t = Some(Timer::start(s, ms)),
            (Tick::Toggle, Some(t)) => t.toggle(ms),
            (Tick::Minute, Some(t)) => t.add(60, ms),
            (_, t) => *t = None,
        }
        self.keep_timer();
        if self.panel() == Some(PanelKind::Launcher) {
            self.close_popup(true);
        }
        Ok(())
    }

    fn ring(&mut self, total: u32) -> Result<()> {
        let title = S::TimerDone.get(self.lang).to_owned();
        let text = S::TimerDoneText.get(self.lang).replace("{}", &timer::say(total));
        self.show_bubble(Notice { id: RUNG, target: String::new(), app: "Œdess".into(), title, text, age: 0, icon: None })?;
        let windows = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        let sound = HSTRING::from(format!("{windows}\\Media\\Alarm01.wav"));
        let _ = unsafe { PlaySoundW(&sound, None, SND_FILENAME | SND_ASYNC | SND_LOOP | SND_NODEFAULT) };
        self.goings.rings = Some(Instant::now() + RINGS);
        Ok(())
    }

    pub(super) fn hush(&mut self) {
        if self.goings.rings.take().is_some() {
            let _ = unsafe { PlaySoundW(None, None, SND_ASYNC) };
        }
    }

    /// Something of ours goes on that a new version would interrupt.
    pub(super) fn going(&self) -> bool {
        self.goings.timer.is_some() || self.goings.call.is_some() || self.goings.rings.is_some()
    }

    /// Do not disturb, or do again. Windows may take its time.
    pub(super) fn turn_quiet(&mut self) {
        let c = &mut self.model.control;
        c.focus = c.focus.map(|f| !f);
        self.redraw_popup();
        std::thread::spawn(|| unsafe {
            let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let done = quiet::state().is_some_and(|on| quiet::set(!on));
            if com {
                CoUninitialize();
            }
            if !done {
                // Not the way it was: its settings are where to do it.
                commands::system(SystemOp::Notifications);
            }
        });
    }

    // --------------------------------------------------------------------------------------------------------------- calls

    /// A program has taken the microphone, or let it go.
    pub(super) fn mic_changed(&mut self) {
        self.goings.look = Some((Instant::now(), 0));
    }

    fn find_call(&mut self) {
        let found = self.audio.as_ref().filter(|_| self.cfg.notifications.calls).and_then(call::now);
        let same = matches!((&found, &self.goings.call), (Some(a), Some(b)) if a.exe == b.exe);
        if !same && let Some(old) = self.goings.call.take() {
            self.give_back(&old);
            self.model.call = None;
        }
        let Some(mut c) = found else {
            self.goings.mouth = None;
            if self.panel() == Some(PanelKind::Call) {
                self.close_popup(true);
            }
            return;
        };
        if !same && c.ear.muted() && call::forgotten(&c.exe) {
            // Cut during the last one, that we have not seen the end of.
            c.ear.mute(false);
            call::remember(None);
        }
        // It looks for a moment as if it had only begun.
        if let Some(m) = self.model.call.as_ref().filter(|_| same) {
            c.since = m.since;
        }
        let key = c.exe.to_string_lossy().to_lowercase();
        let icon = self.icons.get(&key).copied().unwrap_or_else(|| {
            self.icons.insert(key.clone(), None);
            self.load(vec![Job::Icon { key: key.clone(), target: key.clone() }]);
            None
        });
        self.goings.mouth = self.audio.as_ref().and_then(|a| call::mouth(a, &c.exe));
        let volume = self.goings.mouth.as_ref().and_then(Voice::volume);
        self.model.call = Some(Call { app: c.name.into(), key, icon, since: c.since, muted: c.ear.muted(), volume });
        self.goings.call = Some(c);
        self.redraw_dock();
        self.redraw_popup();
    }

    /// Windows would remember that its microphone is cut the next time.
    fn give_back(&self, c: &Caller) {
        if call::forgotten(&c.exe) {
            c.ear.mute(false);
            if !c.ear.muted() {
                call::remember(None);
            }
        }
    }

    /// Before we leave.
    pub(super) fn end_goings(&mut self) {
        self.hush();
        if let Some(c) = self.goings.call.take() {
            self.give_back(&c);
        }
    }

    pub(super) fn call_op(&mut self, op: CallOp) {
        let Some(c) = &self.goings.call else { return };
        match op {
            CallOp::Mute(on) => {
                // Written down first: whatever happens to us, it will be given back.
                if on {
                    call::remember(Some(&c.exe));
                }
                c.ear.mute(on);
                let muted = c.ear.muted();
                if !muted {
                    call::remember(None);
                }
                if let Some(m) = &mut self.model.call {
                    m.muted = muted;
                }
                self.redraw_dock();
                self.redraw_popup();
            }
            CallOp::Show => {
                let key = c.exe.to_string_lossy().to_lowercase();
                self.close_popup(false);
                match self.wins.iter().find(|w| w.key.eq_ignore_ascii_case(&key)) {
                    Some(w) => apps::focus(w.hwnd),
                    // In the tray: started again, it comes out of there.
                    None => apps::open(&key),
                }
            }
        }
    }

    pub(super) fn call_volume(&mut self, v: f32) {
        let v = v.clamp(0.0, 1.0);
        if let (Some(voice), Some(c)) = (&self.goings.mouth, &mut self.model.call) {
            voice.set(v);
            c.volume = Some(v);
        }
        self.redraw_popup();
    }

    // --------------------------------------------------------------------------------------------- the round buttons

    pub(super) fn tile_op(&mut self, op: TileOp) -> Result<()> {
        match op {
            TileOp::Edit(on) => self.model.arranging = on,
            TileOp::Take(t) => self.model.tiles.retain(|x| *x != t),
            TileOp::Add(t) if !self.model.tiles.contains(&t) => self.model.tiles.push(t),
            TileOp::Add(_) => {}
        }
        if !matches!(op, TileOp::Edit(_)) {
            self.save_tiles();
        }
        self.fit_popup()
    }

    pub(super) fn save_tiles(&mut self) {
        let list: toml_edit::Array = self.model.tiles.iter().map(|t| t.key()).collect();
        self.edit(|src| config::edit(src, "control.tiles", Some(list.clone().into())));
    }

    /// The one in the hand takes the place of the one below it.
    pub(super) fn carry_tile(&mut self, h: isize, at: (f32, f32)) {
        let Some(t) = self.model.held else { return };
        let under = |n: &&Node| n.rect.contains(at.0, at.1);
        let other = self.surface(h).and_then(|s| match s.nodes.iter().find(under)?.action {
            Some(Action::Tiles(TileOp::Take(o))) => Some(o),
            _ => None,
        });
        let l = &mut self.model.tiles;
        let place = |l: &[Switch], t| l.iter().position(|x| *x == t);
        if let (Some(from), Some(to)) = (place(l, t), other.and_then(|o| place(l, o)))
            && from != to
        {
            let t = l.remove(from);
            l.insert(to, t);
        }
        self.redraw_popup();
    }
}
