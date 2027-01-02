//! Word sense dominance. ConceptNet tags some facts with a WordNet sense of the concept
//! (`/c/en/cat/n/wn/animal`); the compiler keeps those tags as bits per edge. A concept's
//! facts are counted per sense, and answers use only the sense the question names, else the
//! one with the most facts. When the top senses tie, the one WordNet lists first wins:
//! WordNet orders a word's senses by how often they occur in its tagged texts, and ConceptNet
//! does not keep that order, so it is read from WordNet 3.0 itself into `<image>.senseranks`
//! (`peeso-cli sense-ranks`). Untagged facts are always kept.

use std::collections::HashMap;
use fs_err as fs;
use std::io;
use std::path::Path;

/// Licence line written at the top of a ranks file (WordNet's own terms ask for the notice).
pub const WORDNET_NOTICE: &str = "# Sense order from WordNet 3.0, Copyright 2006 by Princeton University. All rights reserved. Used under the WordNet 3.0 licence (free use, copy, modify and distribute with this notice); see https://wordnet.princeton.edu/license-and-commercial-use";

/// For each (word, ConceptNet sense tag), the first WordNet sense number with that tag.
#[derive(Clone, Debug, Default)]
pub struct SenseRanks {
    ranks: HashMap<(String, String), u32>,
}

impl SenseRanks {
    /// Reads `<image>.senseranks` (`word<TAB>tag<TAB>rank`), or nothing when it is absent.
    pub fn open(image: &Path) -> io::Result<Self> {
        let path = format!("{}.senseranks", image.display());
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        Ok(Self::parse(&text))
    }

    pub fn parse(text: &str) -> Self {
        let ranks = text
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let mut c = l.split('\t');
                Some(((c.next()?.to_string(), c.next()?.to_string()), c.next()?.parse().ok()?))
            })
            .collect();
        Self { ranks }
    }

    pub fn rank(&self, word: &str, tag: &str) -> Option<u32> {
        self.ranks.get(&(word.to_string(), tag.to_string())).copied()
    }

    pub fn len(&self) -> usize {
        self.ranks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ranks.is_empty()
    }
}

/// Builds the ranks file from a WordNet 3.0 `dict` folder (`index.sense`, `lexnames`): for
/// every word with senses in two or more lexicographer files of one part of speech, the lowest
/// sense number in each (`cat  n/wn/animal  1`, `cat  n/wn/person  2`).
pub fn build_ranks(dict: &Path) -> io::Result<String> {
    let lexnames: HashMap<String, String> = fs::read_to_string(dict.join("lexnames"))?
        .lines()
        .filter_map(|l| {
            let mut c = l.split_whitespace();
            Some((c.next()?.to_string(), c.next()?.split_once('.')?.1.to_string()))
        })
        .collect();
    let mut best: HashMap<(String, String), u32> = HashMap::new();
    for line in fs::read_to_string(dict.join("index.sense"))?.lines() {
        let mut c = line.split_whitespace();
        let (Some(key), Some(_offset), Some(number)) = (c.next(), c.next(), c.next()) else { continue };
        let Some((lemma, rest)) = key.split_once('%') else { continue };
        let mut f = rest.split(':');
        let (Some(ss_type), Some(file)) = (f.next(), f.next()) else { continue };
        let pos = match ss_type {
            "1" => "n",
            "2" => "v",
            "3" | "5" => "a",
            "4" => "r",
            _ => continue,
        };
        let (Some(lex), Ok(number)) = (lexnames.get(file), number.parse::<u32>()) else { continue };
        let tag = format!("{pos}/wn/{lex}");
        let e = best.entry((lemma.replace('_', " "), tag)).or_insert(number);
        *e = (*e).min(number);
    }
    let mut per_word: HashMap<(String, String), usize> = HashMap::new();
    for (word, tag) in best.keys() {
        *per_word.entry((word.clone(), tag[..1].to_string())).or_default() += 1;
    }
    let mut rows: Vec<(&(String, String), &u32)> = best.iter().filter(|((w, t), _)| per_word[&(w.clone(), t[..1].to_string())] > 1).collect();
    rows.sort();
    let mut out = format!("{WORDNET_NOTICE}\n# word\tsense tag\tfirst WordNet sense number with that tag\n");
    for ((word, tag), rank) in rows {
        out.push_str(&format!("{word}\t{tag}\t{rank}\n"));
    }
    Ok(out)
}

