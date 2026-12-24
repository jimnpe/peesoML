//! A dictionary from the WordNet database files (`data.*`, `index.*`), which Princeton WordNet
//! and Open English WordNet share.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;

use fairness::labels::{Label, LabelMap};
use fairness::wordnet::{POS, WordNet, clean};

use crate::{NAME, Sense};

/// The definition without the examples that follow it.
fn definition(gloss: &str) -> &str {
    let quote = gloss.find("; \"").or_else(|| gloss.find(" \"").filter(|&i| i > 0 && gloss[..i].ends_with(';')));
    gloss[..quote.unwrap_or(gloss.len())].trim().trim_end_matches([';', ':', '.', ' '])
}

/// (part of speech, synset, word).
type Entry = (char, u32, String);

/// WordNet's name for each sense ("dog%1:05:00::"), which later editions keep, with how often it
/// was seen in tagged text.
fn sense_keys(dict: &Path) -> HashMap<Entry, (String, u32)> {
    let text = std::fs::read_to_string(dict.join("index.sense")).unwrap_or_default();
    let read = |line: &str| {
        let c: Vec<&str> = line.split_whitespace().collect();
        let (lemma, rest) = c.first()?.split_once('%')?;
        let pos = match rest.chars().next()? {
            '1' => 'n',
            '2' => 'v',
            '4' => 'r',
            _ => 'a',
        };
        Some(((pos, c.get(1)?.parse().ok()?, clean(lemma)), (c[0].to_string(), c.get(3)?.parse().ok()?)))
    };
    text.lines().filter_map(read).collect()
}

/// The senses whose usage labels normal answers leave out, among the labels `trusted` accepts.
fn hidden(wn: &WordNet, labels: &LabelMap, trusted: impl Fn(Label) -> bool) -> HashSet<Entry> {
    let mut out = HashSet::new();
    for s in wn.synsets.values() {
        for p in s.pointers.iter().filter(|p| p.symbol == ";u") {
            let label = wn.get(p.target).and_then(|domain| labels.get("wordnet", &domain.lemmas[0].replace(' ', "_")));
            if label.is_some_and(|l| l.hidden() && trusted(l)) {
                let words = s.lemmas.iter().enumerate().filter(|(i, _)| p.source_word == 0 || p.source_word as usize == i + 1);
                out.extend(words.map(|(_, w)| (s.pos, s.offset, w.clone())));
            }
        }
    }
    out
}

/// The definition itself marks the sense as informal or old: "(colloquial) ...".
fn marginal(definition: &str) -> bool {
    let aside = definition.strip_prefix('(').and_then(|d| d.split(')').next()).unwrap_or_default();
    ["colloquial", "informal", "archaic", "obsolete", "dated", "old-fashioned"].iter().any(|w| aside.contains(w))
}

/// Words that name a place, person or work ("Indiana") by a sense Princeton WordNet has and `kept`
/// (the sense keys of the edition read) has not: Open English WordNet dropped most names, and
/// without them "Indiana" is only a pop artist.
fn lost_names(princeton: &WordNet, known: &HashMap<Entry, (String, u32)>, kept: &HashSet<&str>) -> HashSet<String> {
    let named = |(p, o, w): &&Entry| {
        let s = princeton.get((*p, *o));
        s.is_some_and(|s| s.pointers.iter().any(|p| p.symbol == "@i") && s.lemmas.iter().zip(&s.written).any(|(l, written)| l == w && written.contains(char::is_uppercase)))
    };
    known.iter().filter(|(_, (key, _))| !kept.contains(key.as_str())).map(|(e, _)| e).filter(named).map(|(_, _, w)| w.clone()).collect()
}

