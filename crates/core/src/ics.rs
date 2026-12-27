//! Calendars as Google, Outlook and the others publish them: enough of iCalendar to say what happens on a given day.

use crate::calendar::Date;

/// A day, and minutes since its midnight.
pub type Moment = (Date, u32);

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub title: String,
    pub place: String,
    pub start: Date,
    /// `None`: the whole day.
    pub at: Option<u32>,
    /// Minutes.
    pub length: u32,
    /// The page of the meeting, or of the event. Empty: there is none.
    pub link: String,
    rule: Option<Rule>,
    /// Days this one does not happen after all.
    except: Vec<Date>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Every {
    Day,
    Week,
    Month,
    Year,
}

#[derive(Clone, Debug, PartialEq)]
struct Rule {
    every: Every,
    step: i64,
    until: Option<Date>,
    count: Option<u32>,
    /// Which one of the month (0: all of them, -1: the last) and the day of the week, 0 = Monday.
    days: Vec<(i32, u32)>,
}

/// Reads a calendar. `local` turns universal time into the time here. Times said to be those of a place are taken for ours:
/// that is wrong only for what was planned from another time zone.
pub fn parse(src: &str, local: impl Fn(Moment) -> Moment) -> Vec<Event> {
    // Long lines are folded: what follows starts with a space.
    let src = src.replace("\r\n", "\n").replace("\n ", "").replace("\n\t", "");
    let mut out: Vec<(String, Event)> = Vec::new();
    // One of a series was moved: its original day is taken out of the series.
    let mut moved: Vec<(String, Date)> = Vec::new();
    let mut now: Option<Raw> = None;
    let mut nested = 0;
    for line in src.lines() {
        let Some((head, value)) = split(line) else { continue };
        let name = head.split(';').next().unwrap_or_default().to_ascii_uppercase();
        match (name.as_str(), value) {
            ("BEGIN", "VEVENT") => now = Some(Raw::default()),
            // Alarms have texts of their own.
            ("BEGIN", _) if now.is_some() => nested += 1,
            ("END", "VEVENT") => {
                if let Some((id, e, original)) = now.take().and_then(|r| r.finish()) {
                    moved.extend(original.map(|d| (id.clone(), d)));
                    out.push((id, e));
                }
                nested = 0;
            }
            ("END", _) => nested = (nested - 1).max(0),
            _ if nested > 0 => {}
            (name, value) => {
                if let Some(r) = &mut now {
                    r.line(name, value, &local);
                }
            }
        }
    }
    for (id, day) in moved {
        for (_, e) in out.iter_mut().filter(|(i, e)| *i == id && e.rule.is_some()) {
            e.except.push(day);
        }
    }
    out.into_iter().map(|e| e.1).collect()
}

/// `NAME;PARAM="a:b":value`
fn split(line: &str) -> Option<(&str, &str)> {
    let mut quoted = false;
    let at = line.char_indices().find(|(_, c)| {
        quoted ^= *c == '"';
        *c == ':' && !quoted
    })?;
    Some((&line[..at.0], line[at.0 + 1..].trim_end()))
}

#[derive(Default)]
struct Raw {
    id: String,
    title: String,
    place: String,
    start: Option<(Date, Option<u32>)>,
    end: Option<(Date, Option<u32>)>,
    lasts: Option<u32>,
    rule: Option<Rule>,
    except: Vec<Date>,
    original: Option<Date>,
    cancelled: bool,
}

