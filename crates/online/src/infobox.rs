//! The box of key facts at the top of a Wikipedia page: born, died, founders, and the dates a
//! thing began, each with the box's own label ("Incorporated", "Settled", "Completed"), which
//! the answer says. Only rows whose label is listed here are read, only a date that stands
//! alone at the start of a line is taken ("c. 1850", "1850s" and "1601 or 1602" are not), and
//! nothing but the facts is kept.

use almanac::Prop;

use crate::dated::{Dated, date_at};
use crate::markup::{element_end, lines};
use crate::patterns::tokens;
use crate::population::population;

/// Labels whose dates say when a thing began, in lower case.
const BEGAN: [&str; 28] = [
    "founded", "established", "formed", "incorporated", "settled", "chartered", "built", "construction started", "completed", "opened",
    "inaugurated", "created", "launched", "introduced", "inception", "commissioned", "written", "composed", "year", "released",
    "published", "first published", "premiere", "first flight", "consecrated", "dedicated", "formation", "date released",
];
const FOUNDERS: [&str; 3] = ["founder", "founders", "founded by"];
/// Most founders a box may list here: a longer list is likely not all of them.
const MOST_FOUNDERS: usize = 8;

/// The page's first infobox.
fn table(html: &str) -> Option<&str> {
    let start = html.find("class=\"infobox").and_then(|c| html[..c].rfind("<table"))?;
    Some(&html[start..element_end(html, start)?])
}

/// The (label, lines) rows of the page's first infobox.
pub fn rows(html: &str) -> Vec<(String, Vec<String>)> {
    let Some(table) = table(html) else { return Vec::new() };
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = table[at..].find("class=\"infobox-label") {
        let label_at = at + i;
        let Some(th) = table[..label_at].rfind("<th") else { break };
        let Some(th_end) = element_end(table, th) else { break };
        let Some(td) = table[th_end..].find("<td").map(|d| th_end + d) else { break };
        let Some(td_end) = element_end(table, td) else { break };
        at = td_end;
        // The data cell of the same row only.
        if table[th_end..td].contains("<tr") || !table[td..td_end].contains("infobox-data") {
            continue;
        }
        let label = lines(&table[th..th_end]).join(" ");
        let head = td + table[td..].find('>').map_or(0, |g| g + 1);
        out.push((label, lines(&table[head..td_end])));
    }
    out
}

/// Most words of a note in brackets said with a date: "(reincorporation of holding company in
/// the Netherlands)".
const NOTE_WORDS: usize = 6;

/// The date a line starts with, as an answer says it: "on 28 January 1887", "from 1887 to
/// 1889", "in 1833 (village)". None when the date isn't plain.
fn date_line(line: &str) -> Option<String> {
    date_noted(line).map(|d| d.0)
}

/// The same, and whether a note in brackets after it was left out (too long to say).
fn date_noted(line: &str) -> Option<(String, bool)> {
    let t = tokens(line);
    let (first, n) = date_at(&t, 0)?;
    let rest = &t[n..];
    let w = |k: usize| rest.get(k).map_or("", String::as_str);
    if ["or", "/"].contains(&w(0)) || w(0) == "-" && w(1).len() <= 2 {
        return None;
    }
    if matches!(w(0), "–" | "-" | "—" | "to") {
        let (last, _) = date_at(rest, 1)?;
        let bare = |s: String| s.split_once(' ').map_or(s.clone(), |(_, d)| d.to_string());
        return Some((format!("from {} to {}", bare(first.say()), bare(last.say())), false));
    }
    let mut said = first.say();
    let mut left_out = false;
    if w(0) == "(" && let Some(close) = rest.iter().position(|x| x == ")") {
        let inside = &rest[1..close];
        if (1..=NOTE_WORDS).contains(&inside.len()) && inside.iter().all(|x| x.chars().all(char::is_alphabetic)) && !inside.iter().any(|x| x == "aged") {
            said += &format!(" ({})", inside.join(" "));
        } else {
            left_out = true;
        }
    }
    Some((said, left_out))
}

/// The names in a founders' cell: one a line, or "A, B and C" on one line when each part is a
/// whole name; else the line as it is ("Welf I, Duke of Bavaria", "Wilhelm and Paul Mauser").
fn names(lines: &[String]) -> Vec<String> {
    let split = |l: &String| {
        let parts: Vec<String> = l.split(", ").flat_map(|p| p.split(" and ")).map(str::to_string).collect();
        // "Duke of Dax" after a comma is a title, not another founder.
        let whole = parts.iter().all(|p| p.split(' ').count() >= 2 && !p.contains(" of "));
        if whole { parts } else { vec![l.clone()] }
    };
    let parts = lines.iter().flat_map(split);
    let clean = |p: String| p.split(" (").next().unwrap_or("").trim().to_string();
    let all: Vec<String> = parts.map(clean).filter(|p| p.chars().next().is_some_and(char::is_uppercase) && !p.chars().any(|c| c.is_ascii_digit()) && p.split(' ').count() <= 5).collect();
    if all.len() > MOST_FOUNDERS { Vec::new() } else { all }
}

