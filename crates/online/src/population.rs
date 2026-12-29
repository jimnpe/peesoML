//! How many people live in a place, from the box of its Wikipedia page: the count and the year
//! the box gives for it. The box may have several ("2019 census", "Estimate (2024)"): the newest
//! is kept. A count without a year isn't read, nor one of a wider area ("Metro", "Urban").

use crate::markup::{element_end, lines};

/// Rows about something else than the place itself.
const OTHER: [&str; 16] = ["rank", "density", "urban", "metro", "metropolitan", "region", "households", "demonym", "ethnic", "language", "male", "female", "rural", "agglomeration", "area", "islands"];
/// How a row of the population's part is marked.
const MARKS: [char; 3] = ['•', '·', '-'];

/// The last year named in a text: "(31 December 2025)", "2019 census".
fn year(text: &str) -> Option<i64> {
    let digits: Vec<&str> = text.split(|c: char| !c.is_ascii_digit()).collect();
    digits.iter().rev().filter(|d| d.len() == 4).filter_map(|d| d.parse().ok()).find(|y| (1700..=2100).contains(y))
}

/// The number a cell starts with: "54,227,015 (26th)", but not "1.2 million" or "4,388/sq mi".
fn count(cell: &[String]) -> Option<u64> {
    let first = cell.first()?.trim();
    let n: String = first.chars().take_while(|c| c.is_ascii_digit() || *c == ',').collect();
    let rest = &first[n.len()..];
    let n = n.trim_end_matches(',');
    let grouped = !n.contains(',') || n.split(',').enumerate().all(|(i, g)| if i == 0 { (1..=3).contains(&g.len()) } else { g.len() == 3 });
    let clean = rest.is_empty() || rest.starts_with([' ', '(', '[']) && !["million", "billion", "–", "-", "to "].iter().any(|w| rest.trim_start().starts_with(w));
    n.replace(',', "").parse().ok().filter(|n| *n > 0 && grouped && clean)
}

/// The newest count and its year, from the rows of a page's box.
pub fn population(table: &str) -> Option<(u64, i64)> {
    let mut best: Option<(u64, i64)> = None;
    // Inside the population's part: the year its heading gives, and whether its first row came.
    let mut part: Option<(Option<i64>, bool)> = None;
    let mut at = 0;
    while let Some(i) = table[at..].find("<tr") {
        let start = at + i;
        let end = element_end(table, start)?;
        at = end;
        let row = &table[start..end];
        let Some(th) = row.find("<th") else { continue };
        let Some(th_end) = element_end(row, th) else { continue };
        let label = lines(&row[th..th_end]).join(" ");
        let low = label.to_lowercase();
        let cell = row[th_end..].find("<td").map(|d| th_end + d).and_then(|td| Some(lines(&row[td + row[td..].find('>')? + 1..element_end(row, td)?])));
        let of_part = low.trim_start().starts_with(MARKS);
        if low.starts_with("population") && !low.contains("density") && !OTHER.iter().any(|o| low.contains(o)) {
            let heading = cell.is_none();
            if let Some((n, y)) = cell.and_then(|c| count(&c)).zip(year(&low)) {
                best = best.filter(|b| b.1 >= y).or(Some((n, y)));
            }
            part = Some((year(&low), !heading));
            continue;
        }
        let Some((heading, first_came)) = part.filter(|_| of_part) else {
            part = None;
            continue;
        };
        let bare = low.trim_start_matches(|c: char| MARKS.contains(&c) || c.is_whitespace());
        if OTHER.iter().any(|o| bare.split(|c: char| !c.is_alphanumeric()).any(|w| w == *o)) {
            part = Some((heading, true));
            continue;
        }
        // The first row is the place itself, whatever it is called ("City", "Total"); a later
        // one only when it says it is another count of it.
        let said = bare.contains("estimate") || bare.contains("census");
        let y = year(bare).or(if first_came { None } else { heading });
        if (!first_came || said) && let Some((n, y)) = cell.and_then(|c| count(&c)).zip(y) {
            best = best.filter(|b| b.1 >= y).or(Some((n, y)));
        }
        part = Some((heading, true));
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(rows: &[(&str, Option<&str>)]) -> Option<(u64, i64)> {
        let r: String = rows.iter().map(|(l, d)| match d {
            Some(d) => format!("<tr><th scope=\"row\" class=\"infobox-label\">{l}</th><td class=\"infobox-data\">{d}</td></tr>"),
            None => format!("<tr><th colspan=\"2\" class=\"infobox-header\">{l}</th></tr>"),
        }).collect();
        population(&format!("<table class=\"infobox\"><tbody>{r}</tbody></table>"))
    }

    #[test]
    fn the_newest_count_and_its_year() {
        assert_eq!(of(&[("Population<div>&nbsp;(May 2025)</div>", None), ("&nbsp;•&nbsp;Total", Some("14,254,039")), ("&nbsp;•&nbsp;Urban", Some("39,105,000"))]), Some((14_254_039, 2025)));
        assert_eq!(of(&[("Population&nbsp;(2020)", None), ("•&nbsp;City", Some("123,851")), ("•&nbsp;Estimate&nbsp;(2024)<sup>[3]</sup>", Some("122,925")), ("•&nbsp;Rank", Some("231st"))]), Some((122_925, 2024)));
        assert_eq!(of(&[("Population", None), ("• 2026 estimate", Some("54,227,015 (26th)")), ("• 2019 census", Some("47,564,296")), ("• Density", Some("82/km2")), ("GDP (PPP)", None), ("• 2026 estimate", Some("9,999,999"))]), Some((54_227_015, 2026)));
        assert_eq!(of(&[("Population<br/>(2025)", Some("518,921")), ("• Metro (2026)", Some("2,338,789"))]), Some((518_921, 2025)));
        assert_eq!(of(&[("Population (2025)", None), ("• Rank", Some("1st")), ("• Total", Some("9,122"))]), None);
        assert_eq!(of(&[("Population", None), ("• Total", Some("9,122"))]), None, "no year");
        assert_eq!(of(&[("Population (2020)", Some("1.2 million"))]), None);
        assert_eq!(of(&[("Metro population (2020)", Some("1,200"))]), None);
    }
}
