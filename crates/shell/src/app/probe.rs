//! The window that shows what oedess is doing. See `views::probe`.

use oedess_core::text::{bytes, duration};

use super::*;
use crate::sys::own::{self, Cost};
use crate::views::probe::Section;

/// What happened since the last look. Counted all the time, for next to nothing.
#[derive(Default)]
pub struct Counts {
    pub frames: u32,
    /// Seconds spent drawing them, in all and at worst.
    pub busy: f32,
    pub worst: f32,
    pub captures: u32,
}

pub struct Probe {
    pub at: Instant,
    seen: Instant,
    cost: Cost,
}

impl App {
    pub(super) fn open_probe(&mut self) -> Result<()> {
        if let Some((s, v)) = &mut self.probe {
            v.reveal = Reveal::done();
            let _ = unsafe { SetForegroundWindow(s.hwnd) };
            return Ok(());
        }
        let now = Instant::now();
        self.read_about();
        self.probed = Some(Probe { at: now + Duration::from_secs(1), seen: now, cost: own::cost() });
        self.counts = Counts::default();
        let v = ProbeView { sections: self.look_at_ourselves(None), ..Default::default() };
        let size = v.size();
        // Out of the way: in the corner, below the bar.
        let on = &self.screens[self.at.min(self.screens.len() - 1)];
        let (k, r) = (on.at.scale, on.at.rect);
        let (w, h) = ((size.0 * k) as i32, (size.1 * k) as i32);
        let top = r.top + ((self.theme.bar_height + self.theme.bar_margin) * k) as i32;
        let s = Surface::new(&self.p.gfx, &self.comp, S::Probe.get(self.lang), Level::Window, [r.right - w, top, w, h], k)?;
        let _ = unsafe { SetWindowPos(s.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
        s.exclude_from_capture(self.hidden);
        self.probe = Some((s, v));
        self.covered();
        self.frame()?;
        if let Some((s, _)) = &mut self.probe {
            s.show(true);
        }
        Ok(())
    }

    /// Once a second while it is open.
    pub(super) fn probe_again(&mut self) -> Result<()> {
        let now = Instant::now();
        let Some(p) = self.probed.as_mut().filter(|p| p.at <= now) else { return Ok(()) };
        p.at = now + Duration::from_secs(1);
        let cost = own::cost();
        let seconds = (now - p.seen).as_secs_f32().max(0.01);
        let spent = cost.spent.saturating_sub(p.cost.spent) as f32 / 1e7 / seconds;
        (p.seen, p.cost) = (now, cost);
        let sections = self.look_at_ourselves(Some((seconds, spent)));
        self.counts = Counts::default();
        if let Some((s, v)) = &mut self.probe {
            v.sections = sections;
            s.dirty = true;
            let (w, h) = v.size();
            let size = ((w * s.scale) as i32, (h * s.scale) as i32);
            // A monitor came or went.
            if (s.px.0 as i32, s.px.1 as i32) != size {
                s.place([s.pos.0, s.pos.1, size.0, size.1])?;
            }
        }
        Ok(())
    }

    /// `lately`: how many seconds the counts cover, and the processor time they took.
    fn look_at_ourselves(&self, lately: Option<(f32, f32)>) -> Vec<Section> {
        let l = self.lang;
        let fr = l == Lang::Fr;
        let say = |en: &'static str, french: &'static str| (if fr { french } else { en }).to_owned();
        let decimal = |v: f32, n: usize| {
            let s = format!("{v:.n$}");
            if fr { s.replace('.', ",") } else { s }
        };
        let cost = own::cost();
        let c = &self.counts;
        let wait = || "…".to_owned();
        let mut out: Vec<Section> = vec![(
            S::Program,
            vec![
                (say("Version", "Version"), format!("{} ({})", env!("CARGO_PKG_VERSION"), env!("OEDESS_COMMIT"))),
                (say("Running for", "Lancé depuis"), duration(cost.age / 60, l)),
                (say("Windows", "Windows"), self.model.about.windows.clone()),
            ],
        )];

        let frames = match lately {
            None => vec![(say("Frames drawn", "Images dessinées"), wait()), (say("Time per frame", "Temps par image"), wait())],
            Some((seconds, _)) => {
                let mean = if c.frames > 0 { c.busy / c.frames as f32 * 1e3 } else { 0.0 };
                let time = format!("{} ms ({} {} ms)", decimal(mean, 1), say("at worst", "au pire"), decimal(c.worst * 1e3, 1));
                let still = say("none: nothing moves", "aucune : rien ne bouge");
                vec![
                    (
                        say("Frames drawn", "Images dessinées"),
                        if c.frames == 0 { still } else { format!("{:.0} / s", c.frames as f32 / seconds) },
                    ),
                    (say("Time per frame", "Temps par image"), if c.frames == 0 { "–".into() } else { time }),
                ]
            }
        };
        out.push((S::Drawing, frames));
        let live = self.screens.iter().filter(|s| s.live_picture.is_some()).count();
        let glass = match self.cfg.glass.mode {
            GlassMode::Live if !self.may_live() => say("live, resting", "en direct, au repos"),
            GlassMode::Live => format!("{} ({live}/{})", say("live", "en direct"), self.screens.len()),
            GlassMode::Hybrid => say("wallpaper only", "fond d’écran seul"),
            GlassMode::Solid => say("opaque", "opaque"),
        };
        let taken = lately.map_or(wait(), |(s, _)| format!("{:.0} / s", c.captures as f32 / s));
        let drawing = &mut out[1].1;
        drawing.push((say("Glass", "Verre"), glass));
        drawing.push((say("Pictures of the screen", "Copies de l’écran"), taken));
        drawing.push((
            say("Drawn by", "Dessiné par"),
            if self.p.gfx.software { say("the processor", "le processeur") } else { self.p.gfx.name.clone() },
        ));

        let processors = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
        let cpu = lately.map_or(wait(), |(_, spent)| {
            format!("{} % ({} {} %)", decimal(spent * 100.0 / processors, 2), say("of one core:", "d’un cœur :"), decimal(spent * 100.0, 1))
        });
        let mut costs = vec![
            (say("Memory", "Mémoire"), format!("{} ({} {})", bytes(cost.memory, l), bytes(cost.reserved, l), say("reserved", "réservés"))),
            (say("Processor", "Processeur"), cpu),
        ];
        costs.extend(self.p.gfx.memory_used().map(|b| (say("Graphics memory", "Mémoire graphique"), bytes(b, l))));
        costs.push((
            say("Handles · GDI · windows", "Descripteurs · GDI · fenêtres"),
            format!("{} · {} · {}", cost.handles, cost.drawing, cost.windows),
        ));
        let source = heat::processor().map_or(say("nobody reads it", "personne ne la lit"), |(t, who)| format!("{t:.0} °C ({who})"));
        costs.push((say("Processor temperature", "Température du processeur"), source));
        out.push((S::Resources, costs));

        let screens = self.screens.iter().enumerate().map(|(i, s)| {
            let (w, h) = s.size_px();
            let hertz = own::rate(s.at.monitor).map_or(String::new(), |r| format!(" · {r} Hz"));
            let name = if s.at.primary { say("Main", "Principal") } else { format!("{} {}", S::Screen.get(l), i + 1) };
            (name, format!("{w} × {h}{hertz} · {:.0} %", s.at.scale * 100.0))
        });
        out.push((S::ScreensLabel, screens.collect()));
        out
    }

    pub(super) fn copy_probe(&self) {
        if let Some((_, v)) = &self.probe {
            clipboard::set_text(self.ctl, &v.text(self.lang));
        }
    }
}
