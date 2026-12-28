//! Shutting down, restarting and the like: whether to ask, and what to do when nobody answers.

use super::*;

impl App {
    /// Does it, or asks first. See `Power` in the settings.
    pub(super) fn power(&mut self, op: SystemOp) -> Result<()> {
        let asks = match op {
            SystemOp::Lock => false,
            SystemOp::Sleep => self.cfg.power.sleep,
            _ => true,
        };
        if !asks || self.cfg.power.confirm == Confirm::Never {
            return self.act(Action::System(op));
        }
        let whole = self.cfg.power.countdown;
        self.model.leaving = Some(Leaving { op, left: (whole > 0).then_some((whole, whole)), open: self.open_programs() });
        // From one question to another the screen stays.
        if let Some(p) = self.popup.as_mut().filter(|p| matches!(p.content, Content::Power)) {
            p.source = Action::Power(op);
            p.surface.dirty = true;
        } else {
            self.open(Action::Power(op), Content::Power, Anchor::Whole)?;
        }
        self.leave_at = (whole > 0).then(|| Instant::now() + Duration::from_secs(whole.into()));
        Ok(())
    }

    /// Each program once, the one used last first.
    fn open_programs(&mut self) -> Vec<(String, Option<IconId>)> {
        let mut seen = HashSet::new();
        let all = self.wins.iter().filter(|w| seen.insert(&w.key));
        let (names, icons) = (&mut self.windows, &self.icons);
        all.map(|w| (names.name(&w.key), icons.get(&w.key).copied().flatten())).collect()
    }

    /// When the seconds on display change.
    pub(super) fn leave_next(&self) -> Option<Instant> {
        let left = self.leave_at?.saturating_duration_since(Instant::now());
        Some(Instant::now() + Duration::from_millis(left.as_millis() as u64 % 1000 + 1))
    }

    pub(super) fn leave_timer(&mut self) -> Result<()> {
        let (Some(at), Some(l)) = (self.leave_at, &mut self.model.leaving) else { return Ok(()) };
        let left = at.saturating_duration_since(Instant::now()).as_secs_f32().ceil() as u32;
        if left == 0 {
            let op = l.op;
            return self.act(Action::System(op));
        }
        if let Some((n, _)) = l.left.as_mut().filter(|n| n.0 != left) {
            *n = left;
            self.redraw_popup();
        }
        Ok(())
    }
}
