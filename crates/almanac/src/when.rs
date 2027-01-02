//! Dates as Wikidata gives them, turned into the words of an answer ("on 7 November 1867").

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// How exact a date is, coarsest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Exact {
    Century,
    Decade,
    Year,
    Month,
    Day,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct When {
    pub exact: Exact,
    /// Counted with a year 0: 0 is 1 BC.
    pub year: i64,
    month: i64,
    day: i64,
}

/// The day number of a date in the calendar used today.
fn day_number(y: i64, m: i64, d: i64) -> i64 {
    let a = (14 - m) / 12;
    let (y, m) = (y + 4800 - a, m + 12 * a - 3);
    d + (153 * m + 2) / 5 + 365 * y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) - 32045
}

/// The date in the old (Julian) calendar with that day number.
fn old_calendar(number: i64) -> (i64, i64, i64) {
    let c = number + 32082;
    let d = (4 * c + 3).div_euclid(1461);
    let e = c - (1461 * d).div_euclid(4);
    let m = (5 * e + 2) / 153;
    (d - 4800 + m / 10, m + 3 - 12 * (m / 10), e - (153 * m + 2) / 5 + 1)
}

impl When {
    /// From a time value (`1867-11-07T00:00:00Z`), its precision (7 century to 11 day) and
    /// whether its source used the old calendar. The service gives such days in today's
    /// calendar; histories keep the old one, so they are turned back.
    pub fn read(time: &str, precision: u8, old: bool) -> Option<Self> {
        let exact = match precision {
            7 => Exact::Century,
            8 => Exact::Decade,
            9 => Exact::Year,
            10 => Exact::Month,
            11 => Exact::Day,
            _ => return None,
        };
        let (sign, digits) = time.strip_prefix('-').map_or((1, time), |t| (-1, t));
        let mut p = digits.split('T').next()?.split('-').map(|n| n.parse::<i64>().ok());
        let (mut year, mut month, mut day) = (sign * p.next()??, p.next()??, p.next()??);
        if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return None;
        }
        if old && exact == Exact::Day {
            (year, month, day) = old_calendar(day_number(year, month, day));
        }
        Some(Self { exact, year, month, day })
    }

    /// The number of the last day it can mean, to compare dates with.
    pub fn last_day(self) -> i64 {
        match self.exact {
            Exact::Day => day_number(self.year, self.month, self.day),
            Exact::Month => day_number(self.year, self.month, 31),
            Exact::Year => day_number(self.year, 12, 31),
            Exact::Decade => day_number(self.year + 9, 12, 31),
            Exact::Century => day_number(self.year + 99, 12, 31),
        }
    }

    /// Only the year is kept.
    pub fn year_only(self) -> Self {
        Self { exact: self.exact.min(Exact::Year), ..self }
    }

    /// "on 7 November 1867", "in 1867", "in the 1860s", "in the 5th century BC".
    pub fn say(self) -> String {
        let (n, era) = if self.year <= 0 { (1 - self.year, " BC") } else { (self.year, if self.year < 200 { " AD" } else { "" }) };
        let month = MONTHS[self.month as usize - 1];
        // 1 January often stands for "some day that year".
        if self.exact == Exact::Day && (self.month, self.day) == (1, 1) {
            return format!("in {n}{era}");
        }
        match self.exact {
            Exact::Day => format!("on {} {month} {n}{era}", self.day),
            Exact::Month => format!("in {month} {n}{era}"),
            Exact::Year => format!("in {n}{era}"),
            Exact::Decade if n < 10 && self.year <= 0 => "in the last ten years BC".into(),
            Exact::Decade if n < 10 => "in the first ten years AD".into(),
            // "In the 700s" would be heard as a century.
            Exact::Decade if n / 10 % 10 == 0 => format!("in about {}{era}", n / 10 * 10),
            Exact::Decade => format!("in the {}s{era}", n / 10 * 10),
            Exact::Century => {
                let c = (n + 99) / 100;
                let end = match (c % 10, c % 100) {
                    (_, 11..=13) => "th",
                    (1, _) => "st",
                    (2, _) => "nd",
                    (3, _) => "rd",
                    _ => "th",
                };
                format!("in the {c}{end} century{era}")
            }
        }
    }
}

/// What to say of all the dates given for one thing: the most exact one, or "in 1642 or 1643"
/// when two disagree on the year. Nothing when they are further apart than that says.
pub fn agreed(mut dates: Vec<When>) -> Option<String> {
    let best = dates.iter().map(|d| d.exact).max()?;
    if best < Exact::Year {
        dates.retain(|d| d.exact == best);
        dates.dedup();
        return (dates.len() == 1).then(|| dates[0].say());
    }
    dates.retain(|d| d.exact >= Exact::Year);
    let mut years: Vec<i64> = dates.iter().map(|d| d.year).collect();
    years.sort_unstable();
    years.dedup();
    let mut exact: Vec<When> = dates.into_iter().filter(|d| d.exact == best).collect();
    exact.dedup();
    match (&years[..], &exact[..]) {
        ([_], [d]) => Some(d.say()),
        ([_], [d, ..]) => Some(d.year_only().say()),
        ([a, b], [d, ..]) if *a > 0 => Some(format!("{} or {b}", When { year: *a, ..*d }.year_only().say())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(t: &str, old: bool) -> When {
        When::read(t, 11, old).unwrap()
    }

    #[test]
    fn says_dates_as_exactly_as_they_are_known() {
        assert_eq!(day("1867-11-07T00:00:00Z", false).say(), "on 7 November 1867");
        // Old-calendar days come converted, and are turned back.
        assert_eq!(day("1643-01-04T00:00:00Z", true).say(), "on 25 December 1642");
        assert_eq!(day("1564-02-25T00:00:00Z", true).say(), "on 15 February 1564");
        let at = |t: &str, p| When::read(t, p, true).unwrap().say();
        assert_eq!(at("-0099-07-01T00:00:00Z", 10), "in July 100 BC");
        assert_eq!(at("1340-01-01T00:00:00Z", 8), "in the 1340s");
        assert_eq!(at("-0699-01-01T00:00:00Z", 8), "in about 700 BC");
        assert_eq!(at("0101-01-01T00:00:00Z", 7), "in the 2nd century AD");
        assert_eq!(at("-0499-01-01T00:00:00Z", 7), "in the 5th century BC");
        assert_eq!(When::read("1867-00-00T00:00:00Z", 9, false), None);
        assert_eq!(When::read("x", 9, false), None);
        assert_eq!(When::read("1867-01-01T00:00:00Z", 6, false), None);
        assert_eq!(day("1867-11-07T00:00:00Z", false).year_only().say(), "in 1867");
    }

    #[test]
    fn several_dates_are_said_only_when_they_agree() {
        let y = |n: &str| When::read(&format!("{n}-01-01T00:00:00Z"), 9, false).unwrap();
        assert_eq!(agreed(vec![y("0786"), day("0786-09-17T00:00:00Z", false)]).unwrap(), "on 17 September 786");
        assert_eq!(agreed(vec![y("1343"), y("1340")]).unwrap(), "in 1340 or 1343");
        assert_eq!(agreed(vec![y("1343"), y("1340"), y("1350")]), None);
        assert_eq!(agreed(vec![day("1900-01-02T00:00:00Z", false), day("1900-01-03T00:00:00Z", false)]).unwrap(), "in 1900");
        assert_eq!(agreed(vec![]), None);
    }
}
