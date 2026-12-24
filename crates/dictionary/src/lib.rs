//! What words mean: a dictionary file made once from Open English WordNet or English Wiktionary,
//! then only read. A lookup is a binary search in the mapped text, so nothing is loaded.
//!
//! File format (UTF-8): comment lines starting with `#`, the first of them
//! `#credit<TAB><name and licence>`, then one sense per line, sorted by the word in small letters:
//! `word<TAB>part of speech<TAB>uses<TAB>definition`. A word's senses keep their dictionary's
//! order; `uses` counts how often the sense was seen in tagged text (0: unknown). Senses labelled
//! slang, derogatory, slur, offensive or vulgar are left out when the file is made.

pub mod wiktionary;
pub mod wordnet;

use std::io;
use std::path::Path;

use storage_mmap::MappedBytes;

pub const POS: [&str; 4] = ["noun", "verb", "adj", "adv"];
/// The part of speech of a line without a definition: the word is also the name of a place, person
/// or work this dictionary doesn't define.
pub const NAME: &str = "name";
/// Longest definition said, in bytes; a longer one ends at its last whole part.
const LONGEST: usize = 220;

#[derive(Clone, Debug, PartialEq)]
pub struct Sense {
    /// As the dictionary writes it ("PIN").
    pub word: String,
    pub pos: String,
    pub uses: u32,
    pub definition: String,
}

impl Sense {
    fn parse(line: &str) -> Option<Self> {
        let c: Vec<&str> = line.split('\t').collect();
        let [word, pos, uses, definition] = c[..] else { return None };
        Some(Self { word: word.into(), pos: pos.into(), uses: uses.parse().ok()?, definition: definition.into() })
    }

    fn row(&self) -> String {
        format!("{}\t{}\t{}\t{}\n", self.word, self.pos, self.uses, self.definition)
    }
}

pub struct Dictionary {
    file: MappedBytes,
    /// Where the senses start.
    start: usize,
    pub credit: String,
}

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

impl Dictionary {
    pub fn open(path: &Path) -> io::Result<Self> {
        let named = |e: io::Error| io::Error::new(e.kind(), format!("{}: {e}", path.display()));
        let file = MappedBytes::open(path).map_err(named)?;
        let (mut start, mut credit) = (0, None);
        while file.get(start) == Some(&b'#') {
            let end = file[start..].iter().position(|&b| b == b'\n').map_or(file.len(), |n| start + n + 1);
            let line = String::from_utf8_lossy(&file[start..end]);
            credit = credit.or_else(|| line.strip_prefix("#credit\t").map(|c| c.trim().to_string()));
            start = end;
        }
        let credit = credit.ok_or_else(|| named(bad("not a dictionary: no #credit line")))?;
        Ok(Self { file, start, credit })
    }

    /// The line at `at` (the start of a line), without its end.
    fn line(&self, at: usize) -> &[u8] {
        let rest = &self.file[at..];
        &rest[..rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len())]
    }

    /// The senses of exactly this word, in the dictionary's order.
    pub fn exact(&self, word: &str) -> Vec<Sense> {
        let word = word.to_lowercase();
        let key = |at: usize| String::from_utf8_lossy(self.line(at).split(|&b| b == b'\t').next().unwrap_or_default()).to_lowercase();
        let (mut lo, mut hi) = (self.start, self.file.len());
        // The first line whose word is not smaller; `lo` and `hi` are always starts of lines.
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let at = self.file[lo..mid].iter().rposition(|&b| b == b'\n').map_or(lo, |n| lo + n + 1);
            if key(at) < word { lo = at + self.line(at).len() + 1 } else { hi = at }
        }
        let mut out = Vec::new();
        while lo < self.file.len() && key(lo) == word {
            out.extend(std::str::from_utf8(self.line(lo)).ok().and_then(Sense::parse));
            lo += self.line(lo).len() + 1;
        }
        out
    }

    /// The senses of the word, else of the word it is a regular form of ("polygons").
    pub fn senses(&self, word: &str) -> Vec<Sense> {
        let word = word.trim();
        let own = self.exact(word);
        if !own.is_empty() {
            return own;
        }
        base_forms(word).into_iter().map(|(w, pos)| self.exact(&w).into_iter().filter(|s| s.pos == pos).collect::<Vec<_>>()).find(|v| !v.is_empty()).unwrap_or_default()
    }
}

