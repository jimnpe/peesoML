//! Days, weeks, months and years: "tomorrow", "next Tuesday", "the 3rd of March 2027", "in two
//! weeks", "first Monday of October".

use crate::amount::{self, DAY, YEAR};
use crate::calendar::{Date, MONTHS, Moment, WEEKDAYS};
use crate::number;
use crate::token::{Token, say};
use crate::when::{Day, Grain};

fn day(date: Date, grain: Grain, relative: bool) -> Day {
    Day { date, grain, relative, time: None }
}

/// 0 for Monday. Short names that are also words ("sun", "sat", "wed") need a sign or a
/// preposition to count.
fn weekday(t: &[Token], i: usize) -> Option<(i64, usize)> {
    let w = t.get(i)?.word();
    if let Some(n) = WEEKDAYS.iter().position(|d| *d == w || w.strip_suffix("'s").or(w.strip_suffix('s')) == Some(d)) {
        return Some((n as i64, i + 1));
    }
    let n = ["mon", "tue|tues", "wed", "thu|thur|thurs", "fri", "sat", "sun"].iter().position(|d| d.split('|').any(|x| x == w))?;
    let dot = t.get(i + 1) == Some(&Token::Sign('.'));
    let named = !matches!(n, 0 | 2 | 5 | 6) || dot || matches!(t.get(i + 1), Some(Token::Sign(',') | Token::Digits(..))) || (i > 0 && matches!(t[i - 1].word(), "on" | "next" | "last" | "this"));
    named.then_some((n as i64, if dot { i + 2 } else { i + 1 }))
}

fn month(t: &[Token], i: usize) -> Option<(u32, usize)> {
    let w = t.get(i)?.word();
    let n = MONTHS.iter().position(|m| *m == w || (w.len() == 3 && m.starts_with(w)) || (w == "sept" && *m == "september"))?;
    Some((n as u32 + 1, if w.len() <= 4 && t.get(i + 1) == Some(&Token::Sign('.')) { i + 2 } else { i + 1 }))
}

/// A year in digits, after an optional comma or "of"; two digits only when `short`.
fn year(t: &[Token], i: usize, short: bool) -> Option<(i32, usize)> {
    let j = if t.get(i) == Some(&Token::Sign(',')) { i + 1 } else { say(t, i, "of|in").unwrap_or(i) };
    match t.get(j)? {
        Token::Digits(n, s) if s.len() == 4 && (1000.0..3000.0).contains(n) => {
            let timed = matches!(t.get(j + 1), Some(Token::Sign(':'))) || matches!(t.get(j + 1).map(Token::word), Some("am" | "pm"));
            (!timed).then_some((*n as i32, j + 1))
        }
        Token::Digits(n, s) if short && s.len() == 2 && j == i && !matches!(t.get(j + 1), Some(Token::Sign(':'))) && t.get(j + 1).is_none() => Some((2000 + *n as i32, j + 1)),
        _ => None,
    }
}

/// The coming day with this month and day, today included.
fn coming(m: u32, d: u32, now: Date) -> Option<Date> {
    let this = Date::new(now.y, m, d);
    this.filter(|x| *x >= now).or_else(|| (1..=8).find_map(|n| Date::new(now.y + n, m, d)))
}

fn day_number(t: &[Token], i: usize) -> Option<(u32, usize)> {
    number::ordinal(t, i).or_else(|| match t.get(i)? {
        Token::Digits(n, s) if s.len() <= 2 => Some((*n as u32, i + 1)),
        _ => None,
    })
    .filter(|n| (1..=31).contains(&n.0) && t.get(n.1) != Some(&Token::Sign(':')))
}

