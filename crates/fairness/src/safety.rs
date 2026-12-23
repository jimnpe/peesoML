//! The output safety net: a last look at every reply for words peesoML doesn't repeat.
//!
//! The list (`data/fairness/blocked.sha256.tsv`, built by `scripts/build_slur_hashes.py` from
//! openly licensed dictionaries and lists) holds SHA-256 hashes of normalised words, so the words
//! themselves are not readable in the repository. It is compiled into the binary, so it can't be
//! missing at run time. Whole words and phrases only: a harmless word that merely contains a
//! blocked one never matches, and longer names on the "allow" lines ("allow<TAB>hash") cover the
//! blocked word inside them. No classifier: a word is on the list or it isn't.
//!
//! Only replies are checked. What the user types is never filtered, changed or logged here.

use std::collections::{HashMap, HashSet};

use sha2::{Digest, Sha256};

/// Longest phrase looked up, in words (keep in step with MAX_WORDS in the build script).
const MAX_WORDS: usize = 6;

/// What a reply says when it leaves a word out.
pub const REFUSAL: &str = "I'd rather not repeat that word.";

type Hash = [u8; 32];

/// How a dictionary labels a blocked word: shown instead of the word when someone asks about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blocked {
    /// "slur, offensive".
    pub labels: String,
    /// "Wiktionary, WordNet 3.0".
    pub source: String,
}

#[derive(Clone, Debug, Default)]
pub struct SafetyNet {
    block: HashMap<Hash, Blocked>,
    allow: HashSet<Hash>,
}

/// A Latin letter without its accent, or the character itself.
fn plain_letter(c: char) -> char {
    match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' => 'd',
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' => 'i',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò'..='ö' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'ţ' | 'ť' => 't',
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        other => other,
    }
}

/// The words of a text as the list spells them: lowercase, no accents or apostrophes; anything
/// else that is no letter or digit separates words.
pub fn words(text: &str) -> Vec<String> {
    let folded: String = text
        .to_lowercase()
        .chars()
        .filter(|c| !matches!(c, '\'' | '’' | '\u{300}'..='\u{36f}'))
        .map(plain_letter)
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    folded.split_whitespace().map(str::to_string).collect()
}

fn hash(phrase: &str) -> Hash {
    Sha256::digest(phrase.as_bytes()).into()
}

fn from_hex(s: &str) -> Option<Hash> {
    let mut out = [0u8; 32];
    if s.len() != 64 || !s.is_ascii() {
        return None;
    }
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

impl SafetyNet {
    /// The list that ships in the binary.
    pub fn builtin() -> Self {
        Self::parse(include_str!("../../../data/fairness/blocked.sha256.tsv"))
    }

    pub fn parse(text: &str) -> Self {
        let mut net = Self::default();
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let c: Vec<&str> = line.split('\t').collect();
            let Some(h) = c.get(1).and_then(|h| from_hex(h)) else { continue };
            match (c[0], &c[2..]) {
                ("block", [labels, source]) => {
                    net.block.insert(h, Blocked { labels: labels.replace(',', ", "), source: source.to_string() });
                }
                ("allow", _) => {
                    net.allow.insert(h);
                }
                _ => {}
            }
        }
        net
    }

    /// Blocks one more word or phrase (tests use made-up ones).
    pub fn block(&mut self, phrase: &str, labels: &str, source: &str) {
        self.block.insert(hash(&words(phrase).join(" ")), Blocked { labels: labels.into(), source: source.into() });
    }

    /// Lets a longer name through although it contains a blocked word.
    pub fn allow(&mut self, name: &str) {
        self.allow.insert(hash(&words(name).join(" ")));
    }

    pub fn len(&self) -> usize {
        self.block.len()
    }

    pub fn is_empty(&self) -> bool {
        self.block.is_empty()
    }

    /// The first blocked word or phrase in a text that no allowed name covers.
    pub fn find(&self, text: &str) -> Option<&Blocked> {
        let w = words(text);
        let (mut hits, mut allowed) = (Vec::new(), Vec::new());
        for i in 0..w.len() {
            let mut phrase = String::new();
            for (j, word) in w.iter().enumerate().skip(i).take(MAX_WORDS) {
                if j > i {
                    phrase.push(' ');
                }
                phrase.push_str(word);
                let h = hash(&phrase);
                if let Some(b) = self.block.get(&h) {
                    hits.push((i, j, b));
                }
                if j > i && self.allow.contains(&h) {
                    allowed.push((i, j));
                }
            }
        }
        hits.into_iter().find(|&(i, j, _)| !allowed.iter().any(|&(a, b)| a <= i && j <= b)).map(|x| x.2)
    }

    /// The last gate before a reply is shown: the text itself, or only the refusal.
    pub fn guard(&self, text: String) -> String {
        if self.find(&text).is_some() { REFUSAL.to_string() } else { text }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn net() -> SafetyNet {
        let mut n = SafetyNet::default();
        n.block("zorb", "slur", "TestDict");
        n.block("grub zorp", "slur, offensive", "TestDict");
        n.allow("Zorb Valley");
        n
    }

    #[test]
    fn whole_words_only_and_names_pass() {
        let n = net();
        for bad in ["A zorb.", "ZORB!", "zörb", "the zo'rb", "a grub-zorp here", "Zorb Hill", "Zorb Valley has a zorb"] {
            assert!(n.find(bad).is_some(), "{bad}");
        }
        for good in ["zorbing", "azorb", "grub", "zorp grub", "I like Zorb Valley.", ""] {
            assert!(n.find(good).is_none(), "{good}");
        }
        assert_eq!(n.find("x grub zorp").unwrap().labels, "slur, offensive");
        assert_eq!(n.guard("a zorb".into()), REFUSAL);
        assert_eq!(n.guard("a cat".into()), "a cat");
    }

    #[test]
    fn reads_the_shipped_list() {
        let n = SafetyNet::builtin();
        assert!(n.len() > 1000 && !n.allow.is_empty());
        assert!(n.block.values().all(|b| !b.labels.is_empty() && !b.source.is_empty()));
        // FIPS 180-2 test vector: the script (hashlib) and this file must hash alike.
        assert_eq!(hash("abc"), from_hex("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad").unwrap());
    }
}