impl Raw {
    fn line(&mut self, name: &str, value: &str, local: &impl Fn(Moment) -> Moment) {
        let time = |v: &str| moment(v).map(|(d, m, utc)| if let (true, Some(m)) = (utc, m) { some(local((d, m))) } else { (d, m) });
        match name {
            "UID" => self.id = value.into(),
            "SUMMARY" => self.title = unescape(value),
            "LOCATION" => self.place = unescape(value),
            "DTSTART" => self.start = time(value),
            "DTEND" => self.end = time(value),
            "DURATION" => self.lasts = duration(value),
            "RRULE" => self.rule = rule(value, local),
            "EXDATE" => self.except.extend(value.split(',').filter_map(time).map(|t| t.0)),
            "RECURRENCE-ID" => self.original = time(value).map(|t| t.0),
            "STATUS" => self.cancelled = value.eq_ignore_ascii_case("CANCELLED"),
            _ => {}
        }
    }

    fn finish(self) -> Option<(String, Event, Option<Date>)> {
        let (start, at) = self.start?;
        let minutes = |(d, m): (Date, Option<u32>)| d.number() * 1440 + m.unwrap_or(0) as i64;
        let whole = if at.is_none() { 1440 } else { 0 };
        let length = match (self.end, self.lasts) {
            (Some(e), _) => (minutes(e) - minutes((start, at))).clamp(0, 1440 * 400) as u32,
            (None, Some(l)) => l,
            _ => whole,
        };
        let once = Event::once(&self.title, &self.place, (start, at), length.max(whole), "");
        let e = Event { rule: self.rule, except: self.except, ..once };
        // A cancelled one still frees the day it was taken from.
        if self.cancelled && self.original.is_none() {
            return None;
        }
        let e = if self.cancelled { Event { start: Date::new(1, 1, 1), at: Some(0), length: 0, ..e } } else { e };
        Some((self.id, e, self.original))
    }
}

fn some((d, m): Moment) -> (Date, Option<u32>) {
    (d, Some(m))
}

/// `20261227`, `20261227T093000`, `20261227T093000Z`: day, minutes, and whether it is universal time.
fn moment(v: &str) -> Option<(Date, Option<u32>, bool)> {
    let v = v.trim();
    let n = |a: usize, b: usize| v.get(a..b)?.parse::<u32>().ok();
    let (month, day) = (n(4, 6)?, n(6, 8)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let date = Date::new(n(0, 4)? as i32, month, day);
    if v.as_bytes().get(8) != Some(&b'T') {
        return Some((date, None, false));
    }
    Some((date, Some((n(9, 11)? * 60 + n(11, 13)?).min(1439)), v.ends_with('Z')))
}

/// `PT1H30M`, `P1D`, `P2W`
fn duration(v: &str) -> Option<u32> {
    let mut total = 0u32;
    let mut n = 0u32;
    for c in v.trim_start_matches(['+', 'P']).chars() {
        let unit = match c {
            '0'..='9' => {
                n = n.saturating_mul(10).saturating_add(c as u32 - '0' as u32);
                continue;
            }
            'W' => 10080,
            'D' => 1440,
            'H' => 60,
            'M' => 1,
            'S' | 'T' => 0,
            _ => return None,
        };
        total = total.saturating_add(n.saturating_mul(unit));
        n = 0;
    }
    Some(total.min(1440 * 400))
}

fn rule(v: &str, local: &impl Fn(Moment) -> Moment) -> Option<Rule> {
    let mut r = Rule { every: Every::Day, step: 1, until: None, count: None, days: Vec::new() };
    let mut known = false;
    for part in v.split(';') {
        let (k, v) = part.split_once('=')?;
        match k {
            "FREQ" => {
                known = true;
                r.every = match v {
                    "DAILY" => Every::Day,
                    "WEEKLY" => Every::Week,
                    "MONTHLY" => Every::Month,
                    "YEARLY" => Every::Year,
                    _ => return None,
                }
            }
            "INTERVAL" => r.step = v.parse::<i64>().ok()?.max(1),
            "COUNT" => r.count = v.parse().ok(),
            "UNTIL" => {
                let (d, m, utc) = moment(v)?;
                r.until = Some(if let (true, Some(m)) = (utc, m) { local((d, m)).0 } else { d });
            }
            "BYDAY" => {
                for d in v.split(',') {
                    let (n, name) = d.split_at(d.len().checked_sub(2)?);
                    let day = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"].iter().position(|x| *x == name)? as u32;
                    r.days.push((n.parse().unwrap_or(0), day));
                }
            }
            _ => {}
        }
    }
    known.then_some(r)
}

fn unescape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut c = v.chars();
    while let Some(x) = c.next() {
        match x {
            '\\' => match c.next() {
                Some('n' | 'N') => out.push(' '),
                Some(x) => out.push(x),
                None => {}
            },
            x => out.push(x),
        }
    }
    out
}