/// The facts the box gives: how many live there, dates, founders. A date of beginning carries its label; born, died and the
/// birthplace (the line after the date of birth) are read from the rows of those names.
pub fn facts(html: &str) -> Vec<Dated> {
    let mut out: Vec<Dated> = Vec::new();
    let mut push = |prop: Prop, value: String, label: Option<&str>| {
        let single = matches!(prop, Prop::Born | Prop::Died | Prop::BornIn);
        if !value.is_empty() && !(single && out.iter().any(|d| d.prop == prop)) && !out.iter().any(|d| d.prop == prop && d.value == value) {
            out.push(Dated { prop, value, label: label.map(str::to_string) });
        }
    };
    if let Some((n, y)) = table(html).and_then(population) {
        push(Prop::People, format!("{n};{y}"), None);
    }
    for (label, cell) in rows(html) {
        let low = label.to_lowercase();
        match low.as_str() {
            "born" | "died" => {
                let Some(at) = cell.iter().position(|l| date_line(l).is_some()) else { continue };
                let prop = if low == "born" { Prop::Born } else { Prop::Died };
                push(prop, date_line(&cell[at]).unwrap_or_default(), None);
                // The date's line holds nothing but the date and the age.
                let only_date = tokens(&cell[at]).iter().all(|w| date_at(std::slice::from_ref(w), 0).is_some() || w.chars().all(|c| !c.is_alphabetic()) || ["aged", "age"].contains(&w.as_str()) || month_word(w));
                if prop == Prop::Born && only_date && let Some(place) = cell.get(at + 1).filter(|p| date_line(p).is_none()) {
                    push(Prop::BornIn, place.clone(), None);
                }
            }
            l if FOUNDERS.contains(&l) => {
                for n in names(&cell) {
                    push(Prop::Founder, n, None);
                }
            }
            l if BEGAN.contains(&l) => {
                // Of several dates, one whose note can't be said would mislead ("2007").
                let dates: Vec<(String, bool)> = cell.iter().filter_map(|l| date_noted(l)).collect();
                let several = dates.len() > 1;
                for (v, _) in dates.into_iter().filter(|d| !(several && d.1)) {
                    push(Prop::Founded, v, Some(&label));
                }
            }
            _ => {}
        }
    }
    out
}

fn month_word(w: &str) -> bool {
    date_at(&[w.to_string(), "2000".to_string()], 0).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(rows: &[(&str, &str)]) -> String {
        let r: String = rows.iter().map(|(l, d)| format!("<tr><th scope=\"row\" class=\"infobox-label\">{l}</th><td class=\"infobox-data\">{d}</td></tr>")).collect();
        format!("<p>Before</p><table class=\"infobox vcard\"><tbody><tr><th colspan=\"2\">Wug</th></tr>{r}</tbody></table><p>After</p>")
    }

    fn said(rows: &[(&str, &str)]) -> Vec<(Prop, String, Option<String>)> {
        facts(&page(rows)).into_iter().map(|d| (d.prop, d.value, d.label)).collect()
    }

    #[test]
    fn dates_with_their_labels() {
        let town = said(&[("Founded", "1824"), ("Incorporated", "1833 (village)<br/>1851 (city)<br/>1901 (by an act of the Upper Dax 2 court)"), ("Founder", "<a>Ada Blick</a> and <a>Bo Dax</a>"), ("Area", "74 km")]);
        let l = |s: &str| Some(s.to_string());
        assert_eq!(town, [
            (Prop::Founded, "in 1824".into(), l("Founded")),
            (Prop::Founded, "in 1833 (village)".into(), l("Incorporated")),
            (Prop::Founded, "in 1851 (city)".into(), l("Incorporated")),
            (Prop::Founder, "Ada Blick".into(), None),
            (Prop::Founder, "Bo Dax".into(), None),
        ]);
        let tower = said(&[("<div>Construction started</div>", "28<span> </span>January 1887<span class=\"noprint\">; 139 years ago</span>"), ("Built", "1887–1889"), ("Completed", "c. 1889"), ("Opened", "1601 or 1602"), ("Year", "1850s")]);
        assert_eq!(tower, [(Prop::Founded, "on 28 January 1887".into(), l("Construction started")), (Prop::Founded, "from 1887 to 1889".into(), l("Built"))]);
    }

    #[test]
    fn born_died_and_where() {
        let person = said(&[("Born", "Ada Wug Blick<br/><span style=\"display:none\">(<span class=\"bday\">1879-03-14</span>)</span>14 March 1879<br/><div class=\"birthplace\"><a>Daxton</a>, Upper Dax</div>"), ("Died", "18 April 1955<span style=\"display:none\">(1955-04-18)</span> (aged 76)<br/>Wugville")]);
        assert_eq!(person, [(Prop::Born, "on 14 March 1879".into(), None), (Prop::BornIn, "Daxton, Upper Dax".into(), None), (Prop::Died, "on 18 April 1955".into(), None)]);
        // A place on the date's own line isn't split off.
        assert_eq!(said(&[("Born", "14 March 1879 in Daxton")]), [(Prop::Born, "on 14 March 1879".into(), None)]);
        assert!(said(&[("Born", "c. 1450<br/>Daxton")]).is_empty());
        assert!(facts("<p>No box at all.</p>").is_empty());
        // One founder with a title, two with one family name: each line said as it is.
        assert_eq!(said(&[("Founder", "<a>Welf I, Duke of Dax</a>")]), [(Prop::Founder, "Welf I, Duke of Dax".into(), None)]);
        assert_eq!(said(&[("Founders", "Ada and Bo Wug")]), [(Prop::Founder, "Ada and Bo Wug".into(), None)]);
    }
}
