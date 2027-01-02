//! A dictionary from the English Wiktionary dump (CC BY-SA 4.0, so its file stays under that
//! licence). Definitions with markup this reader doesn't know are left out, never guessed at.

use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead};

use fairness::labels::LabelMap;
use fairness::wiktionary::read_dump;

use crate::{ABBR, Sense, TECH};

mod short;
use short::Short;

/// Senses kept per word and part of speech.
const KEEP: usize = 4;

fn pos_of(name: &str) -> Option<&'static str> {
    Some(match name {
        "noun" | "phrase" | "proverb" | "idiom" | "abbreviation" | "initialism" | "acronym" | "interjection" => "noun",
        "proper noun" => ABBR,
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
    let shown = || { let s = if at(3).is_empty() { at(2) } else { at(3) }; s.strip_prefix("w:").unwrap_or(s).to_string() };
    Some(match name.as_str() {
        "lb" | "lbl" | "label" | "tlb" | "lb-lite" | "senseid" | "sid" | "anchor" | "rfd-sense" | "defdate" | "c" | "topics" | "attention" | "cln" | "ref" => String::new(),
        "l" | "m" | "link" | "ll" | "mention" => shown(),
        "gloss" | "gl" | "q" | "qualifier" | "i" => format!("({})", at(1)),
        "w" => if at(2).is_empty() { at(1) } else { at(2) }.to_string(),
        "," => ",".into(),
        "n-g" | "ng" | "non-gloss" | "non-gloss definition" | "ngd" => at(1).to_string(),
        "synonym of" | "syn of" | "abbreviation of" | "short for" | "clipping of" | "ellipsis of" | "initialism of" | "init of" | "abbr of" | "abbrev of" | "acronym of" | "alternative form of" | "alternative spelling of" | "contraction of" => {
            let name = match name.as_str() {
                "syn of" => "synonym of",
                "init of" => "initialism of",
                "abbr of" | "abbrev of" => "abbreviation of",
                other => other,
            };
            format!("{name} {}", shown())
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
    // Links first: the "|" inside one would else split the template around it.
    while let Some(i) = text.find("[[") {
        let end = text[i..].find("]]")? + i;
        let link = text[i + 2..end].rsplit('|').next().unwrap_or_default();
        // A link to Wikipedia reads as its words; any other with a prefix is no words at all.
        let link = link.strip_prefix("w:").unwrap_or(link).to_string();
        if link.contains(':') {
            return None;
        }
        text.replace_range(i..end + 2, &link);
    }
    // Innermost templates first, so nested ones are read before the one around them.
    while let Some(end) = text.find("}}") {
        let start = text[..end].rfind("{{")?;
        let said = template(&text[start + 2..end])?;
        text.replace_range(start..end + 2, &said);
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

/// Every English word's first senses that carry no hidden label. Of the proper nouns only
/// abbreviations and technical names are read, with their capitals (see `short`): surnames,
/// first names and places stay out.
pub fn read(dump: impl BufRead, labels: &LabelMap) -> io::Result<Vec<Sense>> {
    Ok(read_marked(dump, labels, &Subjects::default())?.0)
}

/// A word and a definition of it that is adult-factual.
pub type Marked = (String, String);

/// What makes a sense adult-factual by its source.
#[derive(Default)]
pub struct Subjects {
    /// Labels of a sense.
    pub labels: HashSet<String>,
    /// Words that count only with a second sign: here a link to a term whose labelled sense is
    /// about the same word ("vibrator" links to "magic wand", whose sexual sense is a vibrator).
    pub two_sign: Vec<String>,
}

/// The terms a definition links to.
fn links(markup: &str) -> impl Iterator<Item = String> + '_ {
    markup.split("[[").skip(1).filter_map(|p| p.split_once("]]")).map(|(inner, _)| inner.split(['|', '#']).next().unwrap_or(inner).trim_start_matches("w:").to_lowercase())
}

/// Which of `words` `definition` has, as whole words.
fn which(definition: &str, words: &[String]) -> Vec<String> {
    let said = format!(" {} ", definition.to_lowercase().replace(|c: char| !c.is_alphanumeric() && c != '-', " "));
    words.iter().filter(|w| said.contains(&format!(" {w} "))).cloned().collect()
}

/// As `read`, and the word and definition of every sense written that its source shows to be
/// adult-factual (see `Subjects`).
pub fn read_marked(dump: impl BufRead, labels: &LabelMap, subjects: &Subjects) -> io::Result<(Vec<Sense>, Vec<Marked>)> {
    let mut adult = Vec::new();
    // The two-sign words that each term's senses under a sexual subject are about, and the senses
    // waiting to see what they link to.
    let (mut sexual, mut waiting) = (HashMap::<String, HashSet<String>>::new(), Vec::new());
    let mut out: Vec<Sense> = Vec::new();
    let mut short = Short::default();
    let mut page: (String, [usize; 5]) = Default::default();
    read_dump(dump, |s| {
        if page.0 != s.title {
            page = (s.title.clone(), [0; 5]);
        }
        short.seen(&s);
        let labelled = s.labels.iter().any(|l| subjects.labels.contains(&l.to_lowercase()));
        if labelled && let Some(said) = plain(&s.markup) {
            sexual.entry(s.title.to_lowercase()).or_default().extend(which(&said, &subjects.two_sign));
        }
        let Some(pos) = pos_of(&s.pos) else { return };
        let left_out = s.labels.iter().filter_map(|l| labels.get("wiktionary", l)).any(|l| l.hidden() || l == fairness::labels::Label::Dated);
        if left_out {
            return;
        }
        let Some(definition) = plain(&s.markup) else { return };
        let kind = short.kind(&s, pos);
        // A proper noun that is neither may still be what an abbreviation stands for.
        if pos == ABBR && kind.is_none() {
            short.long_name(&s.title, definition);
            return;
        }
        if kind.is_some() && Short::unsaid(&definition) {
            return;
        }
        let (word, pos, slot) = match kind {
            Some(kind) => (s.title, kind, if kind == TECH { 4 } else { 3 }),
            None => (s.word, pos, crate::POS.iter().position(|p| *p == pos).unwrap_or(0)),
        };
        if page.1[slot] < KEEP {
            page.1[slot] += 1;
            if labelled {
                adult.push((word.clone(), crate::shorten(&definition).to_string()));
            } else {
                let two = which(&definition, &subjects.two_sign);
                if !two.is_empty() {
                    waiting.push((word.clone(), crate::shorten(&definition).to_string(), two, links(&s.markup).collect::<Vec<_>>()));
                }
            }
            out.push(Sense { word, pos: pos.into(), uses: 0, definition });
        }
    })?;
    short.finish(&mut out);
    let same = |two: &[String], to: &[String]| to.iter().filter_map(|t| sexual.get(t)).any(|about| two.iter().any(|w| about.contains(w)));
    adult.extend(waiting.into_iter().filter(|(_, _, two, to)| same(two, to)).map(|(w, d, ..)| (w, d)));
    Ok((out, adult))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sense_under_a_sexual_subject_is_marked() {
        let dump = "<page>\n<title>blick</title>\n<ns>0</ns>\n<text>==English==\n===Noun===\n# {{lb|en|zoology}} A small bird.\n# {{lb|en|sexuality|genericized trademark}} A blicking dax device.\n# A [[Blick]] dax.\n# A [[concrete]] dax.</text>\n</page>\n<page>\n<title>concrete</title>\n<ns>0</ns>\n<text>==English==\n===Noun===\n# {{lb|en|sexuality}} A zorb.</text>\n</page>\n";
        let subjects = Subjects { labels: HashSet::from(["sexuality".to_string()]), two_sign: vec!["dax".to_string()] };
        let (senses, adult) = read_marked(dump.as_bytes(), &LabelMap::parse("").unwrap(), &subjects).unwrap();
        assert_eq!(senses.len(), 5, "all are kept: an account may be allowed to see them");
        // "concrete" has a sexual sense too, but not about a dax: that link is no second sign.
        assert_eq!(adult.iter().map(|a| a.1.as_str()).collect::<Vec<_>>(), ["a blicking dax device", "a zorb", "a Blick dax"]);
    }

    #[test]
    fn markup_becomes_plain_text_or_nothing() {
        let same = |a: &str, b: &str| assert_eq!(plain(a).as_deref(), Some(b), "{a}");
        same("{{lb|en|zoology}} A small [[bird]] of the [[wug|wugs]].", "a small bird of the wugs");
        same("{{init of|en|w:Wide Wug Group}}", "initialism of Wide Wug Group");
        same("{{initialism of|en|[[wug|Wug]] [[w:Zorb|Zorb]]}} {{gloss|a [[protocol]]}}", "initialism of Wug Zorb (a protocol)");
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

    #[test]
    fn of_the_proper_nouns_only_abbreviations_and_technical_names_are_read() {
        let page = |title: &str, pos: &str, line: &str| format!("<page>\n<title>{title}</title>\n<ns>0</ns>\n<text>==English==\n==={pos}===\n# {line}\n</text>\n</page>\n");
        let dump = [
            page("WUGP", "Proper noun", "{{lb|en|networking}} {{initialism of|en|Wug Glorp Protocol}}"),
            page("Wug Glorp Protocol", "Proper noun", "A protocol for [[glorp]]s."),
            page("Wug Society", "Proper noun", "A club."),
            page("ZV6", "Proper noun", "Version 6 of the Zorb."),
            page("WG", "Proper noun", "{{abbr of|en|Wugton}}"),
            page("Wugton", "Proper noun", "{{place|en|city|c/Zorbia}}"),
            page("Zorb", "Proper noun", "A planet."),
            page("McZorb", "Proper noun", "A clan."),
            page("WHOZ", "Proper noun", "{{initialism of|en|Wug Health Office}}"),
            page("whoz", "Pronoun", "Which one."),
            page("Daxby", "Proper noun", "{{surname|en}}"),
        ]
        .concat();
        let got = read(dump.as_bytes(), &LabelMap::parse("wiktionary\tslang\tslang\n").unwrap()).unwrap();
        let said: Vec<(&str, &str, &str)> = got.iter().map(|s| (s.word.as_str(), s.pos.as_str(), s.definition.as_str())).collect();
        assert_eq!(said, [("WUGP", "tech", "initialism of Wug Glorp Protocol"), ("ZV6", "abbr", "Version 6 of the Zorb"), ("Wug Glorp Protocol", "noun", "a protocol for glorps")]);
    }

    #[test]
    fn a_field_of_computing_counts_as_computing() {
        let page = |title: &str, field: &str| format!("<page>\n<title>{title}</title>\n<ns>0</ns>\n<text>==English==\n===Proper noun===\n# {{{{lb|en|{field}}}}} {{{{init of|en|wug glorp}}}}\n</text>\n</page>\n");
        let dump = [page("WGC", "cryptography"), page("WGA", "artificial intelligence"), page("WGE", "enzyme")].concat();
        let got = read(dump.as_bytes(), &LabelMap::parse("wiktionary\tslang\tslang\n").unwrap()).unwrap();
        let said: Vec<(&str, &str)> = got.iter().map(|s| (s.word.as_str(), s.pos.as_str())).collect();
        assert_eq!(said, [("WGC", "tech"), ("WGA", "tech"), ("WGE", "abbr")]);
    }
}
