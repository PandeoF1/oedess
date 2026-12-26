//! Dates of the calendar panel, in the proleptic Gregorian calendar.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    pub year: i32,
    /// 1..=12
    pub month: u32,
    pub day: u32,
}

/// Rows of a month page: always six, so that the panel never changes height.
pub const WEEKS: usize = 6;

impl Date {
    pub const fn new(year: i32, month: u32, day: u32) -> Self {
        Self { year, month, day }
    }

    /// Days since 1 March of year 0. Starting years in March puts the leap day last, where it disturbs nothing.
    pub fn number(self) -> i64 {
        let y = self.year as i64 - (self.month <= 2) as i64;
        let m = (self.month as i64 + 9) % 12;
        365 * y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (153 * m + 2) / 5 + self.day as i64 - 1
    }

    pub fn from_number(n: i64) -> Self {
        let mut year = ((n as f64) / 365.2425).floor() as i64;
        let start = |y: i64| 365 * y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400);
        while start(year) > n {
            year -= 1;
        }
        while start(year + 1) <= n {
            year += 1;
        }
        let rest = n - start(year);
        let m = (5 * rest + 2) / 153;
        let day = rest - (153 * m + 2) / 5 + 1;
        Self { year: (year + (m >= 10) as i64) as i32, month: ((m + 2) % 12 + 1) as u32, day: day as u32 }
    }

    /// 0 = Monday.
    pub fn weekday(self) -> u32 {
        // 1 March 0000 was a Wednesday.
        (self.number() + 2).rem_euclid(7) as u32
    }

    /// First day of the month `by` months away.
    pub fn month_off(self, by: i32) -> Self {
        let m = self.year * 12 + self.month as i32 - 1 + by;
        Self { year: m.div_euclid(12), month: m.rem_euclid(12) as u32 + 1, day: 1 }
    }

    /// ISO 8601 week number.
    pub fn week(self) -> u32 {
        // A week belongs to the year that holds its Thursday.
        let thursday = Self::from_number(self.number() - self.weekday() as i64 + 3);
        ((thursday.number() - Self::new(thursday.year, 1, 1).number()) / 7 + 1) as u32
    }

    /// The page of a month: whole weeks, starting on `first` (0 = Monday).
    pub fn page(self, first: u32) -> impl Iterator<Item = Date> {
        let one = Self { day: 1, ..self };
        let start = one.number() - (one.weekday() + 7 - first % 7) as i64 % 7;
        (0..WEEKS as i64 * 7).map(move |i| Self::from_number(start + i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_dates_agree_over_four_centuries() {
        let mut d = Date::new(1890, 1, 1);
        for n in d.number()..d.number() + 146_097 {
            let e = Date::from_number(n);
            assert_eq!(e.number(), n);
            assert!(e >= d && (1..=31).contains(&e.day) && (1..=12).contains(&e.month));
            d = e;
        }
        assert_eq!(d, Date::new(2289, 12, 31));
    }

    #[test]
    fn known_days() {
        assert_eq!(Date::new(2026, 12, 26).weekday(), 5);
        assert_eq!(Date::new(2000, 2, 29).weekday(), 1);
        assert_eq!(Date::new(2026, 12, 31).week(), 53);
        assert_eq!(Date::new(2027, 1, 3).week(), 53);
        assert_eq!(Date::new(2024, 12, 30).week(), 1);
    }

    #[test]
    fn pages_start_on_the_chosen_day_and_hold_the_month() {
        for first in 0..7 {
            let page: Vec<Date> = Date::new(2024, 2, 17).page(first).collect();
            assert_eq!((page.len(), page[0].weekday()), (42, first));
            assert_eq!(page.iter().filter(|d| d.month == 2).count(), 29);
        }
    }

    #[test]
    fn months_wrap_around_years() {
        assert_eq!(Date::new(2026, 12, 31).month_off(1), Date::new(2027, 1, 1));
        assert_eq!(Date::new(2026, 1, 15).month_off(-13), Date::new(2024, 12, 1));
    }
}