/// "March 3rd 2027", "the 3rd of March", "14 April 2015".
fn in_month(t: &[Token], i: usize, now: Date) -> Option<(Day, usize)> {
    let i = say(t, i, "the").unwrap_or(i);
    let (m, d, j) = match month(t, i) {
        Some((m, j)) => {
            let (d, j) = day_number(t, say(t, j, "the").unwrap_or(j))?;
            // "3 days in march 5pm": a number that is a time is no day.
            if say(t, j, "am|pm").is_some() {
                return None;
            }
            (m, d, j)
        }
        None => {
            let (d, j) = day_number(t, i)?;
            let j = say(t, j, "day of").or_else(|| say(t, j, "of")).unwrap_or(j);
            let (m, j) = month(t, j)?;
            (m, d, j)
        }
    };
    match year(t, j, true) {
        Some((y, k)) => Some((day(Date::new(y, m, d)?, Grain::Day, false), k)),
        None => Some((day(coming(m, d, now)?, Grain::Day, false), j)),
    }
}

/// "2015-03-03", "2014-10", "25/12/2015" when only one reading is a date.
fn in_digits(t: &[Token], i: usize) -> Option<(Day, usize)> {
    let n = |k: usize| match t.get(k) {
        Some(Token::Digits(n, s)) if !s.contains('.') => Some((*n as u32, s.len())),
        _ => None,
    };
    // Not from the middle of a longer one ("3/4/2026").
    if i > 0 && matches!(t[i - 1], Token::Sign('-' | '/')) {
        return None;
    }
    let sep = t.get(i + 1).filter(|s| matches!(s, Token::Sign('-' | '/')))?;
    let ((a, la), (b, lb)) = (n(i)?, n(i + 2)?);
    let third = (t.get(i + 3) == Some(sep)).then(|| n(i + 4)).flatten();
    if la == 4 {
        return match third {
            Some((d, _)) => Some((day(Date::new(a as i32, b, d)?, Grain::Day, false), i + 5)),
            None => Some((day(Date::new(a as i32, b, 1)?, Grain::Month, false), i + 3)),
        };
    }
    if lb == 4 && third.is_none() {
        return Some((day(Date::new(b as i32, a, 1)?, Grain::Month, false), i + 3));
    }
    let (y, ly) = third?;
    let y = if ly == 4 { y as i32 } else { 2000 + y as i32 };
    let (dm, md) = (Date::new(y, b, a), Date::new(y, a, b));
    let one = if dm == md || md.is_none() { dm } else if dm.is_none() { md } else { None };
    Some((day(one?, Grain::Day, false), i + 5))
}

/// "next week", "last month", "this year", "next March".
fn next_last(t: &[Token], i: usize, now: Date) -> Option<(Day, usize)> {
    let i = say(t, i, "the").unwrap_or(i);
    let (step, j) = [("this|current", 0), ("next|following|upcoming|coming", 1), ("last|past|previous", -1)].iter().find_map(|(w, n)| say(t, i, w).map(|j| (*n, j)))?;
    if let Some(k) = say(t, j, "week|wk") {
        return Some((day(now.monday().plus(7 * i64::from(step)), Grain::Week, true), k));
    }
    let first = Date { d: 1, ..now };
    if let Some(k) = say(t, j, "month") {
        return Some((day(first.plus_months(step), Grain::Month, true), k));
    }
    if let Some(k) = say(t, j, "year|yr") {
        return Some((day(Date { m: 1, y: now.y + step, d: 1 }, Grain::Year, true), k));
    }
    if let Some((w, k)) = weekday(t, j) {
        let ahead = (w - now.weekday()).rem_euclid(7);
        let to = match step {
            0 => if ahead == 0 { 7 } else { ahead },
            1 => 7 - now.weekday() + w,
            _ => if ahead == 0 { -7 } else { ahead - 7 },
        };
        // "last Monday of March" is another rule's.
        return say(t, k, "of|in").is_none().then_some((day(now.plus(to), Grain::Day, true), k));
    }
    let (m, k) = month(t, j)?;
    let this = Date { m, d: 1, ..now };
    let y = match step {
        0 => 0,
        1 => i32::from(m <= now.m),
        _ => -i32::from(m >= now.m),
    };
    (day_number(t, k).is_none()).then_some((day(Date { y: now.y + y, ..this }, Grain::Month, true), k))
}

