//! The usage table (`usage.tsv`): labelled word senses from WordNet and Wiktionary, and the rule
//! that tags a fact with a sense's labels.
//!
//! File format, one labelled sense per line:
//! `word<TAB>labels<TAB>source<TAB>sense<TAB>all<TAB>words`
//! where `labels` is "slang,derogatory", `source` names the dataset ("WordNet 3.0" or
//! "Wiktionary"), `sense` says which sense ("synset 10287213-n", "noun sense 3"), `all` is 1
//! when every sense of the word the source knows carries a label, and `words` are the content
//! words that describe the sense (its synonyms, hypernyms and the content words of its gloss),
//! space-separated. No gloss text is kept, only that bag of words.
//!
//! Tagging rule: a fact `a REL b` carries a sense's labels when the sense belongs to `a` and
//! names `b` among its words (or the other way round), or when every sense of `a` (or `b`) is
//! labelled.

use std::collections::HashMap;
use fs_err as fs;
use std::io;
use std::path::Path;

use crate::labels::Labels;

/// Words too common in glosses to tie a fact to a sense.
pub const STOP: &[&str] = &[
    "a", "an", "the", "of", "to", "and", "or", "in", "on", "at", "by", "for", "with", "as", "from", "that", "which", "who", "whom", "is", "are", "be", "been",
    "being", "it", "its", "this", "these", "those", "one", "someone", "something", "somebody", "person", "people", "thing", "things", "any", "some", "used",
    "use", "especially", "usually", "often", "sometimes", "very", "not", "no", "etc", "e", "g", "eg", "ie", "also", "other", "such", "having", "has", "have",
    "do", "does", "make", "makes", "made", "into", "out", "up", "down", "about", "than", "more", "most", "term", "word", "slang", "informal", "derogatory",
    "offensive", "vulgar", "pejorative", "colloquial", "dated", "archaic", "obsolete", "sense", "form", "way", "kind", "type", "sort", "like", "u", "s",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Sense {
    /// Empty for the bag of words of the word's unlabelled senses (see `tag`).
    pub labels: Labels,
    pub source: String,
    pub sense: String,
    pub all: bool,
    /// Ids of the sense's words in the table's word list, sorted.
    pub words: Vec<u32>,
}

#[derive(Clone, Debug, Default)]
pub struct UsageTable {
    pub senses: HashMap<String, Vec<Sense>>,
    /// Every word of every sense, once (ids index `names`).
    ids: HashMap<String, u32>,
    names: Vec<String>,
}

/// Lowercased content words of a phrase, with a plain plural "s" dropped as well.
pub fn content_words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for w in text.split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '-').map(|w| w.trim_matches(['\'', '-']).to_lowercase()) {
        if w.len() < 2 || STOP.contains(&w.as_str()) {
            continue;
        }
        if let Some(stem) = w.strip_suffix('s').filter(|s| s.len() > 2 && !s.ends_with('s')) {
            out.push(stem.to_string());
        }
        out.push(w);
    }
    out
}

/// What a fact's tag says: the labels, and which senses gave them.
#[derive(Clone, Debug, PartialEq)]
pub struct Tag<'a> {
    pub labels: Labels,
    pub senses: Vec<(&'a str, &'a Sense)>,
}

impl<'a> Tag<'a> {
    /// "slang (Wiktionary, noun sense 3 of \"x\")".
    pub fn describe(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        for (w, s) in &self.senses {
            let p = format!("{} ({}, {} of \"{w}\")", s.labels.names(), s.source, s.sense);
            if !parts.contains(&p) {
                parts.push(p);
            }
        }
        parts.join("; ")
    }
}

impl UsageTable {
    fn id(&mut self, w: &str) -> u32 {
        if let Some(&i) = self.ids.get(w) {
            return i;
        }
        let i = self.names.len() as u32;
        self.names.push(w.to_string());
        self.ids.insert(w.to_string(), i);
        i
    }

    /// Adds a sense (labels empty = the word's unlabelled senses).
    pub fn add(&mut self, word: &str, labels: Labels, source: &str, sense: &str, all: bool, words: impl IntoIterator<Item = String>) {
        let mut ids: Vec<u32> = words.into_iter().filter(|w| w != word).map(|w| self.id(&w)).collect();
        ids.sort_unstable();
        ids.dedup();
        self.senses.entry(word.to_string()).or_default().push(Sense { labels, source: source.into(), sense: sense.into(), all, words: ids });
    }

    pub fn words_of(&self, s: &Sense) -> Vec<&str> {
        s.words.iter().map(|&i| self.names[i as usize].as_str()).collect()
    }