fn month_length(d: Date) -> u32 {
    let first = Date::new(d.year, d.month, 1);
    let next = if d.month == 12 { Date::new(d.year + 1, 1, 1) } else { Date::new(d.year, d.month + 1, 1) };
    (next.number() - first.number()) as u32
}

impl Event {
    /// One that does not come back.
    pub fn once(title: &str, place: &str, (start, at): (Date, Option<u32>), length: u32, link: &str) -> Self {
        let (title, place, link) = (title.into(), place.into(), link.into());
        Self { title, place, start, at, length, link, rule: None, except: Vec::new() }
    }

    /// Whether one of the series starts on `day`, all else aside.
    fn matches(&self, r: &Rule, day: Date) -> bool {
        let (from, to) = (self.start, day);
        let weekday = |days: &[(i32, u32)]| days.iter().any(|d| d.1 == to.weekday());
        match r.every {
            Every::Day => (to.number() - from.number()) % r.step == 0 && (r.days.is_empty() || weekday(&r.days)),
            Every::Week => {
                let week = |d: Date| (d.number() - d.weekday() as i64).div_euclid(7);
                (week(to) - week(from)) % r.step == 0 && if r.days.is_empty() { to.weekday() == from.weekday() } else { weekday(&r.days) }
            }
            Every::Month => {
                let months = (to.year - from.year) as i64 * 12 + to.month as i64 - from.month as i64;
                months % r.step == 0 && self.in_month(r, day)
            }
            Every::Year => (to.year - from.year) as i64 % r.step == 0 && to.month == from.month && self.in_month(r, day),
        }
    }

    fn in_month(&self, r: &Rule, day: Date) -> bool {
        if r.days.is_empty() {
            return day.day == self.start.day;
        }
        let (first, last) = ((day.day as i32 - 1) / 7 + 1, -((month_length(day) - day.day) as i32 / 7 + 1));
        r.days.iter().any(|(n, d)| *d == day.weekday() && (*n == 0 || *n == first || *n == last))
    }

    /// Whether one of them starts on `day`.
    fn starts(&self, day: Date) -> bool {
        if self.except.contains(&day) || day.number() < self.start.number() {
            return false;
        }
        let Some(r) = &self.rule else { return day == self.start };
        if r.until.is_some_and(|u| day.number() > u.number()) || !self.matches(r, day) {
            return false;
        }
        // The first one counts, whatever the rule says. Those taken out count too.
        r.count.is_none_or(|n| {
            let before = (self.start.number()..day.number()).filter(|d| self.matches(r, Date::from_number(*d))).take(n as usize).count();
            before < n as usize
        })
    }

    /// Whether some of it falls on `day`.
    pub fn on(&self, day: Date) -> bool {
        // The last day of one that ends at midnight is the day before.
        let days = (self.at.unwrap_or(0) + self.length.max(1) - 1) / 1440;
        (0..=days.min(60) as i64).any(|back| self.starts(Date::from_number(day.number() - back)))
    }

    /// Whether it still matters `since` that day.
    pub fn alive(&self, since: Date) -> bool {
        match &self.rule {
            Some(r) => r.until.is_none_or(|u| u.number() >= since.number()),
            None => self.start.number() + (self.length / 1440) as i64 >= since.number(),
        }
    }
}