/// "first Monday of October 2014", "last day of May", "20th of next month".
fn nth(t: &[Token], i: usize, now: Date) -> Option<(Day, usize)> {
    let i = say(t, i, "the").unwrap_or(i);
    let (n, j) = number::ordinal(t, i).map(|(n, j)| (i64::from(n), j)).or_else(|| say(t, i, "last").map(|j| (-1, j))).or_else(|| day_number(t, i).map(|(n, j)| (i64::from(n), j)))?;
    let (w, j) = weekday(t, j).map_or((None, say(t, j, "day").unwrap_or(j)), |(w, j)| (Some(w), j));
    let j = say(t, j, "of|in")?;
    let (first, relative, j) = if let Some((m, k)) = month(t, j) {
        match year(t, k, false) {
            Some((y, e)) => (Date::new(y, m, 1)?, false, e),
            None => (Date { y: now.y + i32::from(m < now.m), m, d: 1 }, false, k),
        }
    } else if let Some(k) = say(t, j, "the month") {
        (Date { d: 1, ..now }, true, k)
    } else {
        let (d, k) = next_last(t, j, now).filter(|d| d.0.grain == Grain::Month)?;
        (d.date, true, k)
    };
    let date = match (w, n) {
        (Some(w), -1) => {
            let end = first.month_end();
            end.plus(-(end.weekday() - w).rem_euclid(7))
        }
        (Some(w), n) => first.plus((w - first.weekday()).rem_euclid(7) + 7 * (n - 1)),
        (None, -1) => first.month_end(),
        (None, n) => Date::new(first.y, first.m, n as u32)?,
    };
    ((date.y, date.m) == (first.y, first.m)).then_some((day(date, Grain::Day, relative), j))
}

/// "in 3 days", "2 weeks ago", "a day from now", "two Thursdays ago".
fn counted(t: &[Token], i: usize, now: Moment) -> Option<(Day, usize)> {
    let ahead = say(t, i, "in|within");
    let j = ahead.map_or(i, |j| say(t, j, "about|around").unwrap_or(j));
    if let Some((n, k)) = number::at(t, j).filter(|n| n.0.fract() == 0.0 && (1.0..60.0).contains(&n.0))
        && let Some((w, k)) = weekday(t, k)
    {
        let to = (w - now.date.weekday()).rem_euclid(7);
        let n = n as i64;
        if let Some(e) = say(t, k, "ago|back") {
            return Some((day(now.date.plus(if to == 0 { -7 * n } else { to - 7 * n }), Grain::Day, true), e));
        }
        return say(t, k, "from now").map(|e| (day(now.date.plus(if to == 0 { 7 * n } else { to + 7 * (n - 1) }), Grain::Day, true), e));
    }
    let (d, k) = amount::duration(t, j)?;
    let (sign, k) = match ahead {
        Some(_) => (1, k),
        None => say(t, k, "from now|today").or_else(|| say(t, k, "from right now")).or_else(|| say(t, k, "hence")).map(|e| (1, e)).or_else(|| say(t, k, "ago|back").map(|e| (-1, e)))?,
    };
    if d.grain < DAY {
        let m = now.plus(i64::from(sign) * d.seconds as i64).month_shift(sign * d.months as i32);
        return Some((Day { date: m.date, grain: Grain::Moment, relative: true, time: Some(m.time) }, k));
    }
    let date = now.date.plus_months(sign * d.months as i32).plus(i64::from(sign) * (d.seconds / f64::from(DAY)) as i64);
    let years = d.grain == YEAR && !t[j..k].iter().any(|x| x.word() == "today");
    Some(if years { (day(Date { d: 1, ..date }, Grain::Month, true), k) } else { (day(date, Grain::Day, true), k) })
}

