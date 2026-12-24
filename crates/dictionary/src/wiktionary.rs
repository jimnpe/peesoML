//! A dictionary from the English Wiktionary dump (CC BY-SA 4.0, so its file stays under that
//! licence). Definitions with markup this reader doesn't know are left out, never guessed at.

use std::io::{self, BufRead};

use fairness::labels::LabelMap;
use fairness::wiktionary::read_dump;

use crate::Sense;

/// Senses kept per word and part of speech.
const KEEP: usize = 4;

fn pos_of(name: &str) -> Option<&'static str> {
    Some(match name {
        "noun" | "phrase" | "proverb" | "idiom" | "abbreviation" | "initialism" | "acronym" | "interjection" => "noun",
        "verb" => "verb",
        "adjective" => "adj",
        "adverb" => "adv",
        _ => return None,
    })
}

/// What a template says in the text; `None`: not known, so the definition can't be read.
fn template(inner: &str) -> Option<String> {
    let all: Vec<&str> = inner.split('|').map(str::trim).collect();
    let parts: Vec<&str> = all.iter().filter(|p| !p.contains('=')).copied().collect();
    let name = parts.first()?.to_lowercase();
    let at = |i: usize| parts.get(i).copied().unwrap_or_default();
    let shown = || if at(3).is_empty() { at(2) } else { at(3) }.to_string();
    Some(match name.as_str() {
        "lb" | "lbl" | "label" | "tlb" | "lb-lite" | "senseid" | "sid" | "anchor" | "rfd-sense" | "defdate" | "c" | "topics" | "attention" | "cln" | "ref" => String::new(),
        "l" | "m" | "link" | "ll" | "mention" => shown(),
        "gloss" | "gl" | "q" | "qualifier" | "i" => format!("({})", at(1)),
        "w" => if at(2).is_empty() { at(1) } else { at(2) }.to_string(),
        "n-g" | "ng" | "non-gloss" | "non-gloss definition" | "ngd" => at(1).to_string(),
        "synonym of" | "syn of" | "abbreviation of" | "short for" | "clipping of" | "ellipsis of" | "initialism of" | "acronym of" | "alternative form of" | "alternative spelling of" | "contraction of" => {
            format!("{} {}", name.replace("syn of", "synonym of"), shown())
        }
        _ => return None,
    })
}

/// Wiki markup as plain text.
pub fn plain(markup: &str) -> Option<String> {
    let mut text = markup.to_string();
    while let Some(i) = text.find("<!--") {
        let end = text[i..].find("-->")? + i + 3;
        text.replace_range(i..end, "");
    }
    while let Some(i) = text.find("<ref") {
        let close = text[i..].find("</ref>").map(|e| e + 6);
        let single = text[i..].find("/>").map(|e| e + 2);
        let end = [close, single].into_iter().flatten().min()? + i;
        text.replace_range(i..end, "");
    }
    // Innermost templates first, so nested ones are read before the one around them.
    while let Some(end) = text.find("}}") {
        let start = text[..end].rfind("{{")?;
        let said = template(&text[start + 2..end])?;
        text.replace_range(start..end + 2, &said);
    }
    while let Some(i) = text.find("[[") {
        let end = text[i..].find("]]")? + i;
        let link = text[i + 2..end].rsplit('|').next().unwrap_or_default().to_string();
        if link.contains(':') {
            return None;
        }
        text.replace_range(i..end + 2, &link);
    }
    let text = text.replace("'''", "").replace("''", "").replace("&nbsp;", " ");
    if text.contains(['<', '>', '{', '}', '[', ']', '|']) {
        return None;
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = text.trim_start_matches([',', ';', ':', ' ']).trim_end_matches(['.', ':', ' ']);
    // "A small bird." reads on from "means": only words that are never a name are lowered.
    let first = text.split(' ').next()?;
    let small = ["A", "An", "The", "To", "Any", "One", "Of", "In", "Having", "Being", "Someone", "Something", "Not", "Used", "Relating", "Pertaining", "Very"];
    let said = if small.contains(&first) { format!("{}{}", first.to_lowercase(), &text[first.len()..]) } else { text.to_string() };
    (said.len() > 2).then_some(said)
}

/// Every English word's first senses that carry no hidden label. Names (of people and places)
/// are left out.
pub fn read(dump: impl BufRead, labels: &LabelMap) -> io::Result<Vec<Sense>> {
    let mut out: Vec<Sense> = Vec::new();
    let mut page: (String, [usize; 4]) = Default::default();
    read_dump(dump, |s| {
        if page.0 != s.word {
            page = (s.word.clone(), [0; 4]);
        }
        let Some(pos) = pos_of(&s.pos) else { return };
        let count = &mut page.1[crate::POS.iter().position(|p| *p == pos).unwrap_or(0)];
        let left_out = s.labels.iter().filter_map(|l| labels.get("wiktionary", l)).any(|l| l.hidden() || l == fairness::labels::Label::Dated);
        if *count < KEEP && !left_out
            && let Some(definition) = plain(&s.markup)
        {
            *count += 1;
            out.push(Sense { word: s.word, pos: pos.into(), uses: 0, definition });
        }
    })?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_becomes_plain_text_or_nothing() {
        let same = |a: &str, b: &str| assert_eq!(plain(a).as_deref(), Some(b), "{a}");
        same("{{lb|en|zoology}} A small [[bird]] of the [[wug|wugs]].", "a small bird of the wugs");
        same("{{synonym of|en|wug}}<ref name=\"x\">note</ref>", "synonym of wug");
        same("'''Polish''' {{gloss|the {{l|en|dax}}}}, '''''old'''''", "Polish (the dax), old");
        assert_eq!(plain("{{unheard-of|en|x}} A bird."), None);
        assert_eq!(plain("a [[bird"), None);
        assert_eq!(plain("{{lb|en|x}}"), None);
    }

    #[test]
    fn labelled_senses_and_names_are_left_out() {
        let dump = "<page>\n<title>Wug</title>\n<ns>0</ns>\n<text>==English==\n===Noun===\n# {{lb|en|slang}} A fool.\n# A [[bird]].\n===Proper noun===\n# A surname.\n==French==\n===Noun===\n# rien</text>\n</page>\n";
        let got = read(dump.as_bytes(), &LabelMap::parse("wiktionary\tslang\tslang\n").unwrap()).unwrap();
        assert_eq!(got.iter().map(|s| (s.word.as_str(), s.definition.as_str())).collect::<Vec<_>>(), [("wug", "a bird")]);
    }
}
