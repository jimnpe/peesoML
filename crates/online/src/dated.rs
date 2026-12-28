//! Dates, places and makers read online: when someone was born or died, where they were born,
//! when something was founded and by whom. Fixed rules over the opening sentences of a lead
//! site's page, as with `lead`: "(born July 1, 2003)", "(14 March 1879 – 18 April 1955)", "born
//! in Calgary", "was founded on February 14, 2005, by Chad Hurley, Jawed Karim, and Steve Chen".
//! What they find is kept as an almanac next to the overlay (see `notes`), so a question about a
//! date asks it the same way as the built-in almanac.

use almanac::Prop;
use almanac::when::When;

use crate::patterns::tokens;

/// Opening sentences these rules read (a lead paragraph).
pub const OPENING: usize = 8;

const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
const FOUNDING: [&str; 10] = ["founded", "established", "launched", "created", "incorporated", "formed", "co-founded", "cofounded", "started", "opened"];
/// Words that may stand inside a name ("Leonardo da Vinci").
const INSIDE: [&str; 6] = ["de", "da", "van", "von", "of", "the"];

/// One fact found: what it says, its value as the almanac writes it ("on 1 July 2003"), and for
/// a date read in a page's box, the box's label for it ("Incorporated").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dated {
    pub prop: Prop,
    pub value: String,
    pub label: Option<String>,
}

fn month(w: &str) -> Option<i64> {
    let w = w.to_lowercase();
    MONTHS.iter().position(|m| *m == w || w.len() >= 3 && m.starts_with(&w) && w.len() <= 4).map(|i| i as i64 + 1)
}

fn number(w: &str, range: std::ops::RangeInclusive<i64>) -> Option<i64> {
    w.parse::<i64>().ok().filter(|n| range.contains(n))
}

/// A date at token `i`: "July 1, 2003", "1 July 2003", "July 2003" or "2003". Returns it and how
/// many tokens it took.
pub fn date_at(t: &[String], i: usize) -> Option<(When, usize)> {
    let w = |k: usize| t.get(i + k).map_or("", String::as_str);
    let year = |s: &str| number(s, 1..=2100);
    let made = |y: i64, m: i64, d: i64, p: u8| When::read(&format!("{y:04}-{m:02}-{d:02}"), p, false);
    if let Some(m) = month(w(0)) {
        if let (Some(d), true) = (number(w(1), 1..=31), w(2) == ",")
            && let Some(y) = year(w(3))
        {
            return Some((made(y, m, d, 11)?, 4));
        }
        if let (Some(d), Some(y)) = (number(w(1), 1..=31), year(w(2))) {
            return Some((made(y, m, d, 11)?, 3));
        }
        return year(w(1)).and_then(|y| Some((made(y, m, 1, 10)?, 2)));
    }
    if let (Some(d), Some(m)) = (number(w(0), 1..=31), month(w(1)))
        && let Some(y) = year(w(2))
    {
        return Some((made(y, m, d, 11)?, 3));
    }
    (w(0).len() == 4).then(|| year(w(0))).flatten().and_then(|y| Some((made(y, 1, 1, 9)?, 1)))
}

/// The first date within `reach` tokens from `i`.
fn date_after(t: &[String], i: usize, reach: usize) -> Option<When> {
    (i..(i + reach).min(t.len())).find_map(|k| date_at(t, k)).map(|d| d.0)
}

fn capital(w: &str) -> bool {
    w.chars().next().is_some_and(char::is_uppercase)
}

/// The names from token `i`: "Chad Hurley, Jawed Karim, and Steve Chen".
fn names_from(t: &[String], mut i: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    while let Some(w) = t.get(i) {
        let next_cap = t.get(i + 1).is_some_and(|n| capital(n));
        if capital(w) && month(w).is_none() || !cur.is_empty() && INSIDE.contains(&w.as_str()) && next_cap {
            cur.push(w);
        } else if matches!(w.as_str(), "," | "and") && !cur.is_empty() {
            out.push(cur.join(" "));
            cur.clear();
        } else if !(matches!(w.as_str(), "and") && cur.is_empty() && !out.is_empty()) {
            break;
        }
        i += 1;
    }
    if !cur.is_empty() {
        out.push(cur.join(" "));
    }
    out
}

/// The place from token `i`: the first name there, without its region ("Calgary, Alberta").
fn place_from(t: &[String], i: usize) -> Option<String> {
    names_from(t, i).into_iter().next()
}

/// Whether a sentence is about the page's subject: it starts with "It", "She", or with words of
/// the subject.
fn about(t: &[String], subject: &str) -> bool {
    let first = t.first().map_or(String::new(), |w| w.to_lowercase());
    ["it", "he", "she", "they", "the"].contains(&first.as_str()) || subject.split(' ').any(|s| s == first)
}

/// Whether the words before a verb name the subject itself, not a part of it ("The Cyrillic
/// version of Wug Script was created…"): a pronoun, the subject's name, or "the" and a word
/// or two ("the band").
fn whole_subject(before: &[String], subject: &str) -> bool {
    let mut w: Vec<&str> = before.iter().map(String::as_str).filter(|x| x.chars().any(char::is_alphanumeric)).collect();
    while w.last().is_some_and(|l| ["was", "were", "is", "been", "has", "have", "officially", "originally", "first"].contains(l)) {
        w.pop();
    }
    let named = |n: &[&str]| n.join(" ") == subject.strip_prefix("the ").unwrap_or(subject);
    match w.split_first() {
        Some((&"the", rest)) => rest.len() <= 2 || named(rest),
        _ => w.len() == 1 && ["it", "he", "she", "they"].contains(&w[0]) || named(&w),
    }
}

