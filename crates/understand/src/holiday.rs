//! When a holiday is: by the rules in `data/understand/holidays.tsv`, in the country the
//! question names or else the user's. Everything is worked out, nothing is looked up.

use crate::calendar::{Date, WEEKDAYS};
use crate::moon;

const RULES: &str = include_str!("../../../data/understand/holidays.tsv");
const COUNTRIES: &str = include_str!("../../../data/understand/countries.tsv");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    None,
    /// It begins the evening before.
    Eve,
    /// Its month starts when the new moon is seen, so it can differ by a day.
    Moon,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holiday {
    /// As a sentence has it, with its country when that isn't clear: "Thanksgiving in Canada".
    pub name: String,
    pub date: Date,
    pub note: Note,
}

/// Which one of the yearly days is meant.
#[derive(Clone, Copy, PartialEq)]
enum Which {
    Next,
    Last,
    Year(i32),
}

struct Row {
    name: &'static str,
    rule: &'static str,
    countries: &'static str,
    note: &'static str,
}

fn rows(text: &'static str) -> impl Iterator<Item = Vec<&'static str>> {
    text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).map(|l| l.split('\t').collect())
}

/// Small letters without signs: "St. Patrick's Day" and "st patricks day" are one name.
fn key(s: &str) -> String {
    let plain: String = s.to_lowercase().chars().filter(|c| !matches!(c, '\'' | '’')).map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn called(name: &str) -> Vec<Row> {
    let name = name.strip_prefix("the ").unwrap_or(name);
    let is = |r: &Vec<&str>| std::iter::once(r[0]).chain(r[1].split(',')).filter(|n| !n.is_empty()).any(|n| key(n) == name || key(n).strip_prefix("the ") == Some(name));
    rows(RULES).filter(is).map(|r| Row { name: r[0], rule: r[2], countries: r[3], note: r.get(4).copied().unwrap_or("") }).collect()
}

/// The code of a country by its code, name or adjective, and its name in a sentence.
fn country(name: &str) -> Option<(&'static str, &'static str)> {
    let n = key(name);
    let n = n.strip_prefix("the ").unwrap_or(&n);
    rows(COUNTRIES).find(|r| key(r[0]) == n || key(r[1]).strip_prefix("the ") == Some(n) || key(r[1]) == n || r[2].split(',').any(|x| key(x) == n)).map(|r| (r[0], r[1]))
}

fn number(s: &str) -> Option<i64> {
    s.trim_start_matches('+').parse().ok()
}

fn weekday(s: &str) -> Option<i64> {
    WEEKDAYS.iter().position(|d| d.starts_with(s)).map(|n| n as i64)
}

fn month_day(s: &str, y: i32) -> Option<Date> {
    let (m, d) = s.split_once('-')?;
    Date::new(y, m.parse().ok()?, d.parse().ok()?)
}

/// The last such weekday up to and including this day.
fn back_to(day: Date, weekday: i64) -> Date {
    day.plus(-(day.weekday() - weekday).rem_euclid(7))
}

/// The days of year `y` that a rule gives; more than one only in calendars with shorter years.
fn days(rule: &str, y: i32) -> Vec<Date> {
    let p: Vec<&str> = rule.split(' ').collect();
    let shift = |at: usize| p.get(at).map_or(Some(0), |s| number(s));
    let one = || match p[0] {
        "nth" => {
            let first = Date::new(y, p[3].parse().ok()?, 1)?;
            let ahead = (weekday(p[2])? - first.weekday()).rem_euclid(7);
            Some(first.plus(ahead + 7 * (number(p[1])? - 1) + shift(4)?))
        }
        "last" => Some(back_to(Date::new(y, p[2].parse().ok()?, 1)?.month_end(), weekday(p[1])?)),
        "before" => Some(back_to(month_day(p[2], y)?.plus(-1), weekday(p[1])?)),
        "easter" => Some(moon::easter(y)?.plus(shift(1)?)),
        "orthodox" => Some(moon::orthodox_easter(y)?.plus(shift(1)?)),
        "tishri" => Some(moon::after_rosh_hashanah(y, shift(1)?)),
        "passover" => Some(moon::passover(y).plus(shift(1)?)),
        "hanukkah" => Some(moon::hanukkah(y)),
        "chinese" => moon::chinese_new_year(y),
        "diwali" => moon::diwali(y),
        "french-mothers" => {
            // The last Sunday of May, a week later when that is Pentecost.
            let last = back_to(Date::new(y, 5, 31)?, 6);
            Some(if last == moon::easter(y)?.plus(49) { last.plus(7) } else { last })
        }
        _ => month_day(p[0], y),
    };
    if p[0] == "islamic" {
        return number(p[1]).zip(number(p[2])).map_or(Vec::new(), |(m, d)| moon::islamic(y, m, d));
    }
    one().into_iter().collect()
}

fn on(rule: &str, which: Which, now: Date) -> Option<Date> {
    match which {
        Which::Year(y) => days(rule, y).into_iter().min(),
        Which::Next => (now.y..now.y + 3).flat_map(|y| days(rule, y)).filter(|d| *d >= now).min(),
        Which::Last => (now.y - 2..=now.y).flat_map(|y| days(rule, y)).filter(|d| *d < now).max(),
    }
}

/// "christmas next year", "last easter", "thanksgiving 2027": the name alone, and which one.
fn which(name: &str, now: Date) -> (String, Which) {
    for (end, w) in [(" this year", Which::Year(now.y)), (" next year", Which::Year(now.y + 1)), (" last year", Which::Year(now.y - 1))] {
        if let Some(n) = name.strip_suffix(end) {
            return (n.to_string(), w);
        }
    }
    if let Some((n, y)) = name.rsplit_once(' ')
        && let Some(y) = y.parse().ok().filter(|y| (1900..2200).contains(y))
    {
        let n = n.strip_suffix(" in").or(n.strip_suffix(" of")).unwrap_or(n);
        return (n.to_string(), Which::Year(y));
    }
    for (start, w) in [("last ", Which::Last), ("next ", Which::Next), ("this ", Which::Next)] {
        if let Some(n) = name.strip_prefix(start) {
            return (n.to_string(), w);
        }
    }
    (name.to_string(), Which::Next)
}

/// The holiday `name` means on the day `now`. `home`: the user's country, by code or name.
pub fn find(name: &str, now: Date, home: Option<&str>) -> Option<Holiday> {
    let (mut name, which) = which(&key(name), now);
    // "In Canada" or "Canadian", unless it is part of the name.
    let mut asked = None;
    if called(&name).is_empty() {
        let end = name.rsplit_once(" in ").map(|(n, c)| (n.to_string(), country(c)));
        let start = || name.split_once(' ').map(|(c, n)| (n.to_string(), country(c)));
        let (rest, c) = end.or_else(start)?;
        (name, asked) = (rest, Some(c?));
    }
    let rows = called(&name);
    let own = home.and_then(country);
    let asked_here = asked.is_some();
    let asked = asked.filter(|c| Some(*c) != own);
    let here = asked.or(own).map(|c| c.0);
    let of = |code: &str| rows.iter().find(|r| r.countries.split(',').any(|c| c == code));
    let (row, abroad) = match here.and_then(of).or_else(|| of("*")) {
        Some(r) => (r, None),
        None if asked_here => return None,
        None => (rows.first()?, rows.first().and_then(|r| country(r.countries.split(',').next()?))),
    };
    let date = on(row.rule, which, now)?;
    let place = asked.or(abroad).map_or(String::new(), |c| format!(" in {}", c.1));
    let the = if row.note == "the" { "the " } else { "" };
    let note = match row.note {
        "eve" => Note::Eve,
        "moon" => Note::Moon,
        _ => Note::None,
    };
    Some(Holiday { name: format!("{the}{}{place}", row.name), date, note })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(name: &str, home: &str) -> String {
        find(name, Date::new(2026, 12, 24).unwrap(), Some(home)).map_or("-".into(), |h| format!("{} {}", h.name, h.date))
    }

    #[test]
    fn follows_the_country() {
        assert_eq!(at("Thanksgiving", "US"), "Thanksgiving 2027-11-25");
        assert_eq!(at("thanksgiving", "canada"), "Thanksgiving 2027-10-11");
        assert_eq!(at("thanksgiving", "FR"), "Thanksgiving in the United States 2027-11-25");
        assert_eq!(at("thanksgiving in canada", "US"), "Thanksgiving in Canada 2027-10-11");
        assert_eq!(at("canadian thanksgiving", "US"), "Thanksgiving in Canada 2027-10-11");
        assert_eq!(at("mother's day in the uk", "US"), "Mother's Day in the United Kingdom 2027-03-07");
        assert_eq!(at("mothers day", "GB"), "Mother's Day 2027-03-07");
        assert_eq!(at("easter", "GR"), "Easter Sunday 2027-05-02");
        assert_eq!((at("labour day", "AU"), at("bastille day in canada", "US")), ("-".into(), "-".into()));
    }

    #[test]
    fn knows_which_one_is_meant() {
        assert_eq!(at("christmas", "US"), "Christmas 2026-12-25");
        assert_eq!(at("christmas eve", "US"), "Christmas Eve 2026-12-24");
        assert_eq!(at("easter last year", "US"), "Easter Sunday 2025-04-20");
        assert_eq!(at("last easter", "US"), "Easter Sunday 2026-04-05");
        assert_eq!(at("st. patrick’s day in 2030", "IE"), "Saint Patrick's Day 2030-03-17");
        assert_eq!(at("the 4th of july", "US"), "the Fourth of July 2027-07-04");
        for no in ["dinner", "christmas dinner", "day", "my birthday", "next year", "in 2027", ""] {
            assert_eq!(at(no, "US"), "-", "{no}");
        }
    }

    #[test]
    fn calendars_that_follow_the_moon() {
        let y = |name: &str, year: i32| find(&format!("{name} {year}"), Date::new(2026, 1, 1).unwrap(), None).unwrap().date.to_string();
        assert_eq!((y("chinese new year", 2025), y("chinese new year", 2033), y("chinese new year", 2034)), ("2025-01-29".into(), "2033-01-31".into(), "2034-02-19".into()));
        assert_eq!((y("diwali", 2023), y("diwali", 2024), y("diwali", 2026)), ("2023-11-12".into(), "2024-10-31".into(), "2026-11-08".into()));
        assert_eq!((y("rosh hashanah", 2026), y("yom kippur", 2025), y("hanukkah", 2024), y("passover", 2026), y("purim", 2024)), ("2026-09-12".into(), "2025-10-02".into(), "2024-12-26".into(), "2026-04-02".into(), "2024-03-24".into()));
    }

    #[test]
    fn every_rule_works() {
        for r in rows(RULES) {
            assert!(r[2] == "varies" || (2020..2060).all(|y| !days(r[2], y).is_empty() || r[2].starts_with("islamic")), "{r:?}");
            assert!(r[3] == "*" || r[3].split(',').all(|c| country(c).is_some()), "{r:?}");
        }
    }
}
