//! Calendar arithmetic and today's date where the user is.

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub y: i32,
    pub m: u32,
    pub d: u32,
}

pub const WEEKDAYS: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];
pub const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];

fn month_length(y: i32, m: u32) -> u32 {
    match m {
        2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl Date {
    pub fn new(y: i32, m: u32, d: u32) -> Option<Self> {
        ((1..=12).contains(&m) && d >= 1 && d <= month_length(y, m)).then_some(Self { y, m, d })
    }

    /// "2026-12-22".
    pub fn parse(s: &str) -> Option<Self> {
        let mut p = s.split('-');
        let d = Self::new(p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?);
        d.filter(|_| p.next().is_none())
    }

    /// Days since 1970-01-01 (Howard Hinnant's algorithm).
    pub fn days(self) -> i64 {
        let y = i64::from(self.y) - i64::from(self.m <= 2);
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let doy = (153 * ((i64::from(self.m) + 9) % 12) + 2) / 5 + i64::from(self.d) - 1;
        era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
    }

    pub fn from_days(days: i64) -> Self {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        Self { y: (yoe + era * 400 + i64::from(m <= 2)) as i32, m: m as u32, d: (doy - (153 * mp + 2) / 5 + 1) as u32 }
    }

    pub fn plus(self, days: i64) -> Self {
        Self::from_days(self.days() + days)
    }

    /// The same day `n` months on; the last day of the month when that day doesn't exist.
    pub fn plus_months(self, n: i32) -> Self {
        let at = self.y * 12 + self.m as i32 - 1 + n;
        let (y, m) = (at.div_euclid(12), at.rem_euclid(12) as u32 + 1);
        Self { y, m, d: self.d.min(month_length(y, m)) }
    }

    /// 0 for Monday.
    pub fn weekday(self) -> i64 {
        (self.days() + 3).rem_euclid(7)
    }

    /// The Monday of this day's week.
    pub fn monday(self) -> Self {
        self.plus(-self.weekday())
    }

    /// The last day of this day's month.
    pub fn month_end(self) -> Self {
        Self { d: month_length(self.y, self.m), ..self }
    }

    /// "Tuesday 29 December 2026".
    pub fn long(self) -> String {
        let cap = |s: &str| s[..1].to_uppercase() + &s[1..];
        format!("{} {} {} {}", cap(WEEKDAYS[self.weekday() as usize]), self.d, cap(MONTHS[self.m as usize - 1]), self.y)
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.y, self.m, self.d)
    }
}

/// A moment: a day, and hours, minutes and seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment {
    pub date: Date,
    pub time: (u32, u32, u32),
}

impl Moment {
    fn seconds(self) -> i64 {
        self.date.days() * 86_400 + i64::from(self.time.0 * 3600 + self.time.1 * 60 + self.time.2)
    }

    pub fn plus(self, seconds: i64) -> Self {
        let s = self.seconds() + seconds;
        let r = s.rem_euclid(86_400) as u32;
        Self { date: Date::from_days(s.div_euclid(86_400)), time: (r / 3600, r / 60 % 60, r % 60) }
    }

    pub fn month_shift(self, months: i32) -> Self {
        Self { date: self.date.plus_months(months), ..self }
    }

    /// Now, in the machine's time zone (UTC when it can't be told).
    pub fn now() -> Self {
        let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        Self { date: Date::from_days(0), time: (0, 0, 0) }.plus(s + offset(s))
    }
}

/// Seconds east of UTC at `at`.
fn offset(at: i64) -> i64 {
    // SAFETY: both pointers are to live, properly sized values; localtime_r writes only to `out`,
    // which is all zeros (valid for every field) when it fails.
    unsafe {
        let mut out: libc::tm = std::mem::zeroed();
        let t = at as libc::time_t;
        if libc::localtime_r(&t, &mut out).is_null() { 0 } else { out.tm_gmtoff }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_go_there_and_back() {
        for n in (-800_000..800_000).step_by(997) {
            let d = Date::from_days(n);
            assert_eq!(d.days(), n);
            assert_eq!(Date::new(d.y, d.m, d.d), Some(d));
        }
        let d = Date::parse("2026-12-22").unwrap();
        assert_eq!((d.long().as_str(), d.monday().to_string().as_str()), ("Tuesday 22 December 2026", "2026-12-21"));
        assert_eq!(Date::parse("2024-01-31").unwrap().plus_months(1).to_string(), "2024-02-29");
        assert_eq!((Date::parse("2023-02-29"), Date::parse("2023-02")), (None, None));
    }
}
