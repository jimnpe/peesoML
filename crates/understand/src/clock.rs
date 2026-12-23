//! Clock times: "3pm", "15:30", "half past 3 pm", "a quarter to noon", "3 in the morning".

use crate::number;
use crate::token::{Token, say};

/// The part of the day that settles whether 8 is morning or evening.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Half {
    Morning,
    Afternoon,
    Evening,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    h: u32,
    m: u32,
    s: u32,
    /// Morning or afternoon was said, or the hour leaves no doubt.
    sure: bool,
}

impl Clock {
    /// Hours, minutes, seconds. An unsure hour follows the part of the day, or else is the next
    /// time from `now` the clock shows it.
    pub fn at(self, half: Option<Half>, now: Option<(u32, u32, u32)>) -> (u32, u32, u32) {
        let mut h = self.h;
        if !self.sure {
            let later = (h % 12 + 12, self.m, self.s);
            h = match half {
                Some(Half::Morning) => h % 12,
                Some(_) => later.0,
                None => match now {
                    Some(n) if (h % 12, self.m, self.s) <= n && later > n => later.0,
                    _ => h,
                },
            };
        }
        (h, self.m, self.s)
    }
}

/// "am", "p.m.", "a m"; the short "p" only when `short`. True for afternoon.
fn am_pm(t: &[Token], i: usize, short: bool) -> Option<(bool, usize)> {
    let i = say(t, i, "in the").filter(|j| say(t, *j, "am|pm").is_some()).unwrap_or(i);
    if let Some(j) = say(t, i, "am|pm") {
        return Some((t[i].word() == "pm", j));
    }
    let j = say(t, i, "a|p")?;
    let pm = t[i].word() == "p";
    let dot = |k: usize| if t.get(k) == Some(&Token::Sign('.')) { k + 1 } else { k };
    match say(t, dot(j), "m") {
        Some(k) => Some((pm, dot(k))),
        None => (short && t.get(j).is_none_or(|n| n.word().is_empty())).then_some((pm, dot(j))),
    }
}

/// A plain whole number below `below`: digits or number words, never "a few".
fn count(t: &[Token], i: usize, below: u32) -> Option<(u32, usize)> {
    if matches!(t.get(i)?.word(), "a" | "an" | "few" | "couple" | "minus" | "negative" | "point") {
        return None;
    }
    if let Token::Digits(n, s) = t.get(i)? {
        return (n.fract() == 0.0 && !s.contains('.') && s.len() <= 2 && *n < f64::from(below)).then_some((*n as u32, i + 1));
    }
    number::at(t, i).filter(|(n, _)| n.fract() == 0.0 && *n >= 0.0 && *n < f64::from(below)).map(|(n, j)| (n as u32, j))
}

fn hour(h: u32, m: u32, s: u32, pm: Option<bool>) -> Option<Clock> {
    if pm.is_some() && !(1..=12).contains(&h) {
        return None;
    }
    let sure = pm.is_some() || h == 0 || h > 12;
    let h = match pm {
        Some(true) => h % 12 + 12,
        Some(false) => h % 12,
        None => h,
    };
    Some(Clock { h, m, s, sure })
}

fn named(t: &[Token], i: usize) -> Option<(Clock, usize)> {
    let noon = |h| Clock { h, m: 0, s: 0, sure: true };
    say(t, i, "noon|midday").or_else(|| say(t, i, "mid day")).map(|j| (noon(12), j)).or_else(|| say(t, i, "midnight").map(|j| (noon(0), j)))
}

/// The time that starts at `i`. `near`: a day or part of the day stands next to it, so a bare
/// "at 3" or "@ 10" is meant as a time.
pub fn read(t: &[Token], i: usize, near: bool) -> Option<(Clock, usize)> {
    // Another time zone would need a conversion, so such a time isn't read at all.
    const ZONES: &str = "utc|gmt|pst|pdt|mst|mdt|cst|cdt|est|edt|bst|cet|cest|ist|jst|aest";
    clock(t, i, near).filter(|(_, j)| say(t, *j, ZONES).is_none())
}

