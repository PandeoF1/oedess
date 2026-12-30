//! A countdown: how much is left of it, how it is written, and how one asks for it in the launcher.

use crate::search::near;

/// Longer than this is what calendars are for.
pub const LONGEST: u32 = 24 * 3600;

/// It counts on the clock of the computer, in milliseconds: it goes on while we are not there, asleep or being updated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timer {
    /// Seconds, all in all.
    pub total: u32,
    state: State,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Until then.
    Runs(u64),
    /// With this much left.
    Rests(u64),
}

impl Timer {
    pub fn start(seconds: u32, now: u64) -> Self {
        let total = seconds.clamp(1, LONGEST);
        Self { total, state: State::Runs(now + total as u64 * 1000) }
    }

    pub fn runs(&self) -> bool {
        matches!(self.state, State::Runs(_))
    }

    /// Milliseconds.
    fn rest(&self, now: u64) -> u64 {
        match self.state {
            State::Runs(end) => end.saturating_sub(now),
            State::Rests(left) => left,
        }
    }

    /// Seconds, the one that has begun included: it starts with what one has asked for, and 0 is the end.
    pub fn left(&self, now: u64) -> u32 {
        self.rest(now).div_ceil(1000) as u32
    }

    /// Milliseconds until `left` says something else. `None` while it rests.
    pub fn next(&self, now: u64) -> Option<u64> {
        self.runs().then(|| match self.rest(now) {
            0 => 0,
            left => (left - 1) % 1000 + 1,
        })
    }

    pub fn toggle(&mut self, now: u64) {
        self.state = match self.state {
            State::Runs(_) => State::Rests(self.rest(now)),
            State::Rests(left) => State::Runs(now + left),
        };
    }

    pub fn add(&mut self, seconds: u32, now: u64) {
        let most = LONGEST as u64 * 1000;
        let left = (self.rest(now) + seconds as u64 * 1000).min(most);
        self.total = self.total.saturating_add(seconds).min(LONGEST).max(left.div_ceil(1000) as u32);
        self.state = if self.runs() { State::Runs(now + left) } else { State::Rests(left) };
    }

    /// Milliseconds since it has ended.
    pub fn late(&self, now: u64) -> Option<u64> {
        match self.state {
            State::Runs(end) if end <= now => Some(now - end),
            _ => None,
        }
    }

    pub fn write(&self) -> String {
        match self.state {
            State::Runs(end) => format!("{} until {end}", self.total),
            State::Rests(left) => format!("{} left {left}", self.total),
        }
    }

    pub fn read(s: &str) -> Option<Self> {
        let mut words = s.split_whitespace();
        let total = words.next()?.parse().ok().filter(|t| (1..=LONGEST).contains(t))?;
        let (what, n) = (words.next()?, words.next()?.parse().ok()?);
        let state = match what {
            "until" => State::Runs(n),
            "left" => State::Rests(n),
            _ => return None,
        };
        Some(Self { total, state })
    }
}

/// The next round number of minutes, up or down.
pub fn step(minutes: u32, up: bool) -> u32 {
    let by = match (minutes, up) {
        (0..5, true) | (0..=5, false) => 1,
        (_, true) if minutes < 60 => 5,
        (0..=60, false) => 5,
        _ => 15,
    };
    if up { (minutes / by + 1) * by } else { minutes.div_ceil(by).saturating_sub(1) * by }.clamp(1, LONGEST / 60)
}

/// `4:56`, `1:02:03`
pub fn show(seconds: u32) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// `10 min`, `1 h 30`, `45 s`
pub fn say(seconds: u32) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match (h, m, s) {
        (0, 0, s) => format!("{s} s"),
        (0, m, 0) => format!("{m} min"),
        (0, m, s) => format!("{m} min {s:02}"),
        (h, 0, _) => format!("{h} h"),
        (h, m, _) => format!("{h} h {m:02}"),
    }
}

const NAMES: [&str; 6] = ["minuteur", "minuterie", "timer", "countdown", "compte a rebours", "chrono"];

