//! Dates and times in a sentence: "next Tuesday", "in 3 days", "March 3rd", "at half past 3 pm".
//! Follows Duckling's English time rules (BSD 3-Clause, see THIRD_PARTY_NOTICES.md), for single
//! days and moments. Left out: intervals ("this weekend"), holidays, and dates that read
//! differently in different countries (3/4/2015).

use crate::calendar::{Date, Moment};
use crate::clock::{self, Clock, Half};
use crate::day;
use crate::number::ordinal;
use crate::token::{Token, say, tokens};

/// How exact a date is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grain {
    Year,
    Month,
    Week,
    Day,
    /// A moment, to the second.
    Moment,
}

/// What a day rule found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Day {
    pub date: Date,
    pub grain: Grain,
    /// Counted from now ("tomorrow", "in 3 weeks"): it means another day when said tomorrow.
    pub relative: bool,
    /// For moments ("in 2 hours").
    pub time: Option<(u32, u32, u32)>,
}

/// A date or time found in a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct When {
    pub date: Date,
    pub grain: Grain,
    pub time: Option<(u32, u32, u32)>,
    pub relative: bool,
    /// A day was named, not only a time.
    pub has_day: bool,
}

/// The first date or time in `line`, counted from `now`.
pub fn find(line: &str, now: Moment) -> Option<When> {
    let t = tokens(line);
    // "the week of October 6th", "the second last day of May": more than one step of counting.
    let far = |i| say(&t, i, "closest|nearest").or_else(|| say(&t, i, "week of|in")).is_some() || ordinal(&t, i).is_some_and(|(_, j)| say(&t, j, "last").is_some());
    if (0..t.len()).any(far) {
        return None;
    }
    (0..t.len()).find_map(|i| read_to(&t, i, now)).map(|w| w.0)
}

/// The date or time that all of `line` says: "next friday", but not "the friday market".
pub fn whole(line: &str, now: Moment) -> Option<When> {
    let t = tokens(line);
    let (found, end) = read_to(&t, 0, now)?;
    (end == t.len()).then_some(found)
}

/// Parts of the day, with the hours they cover.
fn part(t: &[Token], i: usize) -> Option<(Half, bool, usize)> {
    if let Some(j) = say(t, i, "tonight") {
        return Some((Half::Evening, true, j));
    }
    let this = say(t, i, "this");
    let j = this.or_else(|| say(t, i, "in the")).or_else(|| say(t, i, "in|early|late")).unwrap_or(i);
    let (half, j) = [("morning", Half::Morning), ("afternoon", Half::Afternoon), ("evening|night", Half::Evening)].iter().find_map(|(w, h)| say(t, j, w).map(|k| (*h, k)))?;
    Some((half, this.is_some(), j))
}

/// Joins a day, a part of the day and a clock time that stand next to each other.
fn read_to(t: &[Token], start: usize, now: Moment) -> Option<(When, usize)> {
    let (mut found, mut clock, mut half) = (None::<Day>, None::<Clock>, None::<Half>);
    let mut i = start;
    loop {
        let mut j = i;
        while i > start && matches!(t.get(j), Some(Token::Sign(',' | '@'))) {
            j += 1;
        }
        if clock.is_none()
            && let Some((c, k)) = clock::read(t, j, found.is_some() || half.is_some())
        {
            (clock, i) = (Some(c), k);
        } else if found.is_none()
            && let Some((d, k)) = day::read(t, j, now)
        {
            (found, i) = (Some(d), k);
        } else if half.is_none()
            && (i > start || say(t, j, "this|tonight|early|late").is_some())
            && let Some((h, today, k)) = part(t, j)
        {
            if today && found.is_none() {
                found = Some(Day { date: now.date, grain: Grain::Day, relative: true, time: None });
            }
            (half, i) = (Some(h), k);
        } else {
            break;
        }
    }
    let Some(c) = clock else {
        // A part of the day alone is an interval; with a day, the day is what is known.
        let d = found?;
        return Some((When { date: d.date, grain: d.grain, time: d.time, relative: d.relative, has_day: true }, i));
    };
    let day = found.filter(|d| d.time.is_none());
    if day.is_some_and(|d| d.grain == Grain::Week) {
        return None;
    }
    let date = day.map_or(now.date, |d| d.date);
    let time = c.at(half, day.is_none().then_some(now.time));
    let passed = day.is_none() && time <= now.time;
    let found = When { date: if passed { date.plus(1) } else { date }, grain: Grain::Moment, time: Some(time), relative: day.is_some_and(|d| d.relative), has_day: day.is_some() };
    Some((found, i))
}

/// The day a sentence said on `said` means, when it is counted from that day ("my exam is next
/// Tuesday"). `None` for fixed dates, bare weekdays and habits ("every Monday").
pub fn meant_day(sentence: &str, said: Date) -> Option<Date> {
    let t = tokens(sentence);
    if t.iter().any(|x| matches!(x.word(), "every" | "each" | "always" | "usually" | "daily" | "weekly")) {
        return None;
    }
    let w = find(sentence, Moment { date: said, time: (12, 0, 0) })?;
    (w.relative && w.has_day && matches!(w.grain, Grain::Day | Grain::Moment)).then_some(w.date)
}