    pub fn parse(text: &str) -> Self {
        let mut t = Self::default();
        for line in text.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
            let c: Vec<&str> = line.split('\t').collect();
            if c.len() < 6 {
                continue;
            }
            let labels = Labels::parse(c[1]);
            if labels.is_empty() && c[1] != "-" {
                continue;
            }
            t.add(c[0], labels, c[2], c[3], c[4] == "1", c[5].split(' ').filter(|w| !w.is_empty()).map(str::to_string));
        }
        t
    }

    /// An absent file is an empty table (the layer is removable); `.gz` is read gunzipped.
    pub fn load(path: &Path) -> io::Result<Self> {
        let read = || -> io::Result<String> {
            if path.extension().is_some_and(|e| e == "gz") {
                let mut s = String::new();
                io::Read::read_to_string(&mut flate2::read::GzDecoder::new(fs::File::open(path)?), &mut s)?;
                Ok(s)
            } else {
                fs::read_to_string(path)
            }
        };
        match read() {
            Ok(t) => Ok(Self::parse(&t)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    pub fn to_text(&self, header: &str) -> String {
        let mut words: Vec<&String> = self.senses.keys().collect();
        words.sort();
        let mut out = String::from(header);
        for w in words {
            for s in &self.senses[w] {
                let mut ws = self.words_of(s);
                ws.sort();
                let labels = if s.labels.is_empty() { "-".to_string() } else { s.labels.to_field() };
                out.push_str(&format!("{w}\t{labels}\t{}\t{}\t{}\t{}\n", s.source, s.sense, u8::from(s.all), ws.join(" ")));
            }
        }
        out
    }

    /// Labelled senses.
    pub fn len(&self) -> usize {
        self.senses.values().flatten().filter(|s| !s.labels.is_empty()).count()
    }

    pub fn is_empty(&self) -> bool {
        self.senses.is_empty()
    }

    /// The word's labelled senses.
    pub fn of(&self, word: &str) -> Vec<&Sense> {
        self.senses.get(&word.to_lowercase()).map_or(Vec::new(), |v| v.iter().filter(|s| !s.labels.is_empty()).collect())
    }

    /// The tag of the fact `a REL b` (relation does not matter for usage), or `None`.
    /// `dictionary`: the fact was read from a dictionary (Wiktionary or WordNet), so it comes
    /// from one sense of the word, and a labelled sense whose words name the other end, and no
    /// unlabelled sense of the word does, is that sense. Facts from other sources (crowd
    /// common sense, packs) are tagged only by words whose every sense is labelled.
    pub fn tag<'a>(&'a self, a: &str, b: &str, dictionary: bool) -> Option<Tag<'a>> {
        let mut tag = Tag { labels: Labels::default(), senses: Vec::new() };
        for (w, other) in [(a, b), (b, a)] {
            let key = w.to_lowercase();
            let Some((word, senses)) = self.senses.get_key_value(&key) else { continue };
            let other: Vec<u32> = if dictionary { content_words(other).iter().filter_map(|o| self.ids.get(o).copied()).collect() } else { Vec::new() };
            let plain = |o: &u32| senses.iter().any(|s| s.labels.is_empty() && s.words.binary_search(o).is_ok());
            for s in senses.iter().filter(|s| !s.labels.is_empty()) {
                if s.all || other.iter().any(|o| s.words.binary_search(o).is_ok() && !plain(o)) {
                    tag.labels = tag.labels.union(s.labels);
                    tag.senses.push((word.as_str(), s));
                }
            }
        }
        (!tag.labels.is_empty()).then_some(tag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = "# x\nfoo\tslang\tWiktionary\tnoun sense 2\t0\tbar baz white\nfoo\t-\tWiktionary\tunlabelled senses\t0\twhite\nqux\tslur\tWordNet 3.0\tsynset 1-n\t1\tzed\n";

    #[test]
    fn tags_by_aligned_words_or_whole_word() {
        let t = UsageTable::parse(T);
        assert_eq!(t.len(), 2);
        let tag = t.tag("foo", "bars", true).unwrap();
        assert_eq!(tag.labels, Labels::parse("slang"));
        assert!(tag.describe().contains("noun sense 2 of \"foo\""));
        assert!(t.tag("foo", "bars", false).is_none(), "crowd facts: only whole-word labels");
        assert!(t.tag("foo", "white", true).is_none(), "an unlabelled sense names it too");
        assert!(t.tag("foo", "animal", true).is_none());
        assert!(t.tag("animal", "foo", true).is_none());
        assert_eq!(t.tag("anything", "qux", false).unwrap().labels, Labels::parse("slur"));
        let back = UsageTable::parse(&t.to_text("# x\n"));
        assert_eq!(back.of("foo"), t.of("foo"));
        assert_eq!(back.to_text(""), t.to_text(""));
    }
}