/// The seconds asked for in the launcher: `minuteur 10`, `timer 1h30`, `5 min`. `query` is folded. A number by itself is not one: it may
/// be the beginning of a sum.
pub fn asked(query: &str) -> Option<u32> {
    let q = query.trim();
    let named = NAMES.iter().find_map(|n| q.strip_prefix(n)).or_else(|| {
        let (first, rest) = q.split_once(' ')?;
        NAMES.iter().any(|n| near(n, first)).then_some(rest)
    });
    let (mut rest, named) = (named.unwrap_or(q).trim(), named.is_some());
    for w in ["de ", "of ", "for "] {
        rest = rest.strip_prefix(w).unwrap_or(rest);
    }
    let (mut total, mut unit, mut said) = (0u64, 0u64, false);
    while !rest.is_empty() {
        let digits = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        let n: u64 = rest[..digits].parse().ok().filter(|n| *n <= LONGEST as u64)?;
        rest = rest[digits..].trim_start();
        let letters = rest.find(|c: char| !c.is_alphabetic()).unwrap_or(rest.len());
        let by = match &rest[..letters] {
            "h" | "heure" | "heures" | "hour" | "hours" => 3600,
            "m" | "mn" | "min" | "mins" | "minute" | "minutes" => 60,
            "s" | "sec" | "secs" | "seconde" | "secondes" | "second" | "seconds" => 1,
            // What follows hours is minutes, and what follows minutes is seconds.
            "" if said => unit / 60,
            "" if named => 60,
            _ => return None,
        };
        // From the largest to the smallest.
        if by == 0 || said && by >= unit {
            return None;
        }
        (unit, said) = (by, true);
        total += n * by;
        rest = rest[letters..].trim_start();
    }
    u32::try_from(total).ok().filter(|t| (1..=LONGEST).contains(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_goes_from_a_round_number_to_the_next() {
        let walk = |from, up, n| std::iter::successors(Some(from), |m| Some(step(*m, up))).skip(1).take(n).collect::<Vec<_>>();
        assert_eq!(walk(3, true, 5), [4, 5, 10, 15, 20]);
        assert_eq!(walk(50, true, 4), [55, 60, 75, 90]);
        assert_eq!(walk(90, false, 4), [75, 60, 55, 50]);
        assert_eq!(walk(10, false, 7), [5, 4, 3, 2, 1, 1, 1]);
        assert_eq!((step(12, true), step(12, false), step(1440, true)), (15, 10, 1440));
    }

    #[test]
    fn it_counts_down_to_nothing() {
        let mut t = Timer::start(300, 1000);
        assert_eq!((t.left(1000), t.left(1001), t.left(2000), t.left(300_999), t.left(301_000)), (300, 300, 299, 1, 0));
        // It is worth looking at exactly when it changes.
        for now in [1000, 1001, 1500, 1999, 2000, 300_500] {
            let next = now + t.next(now).unwrap();
            assert_eq!((t.left(next), t.left(next - 1)), (t.left(now) - 1, t.left(now)), "{now}");
        }
        assert_eq!((t.late(300_999), t.late(301_500)), (None, Some(500)));
        t.toggle(61_000);
        assert_eq!((t.left(900_000), t.next(900_000), t.late(900_000), t.runs()), (240, None, None, false));
        t.toggle(900_000);
        assert_eq!((t.left(901_000), t.runs()), (239, true));
        t.add(60, 901_000);
        assert_eq!((t.left(901_000), t.total), (299, 360));
        t.add(u32::MAX, 901_000);
        assert_eq!((t.left(901_000), t.total), (LONGEST, LONGEST));
    }

    #[test]
    fn it_is_found_again_as_it_was() {
        let mut t = Timer::start(90, 5);
        assert_eq!(Timer::read(&t.write()), Some(t));
        t.toggle(2000);
        assert_eq!(Timer::read(&t.write()), Some(t));
        for bad in ["", "90", "90 until", "0 until 5", "90 since 5", "x left 3", "999999999 left 3"] {
            assert_eq!(Timer::read(bad), None, "{bad}");
        }
    }

    #[test]
    fn one_asks_for_it_as_one_likes() {
        let min = |n: u32| Some(n * 60);
        for (q, s) in [
            ("minuteur 10", min(10)),
            ("minuteur 10 min", min(10)),
            ("minuteur de 5 minutes", min(5)),
            ("timer 1h30", min(90)),
            ("timer for 2 h", min(120)),
            ("minuteru 3", min(3)),
            ("5 min", min(5)),
            ("5min", min(5)),
            ("1 h 30", min(90)),
            ("2 min 30", Some(150)),
            ("1h 5m 10s", Some(3910)),
            ("45 s", Some(45)),
            // None of these.
            ("10", None),
            ("minuteur", None),
            ("minuteur 0", None),
            ("timer abc", None),
            ("5 mots", None),
            ("30 h", None),
            ("5 min 3 h", None),
            ("5 s 3", None),
            ("7 zip", None),
            ("1920 / 1080", None),
            ("99999999999999999999 min", None),
        ] {
            assert_eq!(asked(q), s, "{q}");
        }
    }

    #[test]
    fn it_is_written_as_on_a_clock() {
        assert_eq!([0, 9, 65, 3600, 3723].map(show), ["0:00", "0:09", "1:05", "1:00:00", "1:02:03"]);
        assert_eq!([45, 600, 90, 3600, 5400].map(say), ["45 s", "10 min", "1 min 30", "1 h", "1 h 30"]);
    }
}