pub fn read(t: &[Token], i: usize, now: Moment) -> Option<(Day, usize)> {
    let today = now.date;
    if let Some(j) = say(t, i, "right|just now").or_else(|| say(t, i, "now")) {
        return Some((Day { date: today, grain: Grain::Moment, relative: true, time: Some(now.time) }, j));
    }
    let named = [("the day after tomorrow", 2), ("day after tomorrow", 2), ("the day before yesterday", -2), ("day before yesterday", -2), ("today", 0), ("tomorrow|tomorrows", 1), ("yesterday", -1)];
    if let Some((n, j)) = named.iter().find_map(|(w, n)| say(t, i, w).map(|j| (*n, j))) {
        return Some((day(today.plus(n), Grain::Day, true), j));
    }
    if let Some(d) = counted(t, i, now) {
        return Some(d);
    }
    let i = say(t, i, "on|around|by").unwrap_or(i);
    if let Some(d) = in_digits(t, i).or_else(|| nth(t, i, today)).or_else(|| in_month(t, i, today)).or_else(|| next_last(t, i, today)) {
        return Some(d);
    }
    if let Some((w, j)) = weekday(t, i) {
        // "Monday, Feb 18", "Tuesday the 19th": the date says which.
        let k = if t.get(j) == Some(&Token::Sign(',')) { j + 1 } else { j };
        if let Some((d, e)) = in_month(t, k, today) {
            // Without a year, the nearest one in which that date is that weekday.
            let mut years: Vec<Date> = (-6..=6).filter_map(|n| Date::new(d.date.y + n, d.date.m, d.date.d)).filter(|x| x.weekday() == w).collect();
            years.sort_by_key(|x| (x.days() - today.days()).abs());
            let fixed = year(t, e - 1, true).is_some() && matches!(t.get(e - 1), Some(Token::Digits(_, s)) if s.len() == 4);
            return Some((Day { date: if fixed { d.date } else { *years.first()? }, ..d }, e));
        }
        if let Some((n, e)) = number::ordinal(t, say(t, k, "the").unwrap_or(k)) {
            let date = (0..12).map(|m| Date { d: 1, ..today }.plus_months(m)).filter_map(|f| Date::new(f.y, f.m, n)).find(|d| *d >= today && d.weekday() == w)?;
            return Some((day(date, Grain::Day, false), e));
        }
        let from = say(t, j, "of|from").unwrap_or(j);
        if let Some((d, e)) = next_last(t, from, today).filter(|d| d.0.grain == Grain::Week) {
            return Some((day(d.date.plus(w), Grain::Day, true), e));
        }
        let to = (w - today.weekday() - 1).rem_euclid(7) + 1;
        if let Some(e) = say(t, j, "after next") {
            return Some((day(today.plus(to + 7), Grain::Day, true), e));
        }
        return Some((day(today.plus(to), Grain::Day, false), j));
    }
    // "the 15th": the coming one.
    if let Some((n, j)) = say(t, i, "the").and_then(|j| number::ordinal(t, j)).filter(|(n, j)| (1..=31).contains(n) && t.get(*j).is_none_or(|x| x.word().is_empty()) && t.len() > 1)
        && matches!(t.get(j - 1).map(Token::word), Some("st" | "nd" | "rd" | "th"))
    {
        let date = (0..12).map(|m| Date { d: 1, ..today }.plus_months(m)).filter_map(|f| Date::new(f.y, f.m, n)).find(|d| *d >= today)?;
        return Some((day(date, Grain::Day, false), j));
    }
    // A month needs a year or "in": "may" and "march" are words too.
    let inside = say(t, i, "in|during");
    let j = inside.unwrap_or(i);
    if let Some((m, k)) = month(t, j) {
        if let Some((y, e)) = year(t, k, false) {
            return Some((day(Date::new(y, m, 1)?, Grain::Month, false), e));
        }
        return inside.map(|_| (day(Date { y: today.y + i32::from(m < today.m), m, d: 1 }, Grain::Month, false), k));
    }
    inside.and_then(|j| year(t, j, false)).map(|(y, e)| (y, say(t, e, "ad").unwrap_or(e))).filter(|(_, e)| say(t, *e, "bc").is_none() && t.get(*e).is_none_or(|x| x.word().is_empty())).and_then(|(y, e)| Some((day(Date::new(y, 1, 1)?, Grain::Year, false), e)))
}
