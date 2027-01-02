//! Streaming reader for the English Wiktionary pages-articles dump: for every English sense
//! line, its labels (`{{lb|en|...}}`) and the words that describe it (linked and plain words of
//! the definition, and the synonyms listed under it). The definition's markup is handed on as written, for the
//! `dictionary` crate; the usage table keeps none of it.

use fs_err::File;
use std::io::{self, BufRead, BufReader};
use std::path::Path;

/// Opens the dump: `.bz2` (multistream) is decompressed on the fly, anything else is read as is.
pub fn open_dump(path: &Path) -> io::Result<Box<dyn BufRead>> {
    let f = File::open(path)?;
    Ok(if path.extension().is_some_and(|e| e == "bz2") {
        Box::new(BufReader::with_capacity(1 << 20, bzip2::read::MultiBzDecoder::new(BufReader::new(f))))
    } else {
        Box::new(BufReader::with_capacity(1 << 20, f))
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct WikiSense {
    pub word: String,
    /// The page's title as written ("DHCP"); `word` is it in small letters.
    pub title: String,
    pub pos: String,
    /// 1-based, counted over all English senses of the word.
    pub number: usize,
    pub labels: Vec<String>,
    pub words: Vec<String>,
    /// The definition line as written, in wiki markup.
    pub markup: String,
}

const POS: &[&str] = &[
    "noun", "proper noun", "verb", "adjective", "adverb", "pronoun", "interjection", "phrase", "prepositional phrase", "idiom", "proverb", "preposition",
    "conjunction", "determiner", "numeral", "particle", "contraction", "suffix", "prefix", "abbreviation", "initialism", "acronym",
];
const LABEL_TEMPLATES: &[&str] = &["lb", "lbl", "label", "lb-lite"];
const LINK_TEMPLATES: &[&str] = &["l", "m", "link", "ll", "l-self", "mention"];
const SYN_TEMPLATES: &[&str] = &["syn", "synonyms", "syn-lite"];
/// "synonym of|en|X", "alternative form of|en|X" and the like: X describes the sense.
const OF_TEMPLATES: &[&str] = &["synonym of", "syn of", "alternative form of", "alt form", "alt form of", "abbreviation of", "short for", "clipping of", "ellipsis of", "euphemistic form of", "eye dialect of", "pronunciation spelling of", "plural of", "form of"];
const TEXT_TEMPLATES: &[&str] = &["q", "qualifier", "gloss", "i", "n-g", "non-gloss definition", "ngd", "non-gloss"];

fn decode(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#039;", "'").replace("&amp;", "&")
}

/// Splits a definition line into plain text, link words, labels and synonyms.
#[derive(Debug, Default, PartialEq)]
pub struct Parsed {
    pub words: Vec<String>,
    pub labels: Vec<String>,
}

fn template(inner: &str, out: &mut Parsed) {
    let params: Vec<&str> = inner.split('|').map(str::trim).filter(|p| !p.contains('=')).collect();
    let Some(name) = params.first().map(|n| n.to_lowercase()) else { return };
    let rest = |from: usize| params.iter().skip(from).map(|p| p.to_string());
    let en = params.get(1).is_some_and(|l| *l == "en");
    if LABEL_TEMPLATES.contains(&name.as_str()) && en {
        out.labels.extend(rest(2).filter(|p| !matches!(p.as_str(), "_" | "or" | "and" | "")));
    } else if (LINK_TEMPLATES.contains(&name.as_str()) || OF_TEMPLATES.contains(&name.as_str())) && en {
        out.words.extend(rest(2).take(1));
    } else if SYN_TEMPLATES.contains(&name.as_str()) && en {
        out.words.extend(rest(2).filter(|p| !p.starts_with("Thesaurus")));
    } else if TEXT_TEMPLATES.contains(&name.as_str()) || name == "w" {
        out.words.extend(rest(1).take(1));
    }
}

/// Reads one definition or synonym line.
pub fn parse_line(line: &str) -> Parsed {
    let mut out = Parsed::default();
    let mut plain = String::new();
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i..].starts_with(b"{{") {
            let (mut depth, mut j) = (0usize, i);
            while j < b.len() {
                if b[j..].starts_with(b"{{") {
                    depth += 1;
                    j += 2;
                } else if b[j..].starts_with(b"}}") {
                    depth -= 1;
                    j += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    j += 1;
                }
            }
            let end = j.saturating_sub(2).max(i + 2);
            if depth == 0 {
                template(&line[i + 2..end], &mut out);
            }
            i = j;
        } else if b[i..].starts_with(b"[[") {
            let close = line[i..].find("]]").map_or(b.len(), |c| i + c);
            let link = &line[i + 2..close];
            if !link.contains(':') {
                plain.push(' ');
                plain.push_str(&link.replace('|', " "));
            }
            i = (close + 2).min(b.len());
        } else {
            let c = line[i..].chars().next().unwrap_or(' ');
            plain.push(c);
            i += c.len_utf8();
        }
    }
    out.words.extend(plain.replace("''", " ").split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '-').filter(|w| !w.is_empty()).map(str::to_string));
    out
}