/// What happens on `day`, the whole-day ones first.
pub fn on<'a>(events: impl IntoIterator<Item = &'a Event>, day: Date) -> Vec<&'a Event> {
    let mut all: Vec<&Event> = events.into_iter().filter(|e| e.on(day)).collect();
    all.sort_by_key(|e| e.at.map_or(-1, |a| if e.starts(day) { a as i64 } else { -1 }));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cal(body: &str) -> Vec<Event> {
        // One hour ahead of universal time.
        let local = |(d, m): Moment| if m + 60 >= 1440 { (Date::from_number(d.number() + 1), m + 60 - 1440) } else { (d, m + 60) };
        parse(&format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\n{}\r\nEND:VEVENT\r\nEND:VCALENDAR", body.replace('\n', "\r\n")), local)
    }

    fn days(e: &[Event], from: Date, n: i64) -> Vec<u32> {
        (0..n).map(|i| Date::from_number(from.number() + i)).filter(|d| !on(e, *d).is_empty()).map(|d| d.day).collect()
    }

    #[test]
    fn a_plain_one_is_read_in_local_time() {
        let e = cal(
            "DTSTART:20261227T233000Z\nDTEND:20261228T003000Z\nSUMMARY:Dîner\\, chez\n  nous\nLOCATION:Ici\nBEGIN:VALARM\nSUMMARY:non\nEND:VALARM",
        );
        assert_eq!((e[0].title.as_str(), e[0].place.as_str()), ("Dîner, chez nous", "Ici"));
        assert_eq!((e[0].start, e[0].at, e[0].length), (Date::new(2026, 12, 28), Some(30), 60));
    }

    #[test]
    fn whole_days_end_the_day_before() {
        let e = cal("DTSTART;VALUE=DATE:20261224\nDTEND;VALUE=DATE:20261227\nSUMMARY:Noël");
        assert_eq!(days(&e, Date::new(2026, 12, 20), 12), [24, 25, 26]);
    }

    #[test]
    fn series_follow_their_rule() {
        let start = "DTSTART;TZID=\"Europe/Paris:x\":20261201T090000\nDTEND;TZID=Europe/Paris:20261201T100000\n";
        let of = |rule: &str| days(&cal(&format!("{start}{rule}")), Date::new(2026, 12, 1), 31);
        // The first of December 2026 is a Tuesday.
        assert_eq!(of("RRULE:FREQ=WEEKLY;BYDAY=TU,FR;COUNT=4"), [1, 4, 8, 11]);
        assert_eq!(of("RRULE:FREQ=WEEKLY;INTERVAL=2\nEXDATE;TZID=Europe/Paris:20261215T090000"), [1, 29]);
        assert_eq!(of("RRULE:FREQ=DAILY;UNTIL=20261203T220000Z"), [1, 2, 3]);
        assert_eq!(of("RRULE:FREQ=MONTHLY;BYDAY=-1TH"), [31]);
        assert_eq!(of("RRULE:FREQ=MONTHLY;BYDAY=2WE"), [9]);
        assert_eq!(of("RRULE:FREQ=YEARLY"), [1]);
    }

    #[test]
    fn one_of_a_series_can_be_moved() {
        let e = cal(
            "UID:a\nDTSTART:20261201T080000Z\nDTEND:20261201T090000Z\nRRULE:FREQ=WEEKLY\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nRECURRENCE-ID:20261208T080000Z\nDTSTART:20261210T080000Z\nDTEND:20261210T090000Z",
        );
        assert_eq!(days(&e, Date::new(2026, 12, 1), 20), [1, 10, 15]);
    }

    #[test]
    fn nonsense_is_skipped() {
        for s in ["", "DTSTART:2026", "DTSTART:20269999", "DTSTART:20261201T09\nRRULE:FREQ=SOMETIMES", "RRULE"] {
            assert!(cal(s).iter().all(|e| e.rule.is_none()), "{s}");
        }
    }
}
