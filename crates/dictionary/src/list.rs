//! Wikipedia's list of computing and IT abbreviations, as wikitext: one line per abbreviation,
//! "* [[Page|ABC]]—What it stands for".

use crate::{Sense, TECH};

/// Without references, comments and templates, links as their words, no bold or italics.
fn plain(markup: &str) -> String {
    let mut t = markup.replace("{{mdash}}", "—");
    for (open, close) in [("<!--", "-->"), ("<ref", "</ref>"), ("{{", "}}")] {
        while let Some(at) = t.find(open) {
            // "<ref name=x />" closes itself.
            let own = t[at..].find('>').filter(|i| open == "<ref" && t[at..at + i].ends_with('/'));
            let Some(end) = own.map(|i| at + i + 1).or_else(|| t[at..].find(close).map(|i| at + i + close.len())) else { break };
            t.replace_range(at..end, "");
        }
    }
    while let Some(at) = t.find("[[") {
        let Some(end) = t[at..].find("]]").map(|i| at + i) else { break };
        let inner = &t[at + 2..end];
        let word = inner.rsplit('|').next().unwrap_or(inner).to_string();
        t.replace_range(at..end + 2, &word);
    }
    t.replace("'''", "").replace("''", "")
}

/// Written as an abbreviation: a digit or two capitals, one word.
fn abbreviated(w: &str) -> bool {
    !w.contains(' ') && (w.chars().any(|c| c.is_ascii_digit()) || w.chars().filter(|c| c.is_uppercase()).count() >= 2)
}

/// Every abbreviation the list gives, each as a computing sense.
pub fn read(wikitext: &str) -> Vec<Sense> {
    let lines = wikitext.lines().filter_map(|l| l.strip_prefix('*'));
    lines
        .filter_map(|l| {
            let line = plain(l);
            let (word, long) = line.split_once('—')?;
            // "GTK/GTK+" is written both ways; the first is meant.
            let word = word.split('/').next()?.trim();
            let long = long.replace(['[', ']'], "");
            let long = long.trim().trim_start_matches('-').trim();
            (abbreviated(word) && !long.is_empty()).then(|| Sense { word: word.into(), pos: TECH.into(), uses: 0, definition: format!("initialism of {long}") })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_list_lines_and_nothing_else() {
        let page = "Intro—not a line.\n* [[Wug bus|WZB]]—Wug Zorb [[Zorb|Bus]]<ref>{{cite web |title=x — y}}</ref>\n* QNS{{mdash}} '''Q'''uick Name System\n* [[Zorb]]/ZZ+—Zorb Zip<ref name=a />\n* [[Byte]]—By eight\n* [[Acronym]]\n";
        let got: Vec<(String, String)> = read(page).into_iter().map(|s| (s.word, s.definition)).collect();
        let want = [("WZB", "initialism of Wug Zorb Bus"), ("QNS", "initialism of Quick Name System")];
        assert_eq!(got, want.map(|(a, b)| (a.to_string(), b.to_string())));
    }
}