/// Every labelled-or-not English sense in the dump, in order. `keep` sees each sense as it is
/// read (so the caller can drop unlabelled ones and stay small).
pub fn read_dump<R: BufRead>(r: R, mut keep: impl FnMut(WikiSense)) -> io::Result<usize> {
    let (mut title, mut ns0, mut in_text, mut english) = (String::new(), false, false, false);
    let (mut pos, mut number, mut pages) = (String::new(), 0usize, 0usize);
    let mut last: Option<WikiSense> = None;
    for line in r.lines() {
        let raw = line?;
        let mut l = raw.trim_start();
        if !in_text {
            if let Some(t) = l.strip_prefix("<title>") {
                title = decode(t.trim_end_matches("</title>"));
                (ns0, english, number) = (false, false, 0);
            } else if l == "<ns>0</ns>" {
                ns0 = true;
            } else if l.starts_with("<text") && ns0 {
                in_text = !l.ends_with("/>");
                pages += 1;
                l = l.split_once('>').map_or("", |x| x.1);
            } else {
                continue;
            }
            if !in_text {
                continue;
            }
        }
        let ends = l.ends_with("</text>");
        let l = decode(l.trim_end_matches("</text>"));
        if l.starts_with("==") && !l.starts_with("===") {
            english = l.trim_matches('=').trim() == "English";
            if let Some(s) = last.take() {
                keep(s);
            }
        } else if english && l.starts_with("===") {
            let name = l.trim_matches('=').trim().to_lowercase();
            if POS.contains(&name.as_str()) {
                pos = name;
            } else if !pos.is_empty() && !name.starts_with("etymology") {
                if let Some(s) = last.take() {
                    keep(s);
                }
                pos.clear();
            }
        } else if english && !pos.is_empty() && l.starts_with('#') {
            let marker = l.trim_start_matches('#');
            if marker.starts_with(':') {
                if let Some(s) = last.as_mut() {
                    let p = parse_line(marker.trim_start_matches(':'));
                    s.words.extend(p.words);
                }
            } else if !marker.starts_with('*') {
                if let Some(s) = last.take() {
                    keep(s);
                }
                number += 1;
                let p = parse_line(marker);
                last = Some(WikiSense { word: title.to_lowercase(), title: title.clone(), pos: pos.clone(), number, labels: p.labels, words: p.words, markup: marker.trim().to_string() });
            }
        }
        if ends {
            in_text = false;
            if let Some(s) = last.take() {
                keep(s);
            }
        }
    }
    Ok(pages)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_labels_words_and_synonyms() {
        let p = parse_line(" {{lb|en|slang|sometimes|derogatory}} A [[bar|bars]] of {{l|en|baz}}.");
        assert_eq!(p.labels, ["slang", "sometimes", "derogatory"]);
        assert!(p.words.contains(&"baz".into()) && p.words.contains(&"bars".into()) && p.words.contains(&"bar".into()));
        let dump = "<page>\n<title>Foo</title>\n<ns>0</ns>\n<text bytes=\"1\">==English==\n===Noun===\n# A plain sense.\n# {{lb|en|slang}} A [[bar]].\n#: {{syn|en|qux|zed}}\n#* quote\n==French==\n===Noun===\n# {{lb|fr|slang}} nope</text>\n</page>\n";
        let mut got = Vec::new();
        read_dump(dump.as_bytes(), |s| got.push(s)).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!((got[1].number, got[1].labels.clone()), (2, vec!["slang".to_string()]));
        assert!(got[1].words.contains(&"qux".into()) && got[1].words.contains(&"bar".into()));
        assert_eq!(got[0].word, "foo");
    }
}