/// The facts the opening sentences of a page on `subject` (lower case) give.
pub fn dated(sentences: &[String], subject: &str) -> Vec<Dated> {
    let mut out: Vec<Dated> = Vec::new();
    let mut push = |prop: Prop, value: String| {
        let single = matches!(prop, Prop::Born | Prop::Died | Prop::BornIn | Prop::Founded);
        if !(single && out.iter().any(|d| d.prop == prop)) && !out.iter().any(|d| d.prop == prop && d.value == value) {
            out.push(Dated { prop, value, label: None });
        }
    };
    for (n, s) in sentences.iter().take(OPENING).enumerate() {
        let t = tokens(s);
        let low: Vec<String> = t.iter().map(|w| w.to_lowercase()).collect();
        // The bracket after the name in the opening sentence: "(born …)" or "(date – date)".
        if n < 2
            && let Some(open) = low.iter().position(|w| w == "(")
        {
            let close = low.iter().skip(open).position(|w| w == ")").map_or(low.len(), |c| open + c);
            let inside = &t[open + 1..close];
            if let Some(b) = inside.iter().position(|w| w.eq_ignore_ascii_case("born")) {
                if let Some(d) = date_after(inside, b + 1, 8) {
                    push(Prop::Born, d.say());
                }
            } else if let Some(dash) = inside.iter().position(|w| matches!(w.as_str(), "–" | "-" | "—")) {
                let full = |k: usize| date_at(inside, k).filter(|d| d.0.exact > almanac::when::Exact::Year);
                let before = (0..dash).find_map(full).map(|d| d.0);
                let after = date_after(inside, dash + 1, 4);
                if let (Some(b), Some(d)) = (before, after) {
                    push(Prop::Born, b.say());
                    push(Prop::Died, d.say());
                }
            }
        }
        for i in 0..t.len() {
            let w = low[i].as_str();
            if w == "born" {
                // "born in Calgary", "born on 1 July 2003 in Calgary".
                if let Some(at) = (i + 1..(i + 9).min(t.len())).find(|&k| low[k] == "in" && t.get(k + 1).is_some_and(|x| capital(x) && month(x).is_none() && date_at(&t, k + 1).is_none())) {
                    push(Prop::BornIn, place_from(&t, at + 1).unwrap_or_default());
                }
                if low.get(i + 1).is_some_and(|x| x == "on") && let Some(d) = date_after(&t, i + 2, 4) {
                    push(Prop::Born, d.say());
                }
            }
            let passive = i > 0 && matches!(low[i - 1].as_str(), "was" | "were" | "is" | "been" | "officially" | "originally" | "first");
            if FOUNDING.contains(&w) && passive && about(&t, subject) && whole_subject(&low[..i], subject) {
                if low.get(i + 1).is_some_and(|x| x == "in" || x == "on") && let Some(d) = date_after(&t, i + 2, 4) {
                    push(Prop::Founded, d.say());
                }
                if let Some(by) = (i + 1..(i + 12).min(t.len())).find(|&k| low[k] == "by") {
                    for name in names_from(&t, by + 1).into_iter().filter(|n| n.split(' ').count() <= 4) {
                        push(Prop::Founder, name);
                    }
                }
            }
        }
    }
    out.retain(|d| !d.value.is_empty());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(s: &[&str], subject: &str) -> Vec<(Prop, String)> {
        dated(&s.iter().map(|s| s.to_string()).collect::<Vec<_>>(), subject).into_iter().map(|d| (d.prop, d.value)).collect()
    }

    #[test]
    fn dates_places_founders() {
        let t = |s: &str| tokens(s);
        assert_eq!(date_at(&t("July 1, 2003"), 0).map(|d| (d.0.say(), d.1)), Some(("on 1 July 2003".into(), 4)));
        assert_eq!(date_at(&t("14 March 1879"), 0).map(|d| d.0.say()), Some("on 14 March 1879".into()));
        assert_eq!(date_at(&t("in 1998"), 1).map(|d| d.0.say()), Some("in 1998".into()));
        assert_eq!(read(&["Tate Rosner McRae (born July 1, 2003) is a Canadian singer-songwriter and dancer.", "Born in Calgary, Alberta, she began dancing."], "tate mcrae"), [(Prop::Born, "on 1 July 2003".into()), (Prop::BornIn, "Calgary".into())]);
        assert_eq!(read(&["Albert Einstein (14 March 1879 – 18 April 1955) was a German-born theoretical physicist."], "albert einstein"), [(Prop::Born, "on 14 March 1879".into()), (Prop::Died, "on 18 April 1955".into())]);
        let yt = read(&["YouTube is an American online video sharing platform owned by Google.", "YouTube was founded on February 14, 2005, by Chad Hurley, Jawed Karim, and Steve Chen, who were employees of PayPal."], "youtube");
        assert_eq!(yt, [(Prop::Founded, "on 14 February 2005".into()), (Prop::Founder, "Chad Hurley".into()), (Prop::Founder, "Jawed Karim".into()), (Prop::Founder, "Steve Chen".into())]);
        assert!(read(&["Wug (1990–2000) was a band.", "Ada Blick was founded in spirit."], "wug").is_empty());
        // A part of it isn't it.
        assert!(read(&["Wug Script is a typeface.", "The Cyrillic version of Wug Script was created in 1993."], "wug script").is_empty());
        assert_eq!(read(&["Wug Script was officially created in 1969."], "wug script"), [(Prop::Founded, "in 1969".into())]);
    }
}