fn clock(t: &[Token], i: usize, near: bool) -> Option<(Clock, usize)> {
    let mut at = false;
    let mut i = i;
    while let Some(j) = say(t, i, "at|for|around|about|by").or_else(|| (t.get(i) == Some(&Token::Sign('@'))).then_some(i + 1)) {
        at |= t[i].word() != "for" && t[i].word() != "about";
        i = j;
    }
    if let Some(n) = named(t, i) {
        return Some(n);
    }
    // "half past 3 pm", "a quarter to noon", "20 minutes past 3pm"
    let lead = say(t, i, "a quarter|half").or_else(|| say(t, i, "quarter|half")).map(|j| (if t[j - 1].word() == "half" { 30 } else { 15 }, j)).or_else(|| count(t, i, 60));
    if let Some((n, j)) = lead {
        let j = say(t, j, "minutes|minute|mins|min").unwrap_or(j);
        let past = say(t, j, "past|after").map(|k| (true, k)).or_else(|| say(t, j, "to|before|till|of").map(|k| (false, k)));
        if let Some((past, k)) = past
            && let Some((c, e)) = named(t, k).or_else(|| simple(t, k, true))
            && c.m == 0
        {
            let total = (c.h * 60 + if past { n } else { 24 * 60 - n }) % (24 * 60);
            return Some((Clock { h: total / 60, m: total % 60, ..c }, e));
        }
    }
    simple(t, i, at || near && matches!(t.get(i), Some(Token::Digits(..))))
}

/// "3pm", "3:15", "15h30", "9:01:10 am", "three o'clock"; a bare hour only when `bare`.
fn simple(t: &[Token], i: usize, bare: bool) -> Option<(Clock, usize)> {
    let sign = |k: usize, c: char| t.get(k) == Some(&Token::Sign(c));
    // "330 p.m."
    if let Some(Token::Digits(n, s)) = t.get(i)
        && s.len() == 3
        && let Some((pm, e)) = am_pm(t, i + 1, true)
    {
        let n = *n as u32;
        return (n % 100 < 60).then(|| hour(n / 100, n % 100, 0, Some(pm))).flatten().map(|c| (c, e));
    }
    let (h, mut j) = count(t, i, 24)?;
    let digits = matches!(t[i], Token::Digits(..));
    let (mut m, mut s, mut clear) = (0, 0, bare);
    if digits && (sign(j, ':') || say(t, j, "h").is_some()) {
        let french = !sign(j, ':');
        match t.get(j + 1) {
            Some(Token::Digits(n, x)) if x.len() == 2 && *n < 60.0 => {
                (m, j) = (*n as u32, j + 2);
                if let (true, Some(Token::Digits(n, x))) = (sign(j, ':'), t.get(j + 1))
                    && x.len() == 2
                    && *n < 60.0
                {
                    (s, j) = (*n as u32, j + 2);
                }
            }
            _ if french && h > 12 => j += 1,
            _ => return None,
        }
        if let Some((pm, e)) = am_pm(t, j, true) {
            return hour(h, m, s, Some(pm)).map(|c| (c, e));
        }
        return Some((Clock { sure: french || h == 0 || h > 12, h, m, s }, j));
    }
    // "nine fifty nine a m", "at three twenty"
    if let Some((n, k)) = count(t, j, 60).filter(|n| n.0 >= 10)
        && (bare || am_pm(t, k, false).is_some())
        && say(t, k, "minutes|minute|mins|hours|days|weeks|months|years").is_none()
    {
        (m, j, clear) = (n, k, true);
    }
    if let Some(k) = say(t, j, "o'clock|oclock|ish") {
        (j, clear) = (k, true);
    }
    if let Some((pm, e)) = am_pm(t, j, bare) {
        return hour(h, m, s, Some(pm)).map(|c| (c, e));
    }
    if m == 0 && say(t, j, "in the morning|afternoon|evening|night").is_some() || say(t, j, "tonight").is_some() || say(t, j, "this|tomorrow|yesterday evening|morning|afternoon|night").is_some() {
        clear = true;
    }
    // "at 3 years" is no time, nor is "at 3.5" or "at 3-4".
    let after = t.get(j);
    let unit = matches!(after, Some(Token::Sign('-' | '/' | '%' | '$' | '.'))) && !matches!(after, Some(Token::Sign('.')) if j + 1 == t.len())
        || crate::amount::duration(t, i).is_some()
        || crate::amount::amount(t, i).is_some();
    (clear && !unit).then(|| hour(h, m, s, None)).flatten().map(|c| (c, j))
}
