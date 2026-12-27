//! Turning monitors off and on. One always stays lit.

use super::*;
use crate::model::{Display, Lit};
use crate::sys::displays::{self, Layout, Night};

#[derive(Default)]
pub struct Displays {
    /// Black windows, by device.
    nights: HashMap<String, Night>,
    /// How everything was before the first monitor left the desktop.
    whole: Option<Layout>,
    /// Windows is busy moving them: what it says meanwhile means nothing.
    busy: bool,
    /// What was asked for in the meantime.
    again: bool,
}

impl App {
    /// Matches the list with the monitors that are there, and those we have sent away.
    pub(super) fn read_displays(&mut self) {
        if self.displays.busy {
            return;
        }
        let mut now: Vec<Display> = self
            .screens
            .iter()
            .map(|s| {
                let (device, r) = (displays::device(s.at.monitor), s.at.rect);
                let state = if self.displays.nights.contains_key(&device) { Lit::Black } else { Lit::On };
                let place = [r.left, r.top, r.right, r.bottom].map(|v| v as f32);
                Display { device, place, state }
            })
            .collect();
        if self.displays.whole.is_some() {
            // Where they were before the others moved. One that Windows has brought back by itself is lit again.
            for d in &self.model.displays {
                match now.iter_mut().find(|n| n.device == d.device) {
                    Some(n) => n.place = d.place,
                    None if d.state == Lit::Off => now.push(d.clone()),
                    None => {}
                }
            }
            if now.iter().all(|d| d.state != Lit::Off) {
                self.displays.whole = None;
                displays::remember(false);
            }
        }
        now.sort_by(|a, b| (a.place[0], a.place[1]).partial_cmp(&(b.place[0], b.place[1])).unwrap_or(std::cmp::Ordering::Equal));
        self.model.displays = now;
        // The only one that was lit has been unplugged.
        if self.model.displays.iter().all(|d| d.state != Lit::On) {
            self.all_lit();
        }
        self.darken();
    }

    /// Puts the black windows where they belong, and takes away the others.
    fn darken(&mut self) {
        let black: Vec<&str> = self.model.displays.iter().filter(|d| d.state == Lit::Black).map(|d| d.device.as_str()).collect();
        self.displays.nights.retain(|k, _| black.contains(&k.as_str()));
        for s in &mut self.screens {
            let device = displays::device(s.at.monitor);
            let dark = black.contains(&device.as_str());
            if dark {
                match self.displays.nights.get(&device) {
                    Some(n) => n.cover(s.at.rect),
                    None => match Night::new(s.at.rect, self.ctl) {
                        Ok(n) => drop(self.displays.nights.insert(device, n)),
                        Err(e) => crate::log(&format!("a black screen: {e}")),
                    },
                }
            }
            if s.dark != dark {
                s.dark = dark;
                s.show_fixtures();
            }
        }
        self.redraw_popup();
    }

    /// Other windows may have come over the black ones.
    pub(super) fn keep_dark(&self) {
        for s in self.screens.iter().filter(|s| s.dark) {
            if let Some(n) = self.displays.nights.get(&displays::device(s.at.monitor)) {
                n.cover(s.at.rect);
            }
        }
    }

    pub(super) fn dawn(&mut self, h: usize) {
        if let Some(device) = self.displays.nights.iter().find(|n| n.1.is(h)).map(|n| n.0.clone()) {
            self.turn_display(&device);
        }
    }

    /// Off if it is lit, and the other way round.
    pub(super) fn turn_display(&mut self, device: &str) {
        let lit = self.model.displays.iter().filter(|d| d.state == Lit::On).count();
        let off = if self.cfg.displays.disable { Lit::Off } else { Lit::Black };
        let Some(d) = self.model.displays.iter_mut().find(|d| d.device == device) else { return };
        d.state = match d.state {
            Lit::On if lit < 2 => return,
            Lit::On => off,
            _ => Lit::On,
        };
        self.turn_all();
    }

    /// Everything but the monitor in use; or everything back if some are off.
    pub(super) fn turn_others(&mut self) {
        if self.model.displays.iter().any(|d| d.state != Lit::On) {
            self.all_lit();
        } else {
            let off = if self.cfg.displays.disable { Lit::Off } else { Lit::Black };
            let kept = self.screens.get(self.at).map(|s| displays::device(s.at.monitor)).unwrap_or_default();
            if self.model.displays.iter().any(|d| d.device == kept) {
                self.model.displays.iter_mut().filter(|d| d.device != kept).for_each(|d| d.state = off);
            }
        }
        self.turn_all();
    }

    fn all_lit(&mut self) {
        self.model.displays.iter_mut().for_each(|d| d.state = Lit::On);
    }

    fn turn_all(&mut self) {
        self.darken();
        let off: Vec<String> = self.model.displays.iter().filter(|d| d.state == Lit::Off).map(|d| d.device.clone()).collect();
        if off.is_empty() && self.displays.whole.is_none() {
            return;
        }
        if self.displays.busy {
            self.displays.again = true;
            return;
        }
        let whole = match self.displays.whole.clone().map_or_else(Layout::read, Ok) {
            Ok(l) => l,
            Err(e) => return self.not_turned(&e.to_string()),
        };
        // The outputs are counted from the whole: they keep their names there even when they are off.
        let Some(next) = (if off.is_empty() { Some(whole.clone()) } else { whole.without(&off) }) else {
            return self.not_turned("no monitor would be left");
        };
        self.displays.whole = Some(whole);
        displays::remember(true);
        self.displays.busy = true;
        let ctl = self.ctl.0 as usize;
        std::thread::spawn(move || {
            if let Err(e) = next.apply() {
                crate::log(&format!("turning a monitor off or on: {e}"));
            }
            let _ = unsafe { PostMessageW(Some(HWND(ctl as _)), WM_TURNED, WPARAM(0), LPARAM(0)) };
        });
    }

    fn not_turned(&mut self, why: &str) {
        crate::log(&format!("turning a monitor off or on: {why}"));
        self.model.displays.iter_mut().filter(|d| d.state == Lit::Off).for_each(|d| d.state = Lit::On);
        self.redraw_popup();
    }

    /// Windows is done moving the monitors.
    pub(super) fn displays_turned(&mut self) {
        self.displays.busy = false;
        if std::mem::take(&mut self.displays.again) {
            return self.turn_all();
        }
        // Our own list of screens may be a message behind.
        self.find_screens();
        self.read_displays();
    }

    /// On the way out: nobody would know how to light them again.
    pub(super) fn light_everything(&mut self) {
        self.displays.nights.clear();
        if let Some(l) = self.displays.whole.take() {
            if l.apply().is_ok() {
                displays::remember(false);
            } else {
                displays::give_back();
            }
        }
    }
}
