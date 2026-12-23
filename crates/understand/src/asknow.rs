//! Questions the machine's clock answers: "what time is it", "what day is it", "what's the date
//! tomorrow", "how many days until 5 May".

use crate::calendar::Moment;
use crate::question::strip_talk;
use crate::shape::fit;
use crate::when::{self, Grain};

/// What to say, by the name of the template and its variables.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Now {
    Time(String),
    /// The day asked about ("tomorrow", "" for today) and its date.
    Date(String, String),
    Month(String),
    Year(String),
    Until(String, i64),
}

const TIME: [&str; 6] = ["what time is it [now|currently]", "what is the [current] time [now]", "what the [current] time is [now]", "what time it is [now]", "the [current] time [please]", "how late is it"];
const DAY: [&str; 10] = [
    "what|which day|date is it [today|now]", "what|which day|date is today", "what is today's|todays|the|today [current] day|date [today|now]", "what is [the] date|day today", "what|which day|date it is [today|now]", "what|which day|date today is",
    "what|which day|date of the week|month is it [today]", "what is the day of the week [today]", "what today's|todays|the [current] date|day is [today|now]",
    "[give|get] [me] today's|todays|the [current] date|day [today]",
];
const MONTH: [&str; 3] = ["what month is it [now]", "what month are we in", "what is the [current] month"];
const YEAR: [&str; 3] = ["what year is it [now]", "what year are we in", "what is the [current] year"];
const THAT: [&str; 9] = [
    "what|which day|date is {x}", "what is the date|day {x}", "what is the date|day on|of|for {x}", "what|which day|date is it {x}", "what|which day|date of the week is {x}", "what|which day|date will it be {x}",
    "what|which day|date it will be {x}", "the date it will be {x}", "{x} what|which day|date will|is it [be]",
];
const UNTIL: [&str; 4] = ["how many days until|till|to|before {x}", "how many days is|are it|there until|till|to|before {x}", "how long until|till|before {x}", "how long is it until|till|before {x}"];

/// "8:24 PM".
pub fn clock((h, m, _): (u32, u32, u32)) -> String {
    format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "AM" } else { "PM" })
}

pub fn read(line: &str, now: Moment) -> Option<Now> {
    let w = strip_talk(line);
    let any = |shapes: &[&str]| shapes.iter().any(|s| fit(s, &w).is_some());
    let slot = |shapes: &[&str]| shapes.iter().find_map(|s| fit(s, &w)).map(|s| s.x.join(" "));
    if any(&TIME) {
        return Some(Now::Time(clock(now.time)));
    }
    if any(&DAY) {
        return Some(Now::Date(String::new(), now.date.long()));
    }
    if any(&MONTH) {
        return Some(Now::Month(now.date.long().split(' ').skip(2).collect::<Vec<_>>().join(" ")));
    }
    if any(&YEAR) {
        return Some(Now::Year(now.date.y.to_string()));
    }
    let day = |x: &str| when::whole(x, now).filter(|d| d.grain == Grain::Day && d.has_day && d.time.is_none()).map(|d| d.date);
    if let Some(x) = slot(&UNTIL) {
        let days = day(&x)?.days() - now.date.days();
        return (days >= 0).then_some(Now::Until(x, days));
    }
    let x = slot(&THAT)?;
    Some(Now::Date(x.clone(), day(&x)?.long()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::Date;

    #[test]
    fn asks_the_clock_and_nothing_else() {
        let now = Moment { date: Date::new(2026, 12, 22).unwrap(), time: (20, 5, 0) };
        let ask = |l: &str| read(l, now);
        assert_eq!(ask("what time is it?"), Some(Now::Time("8:05 PM".into())));
        assert_eq!(ask("hey, can you tell me what time it is please"), Some(Now::Time("8:05 PM".into())));
        assert_eq!(ask("What day is it?"), Some(Now::Date("".into(), "Tuesday 22 December 2026".into())));
        assert_eq!(ask("what's today's date"), ask("what day is it"));
        assert_eq!(ask("what day is tomorrow"), Some(Now::Date("tomorrow".into(), "Wednesday 23 December 2026".into())));
        assert_eq!(ask("would you let me know the date it will be 3 days from now"), Some(Now::Date("3 days from now".into(), "Friday 25 December 2026".into())));
        assert_eq!(ask("give me the date"), ask("what day is it"));
        assert_eq!(ask("what month is it"), Some(Now::Month("December 2026".into())));
        assert_eq!(ask("how many days until january 1st"), Some(Now::Until("january 1st".into(), 10)));
        for l in ["what time is it in moscow", "what is time", "what day is best", "what is a date", "give me a date", "the day after the party", "how long until the train", "what is the time zone of peru", "how many days are in a year"] {
            assert_eq!(ask(l), None, "{l}");
        }
        assert_eq!((clock((0, 5, 0)), clock((12, 0, 0))), ("12:05 AM".into(), "12:00 PM".into()));
    }
}
