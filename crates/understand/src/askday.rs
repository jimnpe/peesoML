//! Questions about holidays: "when is Easter next year", "what day does Christmas fall on",
//! "how many days until Thanksgiving". The dates come from `holiday`.

use crate::calendar::{Date, Moment};
use crate::holiday::{self, Holiday};
use crate::question::strip_talk;
use crate::shape::strip_end;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wants {
    Date,
    Days,
    Weeks,
}

/// Before and after the name; the first that fits wins.
const SHAPES: [(Wants, &str, &str); 28] = [
    (Wants::Date, "when", "is|was|falls|starts|begins"),
    (Wants::Date, "when is", "celebrated"),
    (Wants::Date, "when is", ""),
    (Wants::Date, "when are", ""),
    (Wants::Date, "when was", ""),
    (Wants::Date, "when will", "be"),
    (Wants::Date, "when does", "fall|start|begin|happen"),
    (Wants::Date, "when did", "fall|start|begin|happen"),
    (Wants::Date, "when do we celebrate", ""),
    (Wants::Date, "what is the day|date of|for", ""),
    (Wants::Date, "what|which day|date|weekday does|did", "fall|start|begin [on]"),
    (Wants::Date, "on what|which day|date|weekday does|did", "fall|start|begin"),
    (Wants::Date, "what|which day|date|weekday will", "be [on]"),
    (Wants::Date, "what|which day of the week is|was", "[on]"),
    (Wants::Date, "what|which day|date|weekday is|was", "[on]"),
    (Wants::Date, "what day of the week does|did", "fall [on]"),
    (Wants::Date, "[on] what|which day|date|weekday is|was", ""),
    (Wants::Days, "how many [more] days|sleeps [left] until|till|to|before", ""),
    (Wants::Days, "how many [more] days|sleeps is|are it|there|left [left] until|till|to|before", ""),
    (Wants::Days, "how long [is] [it] until|till|before", ""),
    (Wants::Days, "how far away|off is", ""),
    (Wants::Days, "how far is", "away|off"),
    (Wants::Days, "how many [more] days away|off is", ""),
    (Wants::Days, "[the] days [left] until|till|to|before", ""),
    (Wants::Days, "how soon is", ""),
    (Wants::Weeks, "how many [more] weeks [left] until|till|to|before", ""),
    (Wants::Weeks, "how many [more] weeks is|are it|there|left [left] until|till|to|before", ""),
    (Wants::Weeks, "how many [more] weeks away|off is", ""),
];

/// How many of the `words` a shape takes from the start.
fn starts(shape: &str, words: &[String]) -> Option<usize> {
    fn walk(parts: &[&str], words: &[String], taken: usize) -> Option<usize> {
        let Some((part, rest)) = parts.split_first() else { return Some(taken) };
        let inner = part.strip_prefix('[').and_then(|p| p.strip_suffix(']'));
        let fits = words.first().is_some_and(|w| inner.unwrap_or(part).split('|').any(|c| c == w));
        fits.then(|| walk(rest, &words[1..], taken + 1)).flatten().or_else(|| inner.and_then(|_| walk(rest, words, taken)))
    }
    walk(&shape.split(' ').filter(|p| !p.is_empty()).collect::<Vec<_>>(), words, 0)
}

/// The holiday a line asks about and what it wants to know of it. `home`: the user's country.
pub fn read(line: &str, now: Moment, home: Option<&str>) -> Option<(Wants, Holiday)> {
    let mut w = strip_talk(line);
    strip_end(&mut w, &["please", "exactly", "from now", "from today", "anyway", "again"]);
    // "What day does Christmas fall on this year?": the year belongs to the name.
    let n = w.len();
    let year = match w.get(n.saturating_sub(2)..).unwrap_or(&[]) {
        [which, y] if y == "year" && matches!(which.as_str(), "this" | "next" | "last") => w.split_off(n - 2).join(" "),
        [.., y] if n > 2 && y.len() == 4 && y.parse::<u16>().is_ok() => w.split_off(n - 1).join(" "),
        _ => String::new(),
    };
    if !year.is_empty() {
        strip_end(&mut w, &["in"]);
    }
    SHAPES.iter().find_map(|&(wants, before, after)| {
        let rest = &w[starts(before, &w)?..];
        let end = (1..=rest.len()).find(|&n| starts(after, &rest[n..]) == Some(rest.len() - n))?;
        let name = format!("{} {year}", rest[..end].join(" "));
        let name = name.trim_end();
        let past = w[..2.min(w.len())].iter().any(|x| x == "was" || x == "did");
        let last = (past && year.is_empty()).then(|| holiday::find(&format!("last {name}"), now.date, home)).flatten();
        Some((wants, last.or_else(|| holiday::find(name, now.date, home))?))
    })
}

/// "3 weeks and 2 days", "5 days", "1 week".
pub fn span(wants: Wants, from: Date, to: Date) -> String {
    let count = |n: i64, unit: &str| format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
    let days = to.days() - from.days();
    match (wants, days / 7, days % 7) {
        (Wants::Weeks, 1.., 0) => count(days / 7, "week"),
        (Wants::Weeks, w @ 1.., d) => format!("{} and {}", count(w, "week"), count(d, "day")),
        _ => count(days, "day"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_about_holidays_and_nothing_else() {
        let now = Moment { date: Date::new(2026, 12, 22).unwrap(), time: (20, 5, 0) };
        let ask = |l: &str| read(l, now, Some("US")).map(|(w, h)| (w, h.name, h.date.to_string()));
        let is = |w, n: &str, d: &str| Some((w, n.to_string(), d.to_string()));
        assert_eq!(ask("When is Easter?"), is(Wants::Date, "Easter Sunday", "2027-03-28"));
        assert_eq!(ask("hey, do you know when thanksgiving is next year"), is(Wants::Date, "Thanksgiving", "2027-11-25"));
        assert_eq!(ask("what day does christmas fall on this year?"), is(Wants::Date, "Christmas", "2026-12-25"));
        assert_eq!(ask("What date is Mother's Day in the UK"), is(Wants::Date, "Mother's Day in the United Kingdom", "2027-03-07"));
        assert_eq!(ask("when was easter"), is(Wants::Date, "Easter Sunday", "2026-04-05"));
        assert_eq!(ask("how many days until new year's eve?"), is(Wants::Days, "New Year's Eve", "2026-12-31"));
        assert_eq!(ask("how many weeks till halloween"), is(Wants::Weeks, "Halloween", "2027-10-31"));
        for l in ["when is dinner", "what is christmas", "why is easter on a sunday", "when is my birthday", "how many days are in a year", "how long until the train", "when was christmas invented", "how many days until 5 may"] {
            assert_eq!(ask(l), None, "{l}");
        }
        let day = |n| now.date.plus(n);
        assert_eq!((span(Wants::Weeks, now.date, day(15)), span(Wants::Days, now.date, day(1)), span(Wants::Weeks, now.date, day(3))), ("2 weeks and 1 day".into(), "1 day".into(), "3 days".into()));
    }
}