/// The sense to answer from: one the question names (its tag's last part, "person" for
/// `n/wn/person`), else the one with the most facts, else (on a tie) the tied sense WordNet
/// lists first. `None` (use every fact) when the concept has fewer than two tagged senses or
/// a tie that WordNet's order doesn't settle. `rank` gives a sense bit's WordNet number.
pub fn sense_choice(counts: &[u32; 64], names: &[String], line: &str, rank: impl Fn(usize) -> Option<u32>) -> Option<usize> {
    let tagged: Vec<usize> = (0..64).filter(|&b| counts[b] > 0).collect();
    if tagged.len() < 2 {
        return None;
    }
    let words: Vec<String> = line.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(str::to_string).collect();
    let named = |b: usize| names.get(b).and_then(|n| n.rsplit('/').next()).is_some_and(|last| words.iter().any(|w| w == last));
    if let Some(&b) = tagged.iter().find(|&&b| named(b)) {
        return Some(b);
    }
    let top = tagged.iter().map(|&b| counts[b]).max()?;
    let tied: Vec<usize> = tagged.into_iter().filter(|&b| counts[b] == top).collect();
    if tied.len() == 1 {
        return Some(tied[0]);
    }
    let mut ranked: Vec<(u32, usize)> = tied.iter().filter_map(|&b| rank(b).map(|r| (r, b))).collect();
    ranked.sort();
    match ranked.as_slice() {
        [only] => Some(only.1),
        [a, b, ..] if a.0 < b.0 => Some(a.1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_dominant_the_named_or_the_first_listed_sense() {
        let names = vec!["n/wn/animal".to_string(), "n/wn/person".to_string()];
        let none = |_| None;
        let mut counts = [0u32; 64];
        (counts[0], counts[1]) = (5, 2);
        assert_eq!(sense_choice(&counts, &names, "what is a cat?", none), Some(0));
        assert_eq!(sense_choice(&counts, &names, "what is a cat, the person?", none), Some(1));
        counts[1] = 5;
        assert_eq!(sense_choice(&counts, &names, "what is a cat?", none), None, "a tie WordNet can't settle keeps both");
        let wordnet = |b: usize| [Some(2), Some(1)][b];
        assert_eq!(sense_choice(&counts, &names, "what is a cat?", wordnet), Some(1), "the tie goes to WordNet's first sense");
        counts[1] = 0;
        assert_eq!(sense_choice(&counts, &names, "what is a cat?", wordnet), None, "one sense: nothing to choose");
    }

    #[test]
    fn reads_wordnet_order() {
        let dir = std::env::temp_dir().join(format!("peeso_senseranks_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("lexnames"), "05\tnoun.animal\t1\n18\tnoun.person\t1\n").unwrap();
        fs::write(dir.join("index.sense"), "cat%1:05:00:: 02121620 1 18\ncat%1:18:00:: 09900153 3 0\ncat%1:18:01:: 10153414 2 0\ndog%1:05:00:: 1 1 0\n").unwrap();
        let text = build_ranks(&dir).unwrap();
        let r = SenseRanks::parse(&text);
        assert_eq!((r.rank("cat", "n/wn/animal"), r.rank("cat", "n/wn/person")), (Some(1), Some(2)));
        assert_eq!(r.rank("dog", "n/wn/animal"), None, "a word with one sense file needs no order");
        assert!(text.starts_with("# Sense order from WordNet 3.0"));
        fs::remove_dir_all(dir).unwrap();
    }
}