/// What `word` may be a regular form of, and the part of speech that makes such forms (WordNet's
/// own rules of detachment).
fn base_forms(word: &str) -> Vec<(String, &'static str)> {
    const RULES: [(&str, &str, &str); 17] = [
        ("ses", "s", "noun"), ("xes", "x", "noun"), ("zes", "z", "noun"), ("ches", "ch", "noun"), ("shes", "sh", "noun"), ("ies", "y", "noun"), ("men", "man", "noun"), ("s", "", "noun"),
        ("ies", "y", "verb"), ("es", "e", "verb"), ("es", "", "verb"), ("s", "", "verb"), ("ed", "e", "verb"), ("ed", "", "verb"), ("ing", "e", "verb"), ("ing", "", "verb"),
        ("er", "", "adj"),
    ];
    let word = word.to_lowercase();
    let cut = |(end, new, pos): &(&str, &str, &'static str)| word.strip_suffix(end).filter(|stem| stem.len() > 1 && !stem.ends_with('s')).map(|stem| (format!("{stem}{new}"), *pos));
    RULES.iter().filter_map(cut).collect()
}

/// The definition as said: whole parts only, up to `LONGEST`.
pub fn shorten(definition: &str) -> &str {
    if definition.len() <= LONGEST {
        return definition;
    }
    let end = (0..=LONGEST).rev().find(|&i| definition.is_char_boundary(i)).unwrap_or(0);
    let cut = &definition[..end];
    cut.rfind(';').or_else(|| cut.rfind(',')).map_or(cut, |i| &cut[..i]).trim_end()
}

/// The definition itself says the word is one normal answers leave out: "(ethnic slur) …",
/// "offensive term for …", without a label a reader could go by.
fn says_hidden(definition: &str) -> bool {
    const BAD: [&str; 12] = ["offensive", "derogatory", "disparaging", "pejorative", "insulting", "contemptuous", "slur", "slurs", "slang", "vulgar", "obscene", "abusive"];
    const NAMING: [&str; 8] = ["term", "terms", "word", "words", "name", "names", "slur", "expression"];
    let lower = definition.to_lowercase();
    let start: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).take(8).collect();
    let Some(at) = start.iter().position(|w| BAD.contains(w)) else { return false };
    let aside = lower.starts_with('(') && lower.split(')').next().is_some_and(|a| a.contains(start[at]));
    aside || lower.starts_with("slang for") || start.iter().any(|w| NAMING.contains(w)) && [" for ", " of ", " used "].iter().any(|p| lower.contains(p))
}

/// The dictionary file: `senses` in their dictionary's order, sorted here by word.
pub fn to_text(credit: &str, notes: &[&str], mut senses: Vec<Sense>) -> String {
    senses.retain(|s| !says_hidden(&s.definition) && !s.word.is_empty() && !s.definition.is_empty() && !format!("{}{}", s.word, s.definition).contains(['\t', '\n']) && !s.word.starts_with('#'));
    senses.sort_by_cached_key(|s| s.word.to_lowercase());
    let mut out = format!("#credit\t{credit}\n");
    for n in notes {
        out.push_str(&format!("# {n}\n"));
    }
    senses.iter().for_each(|s| out.push_str(&s.row()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sense(word: &str, pos: &str, definition: &str) -> Sense {
        Sense { word: word.into(), pos: pos.into(), uses: 0, definition: definition.into() }
    }

    #[test]
    fn finds_every_word_and_its_forms() {
        let path = std::env::temp_dir().join(format!("peeso_dictionary_{}", std::process::id()));
        let words = ["blick", "blicket", "dax", "wug", "wug bird", "zorb"];
        let mut all: Vec<Sense> = words.iter().rev().map(|w| sense(w, "noun", &format!("a kind of {w}"))).collect();
        all.push(sense("WUG", "noun", "second"));
        all.push(sense("glorping", "adj", "own entry"));
        all.push(sense("glorp", "verb", "to glorp"));
        std::fs::write(&path, to_text("Test Dictionary (CC0 1.0)", &["a note"], all)).unwrap();
        let d = Dictionary::open(&path).unwrap();
        assert_eq!(d.credit, "Test Dictionary (CC0 1.0)");
        for w in words {
            assert_eq!(d.senses(w)[0].definition, format!("a kind of {w}"));
        }
        assert_eq!(d.senses("wug").iter().map(|s| s.definition.as_str()).collect::<Vec<_>>(), ["a kind of wug", "second"]);
        assert_eq!(d.senses("wug")[1].word, "WUG");
        assert_eq!(d.senses("Wugs").len(), 2);
        assert_eq!((d.senses("glorping")[0].pos.as_str(), d.senses("glorped")[0].pos.as_str()), ("adj", "verb"));
        for w in ["", "a", "wu", "wugg", "zzz", "#credit"] {
            assert!(d.senses(w).is_empty(), "{w}");
        }
        std::fs::write(&path, "word\tnoun\t0\tx\n").unwrap();
        assert!(Dictionary::open(&path).is_err());
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_definition_that_calls_the_word_offensive_is_left_out() {
        for d in ["(ethnic slur) a person from there", "offensive term for a fool", "a disparaging name for a wug", "(slang) a fool"] {
            assert!(says_hidden(d), "{d}");
        }
        for d in ["offensive to the mind", "a bird", "a word that names a thing", "characters used in slang"] {
            assert!(!says_hidden(d), "{d}");
        }
    }

    #[test]
    fn a_long_definition_ends_at_a_whole_part() {
        let long = format!("{}; {}", "a".repeat(150), "b".repeat(150));
        assert_eq!(shorten(&long), "a".repeat(150));
        assert_eq!(shorten("short; one"), "short; one");
    }
}