/// Every sense of every word: parts of speech and senses with more uses first, else in the
/// dictionary's order. `princeton`: WordNet 3.0's folder. Open English WordNet has no use counts,
/// and marks many plain words for bad things ("cheater") or people ("teacher") as disparaging, so
/// both come from there.
pub fn read(dict: &Path, princeton: &Path, labels: &LabelMap) -> io::Result<Vec<Sense>> {
    let wn = WordNet::open(dict)?;
    let (keys, known) = (sense_keys(dict), sense_keys(princeton));
    let uses: HashMap<&str, u32> = known.values().map(|(k, n)| (k.as_str(), *n)).collect();
    let old = WordNet::open(princeton)?;
    let lost = lost_names(&old, &known, &keys.values().map(|(k, _)| k.as_str()).collect());
    let bad: HashSet<&str> = hidden(&old, labels, |_| true).iter().filter_map(|e| known.get(e)).map(|(k, _)| k.as_str()).collect();
    let marked = hidden(&wn, labels, |l| l != Label::Derogatory);
    let mut words: Vec<&String> = wn.index.keys().map(|(w, _)| w).collect();
    words.sort_unstable();
    words.dedup();
    let mut out = Vec::new();
    for word in words {
        let mut by_pos: Vec<Vec<Sense>> = Vec::new();
        for (p, name) in POS {
            let mut senses = Vec::new();
            for s in wn.index.get(&(word.clone(), p)).into_iter().flatten().filter_map(|&o| wn.get((p, o))) {
                let entry = (p, s.offset, word.clone());
                let key = keys.get(&entry).map_or("", |k| &k.0);
                if !marked.contains(&entry) && !bad.contains(key) {
                    let written = s.lemmas.iter().position(|l| l == word).map_or(word, |i| &s.written[i]);
                    senses.push(Sense { word: written.clone(), pos: name.into(), uses: uses.get(key).copied().unwrap_or(0), definition: definition(&s.gloss).into() });
                }
            }
            senses.sort_by_key(|s| (marginal(&s.definition), std::cmp::Reverse(s.uses)));
            by_pos.push(senses);
        }
        by_pos.sort_by_key(|v| std::cmp::Reverse(v.iter().map(|s| s.uses).sum::<u32>()));
        out.extend(by_pos.into_iter().flatten());
        if lost.contains(word) {
            out.push(Sense { word: word.clone(), pos: NAME.into(), uses: 0, definition: "-".into() });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn examples_are_cut_and_labelled_senses_left_out() {
        assert!(marginal("(colloquial) a hat") && !marginal("(physics) an informal hat"));
        assert_eq!(definition("a small wug; \"the wug ran\"; \"two wugs\""), "a small wug");
        assert_eq!(definition("a wug called \"Bob\"; very small"), "a wug called \"Bob\"; very small");
        assert_eq!(definition("a tax on wugs."), "a tax on wugs");
        let dir = std::env::temp_dir().join(format!("peeso_wndb_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let data = "00000001 03 n 01 slang 0 000 | informal words  \n00000002 03 n 02 wug 0 blick 0 001 ;u 00000001 n 0101 | a bad name  \n00000003 03 n 01 wug 0 000 | a small bird; \"a wug sang\"  \n";
        let index = "blick n 1 0 1 0 00000002  \nslang n 1 0 1 0 00000001  \nwug n 2 0 2 0 00000002 00000003  \n";
        std::fs::write(dir.join("data.noun"), data).unwrap();
        std::fs::write(dir.join("index.noun"), index).unwrap();
        std::fs::write(dir.join("data.verb"), "00000009 29 v 01 wug 0 000 00 | to sing  \n").unwrap();
        std::fs::write(dir.join("index.verb"), "wug v 1 0 1 0 00000009  \n").unwrap();
        for f in ["data.adj", "index.adj", "data.adv", "index.adv"] {
            std::fs::write(dir.join(f), "").unwrap();
        }
        std::fs::write(dir.join("index.sense"), "wug%2:29:00:: 00000009 1 5\nwug%1:03:00:: 00000002 1 0\nblick%1:03:00:: 00000002 1 0\n").unwrap();
        let all = read(&dir, &dir, &LabelMap::parse("wordnet\tslang\tslang\n").unwrap()).unwrap();
        let of = |w: &str| all.iter().filter(|s| s.word == w).map(|s| (s.pos.as_str(), s.uses, s.definition.as_str())).collect::<Vec<_>>();
        assert_eq!(of("wug"), [("verb", 5, "to sing"), ("noun", 0, "a small bird")]);
        assert_eq!(of("blick"), [("noun", 0, "a bad name")], "the label is on the other word only");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
