//! Building the usage table from WordNet 3.0's usage domains (`;u` pointers) and from
//! Wiktionary sense labels, through the reviewable label map.

use std::collections::{HashMap, HashSet};

use crate::labels::{LabelMap, Labels};
use crate::usage::{UsageTable, content_words};
use crate::wiktionary::WikiSense;
use crate::wordnet::WordNet;

pub const WORDNET: &str = "WordNet 3.0";
pub const WIKTIONARY: &str = "Wiktionary";

/// The gloss without its quoted examples.
fn definition(gloss: &str) -> &str {
    gloss.split('"').next().unwrap_or(gloss)
}

/// The words that describe a synset: its lemmas, its direct hypernyms (and similar adjectives)
/// and the content words of its definition.
fn synset_words(wn: &WordNet, s: &crate::wordnet::Synset) -> HashSet<String> {
    let mut words: HashSet<String> = s.lemmas.iter().flat_map(|l| content_words(l)).collect();
    for h in wn.linked(s, &["@", "@i", "&"]) {
        words.extend(h.lemmas.iter().flat_map(|l| content_words(l)));
    }
    words.extend(content_words(definition(&s.gloss)));
    words
}

/// A synset (part of speech, offset) and the labels its usage domains give one of its words.
type SynsetLabels = ((char, u32), Labels);

/// Labelled senses from WordNet's usage domains, and per labelled word the words of its
/// other (unlabelled) senses.
pub fn from_wordnet(wn: &WordNet, map: &LabelMap) -> UsageTable {
    let mut table = UsageTable::default();
    let mut labelled: HashMap<String, Vec<SynsetLabels>> = HashMap::new();
    let mut keys: Vec<&(char, u32)> = wn.synsets.keys().collect();
    keys.sort();
    for key in keys {
        let s = &wn.synsets[key];
        for p in s.pointers.iter().filter(|p| p.symbol == ";u") {
            let Some(domain) = wn.get(p.target) else { continue };
            let Some(label) = map.get("wordnet", &domain.lemmas[0].replace(' ', "_")) else { continue };
            let words: Vec<usize> = if p.source_word == 0 { (0..s.lemmas.len()).collect() } else { vec![p.source_word as usize - 1] };
            for w in words.into_iter().filter_map(|w| s.lemmas.get(w)) {
                let v = labelled.entry(w.clone()).or_default();
                match v.iter_mut().find(|x| x.0 == *key) {
                    Some(x) => x.1.add(label),
                    None => {
                        let mut l = Labels::default();
                        l.add(label);
                        v.push((*key, l));
                    }
                }
            }
        }
    }
    let mut words: Vec<&String> = labelled.keys().collect();
    words.sort();
    for word in words {
        let senses = &labelled[word];
        let all = senses.len() >= wn.sense_count(word).max(1);
        for (key, labels) in senses {
            let s = &wn.synsets[key];
            table.add(word, *labels, WORDNET, &format!("synset {:08}-{}", s.offset, s.pos), all, synset_words(wn, s));
        }
        let mut plain: HashSet<String> = HashSet::new();
        for (p, _) in crate::wordnet::POS {
            for off in wn.index.get(&(word.clone(), p)).into_iter().flatten() {
                if let Some(s) = wn.get((p, *off)).filter(|s| !senses.iter().any(|x| x.0 == (s.pos, s.offset))) {
                    plain.extend(synset_words(wn, s));
                }
            }
        }
        if !plain.is_empty() {
            table.add(word, Labels::default(), WORDNET, "unlabelled senses", false, plain);
        }
    }
    table
}

/// Senses from Wiktionary (English section, every part of speech), all of one word: its
/// labelled senses, and the words of its unlabelled senses as one bag.
pub fn add_wiktionary_word(table: &mut UsageTable, senses: &[WikiSense], map: &LabelMap) {
    let labels_of = |ws: &WikiSense| {
        let mut labels = Labels::default();
        for l in ws.labels.iter().filter_map(|raw| map.get("wiktionary", raw)) {
            labels.add(l);
        }
        labels
    };
    let labelled = senses.iter().filter(|s| !labels_of(s).is_empty()).count();
    let Some(first) = senses.first().filter(|_| labelled > 0) else { return };
    let all = labelled == senses.len();
    let mut plain: HashSet<String> = HashSet::new();
    for ws in senses {
        let words = ws.words.iter().flat_map(|w| content_words(w));
        let labels = labels_of(ws);
        if labels.is_empty() {
            plain.extend(words);
        } else {
            table.add(&ws.word, labels, WIKTIONARY, &format!("{} sense {}", ws.pos, ws.number), all, words);
        }
    }
    if !plain.is_empty() {
        table.add(&first.word, Labels::default(), WIKTIONARY, "unlabelled senses", false, plain);
    }
}

/// Settles `all` ("every sense of the word is labelled") over both sources and every page of
/// the word: `wiktionary` counts (senses, labelled senses) per lowercased word over the whole
/// dump (a word's capitalised and acronym pages are separate pages); WordNet counts its own.
pub fn settle_all(table: &mut UsageTable, wn: &WordNet, wiktionary: &HashMap<String, (usize, usize)>) {
    for (word, senses) in table.senses.iter_mut() {
        let wn_total = wn.sense_count(word);
        let wn_labelled = senses.iter().filter(|s| s.source == WORDNET && !s.labels.is_empty()).count();
        let wk = wiktionary.get(word).copied().unwrap_or((0, 0));
        let all = (wn_total > 0 || wk.0 > 0) && wn_labelled >= wn_total && wk.1 >= wk.0;
        for s in senses.iter_mut() {
            s.all = all && !s.labels.is_empty();
        }
    }
}

/// Both tables in one (a word's senses from each source side by side).
pub fn merge(mut a: UsageTable, b: &UsageTable) -> UsageTable {
    for (w, senses) in &b.senses {
        for s in senses {
            a.add(w, s.labels, &s.source, &s.sense, s.all, b.words_of(s).into_iter().map(str::to_string));
        }
    }
    a
}

/// Header of `usage.tsv`, with the credit each source needs.
pub fn header(wordnet: bool, wiktionary: Option<&str>) -> String {
    let mut h = String::from("# peesoML usage table (peeso-cli fairness build-usage): word<TAB>labels<TAB>source<TAB>sense<TAB>all senses labelled<TAB>words of the sense\n");
    h.push_str("# Only labels and bags of words are kept, never definitions. Labels mapped by data/fairness/usage-labels.tsv.\n");
    if wordnet {
        h.push_str("# WordNet 3.0 Copyright 2006 by Princeton University. All rights reserved. Used under the WordNet 3.0 licence (see THIRD_PARTY_NOTICES.md).\n");
    }
    if let Some(dump) = wiktionary {
        h.push_str(&format!("# Wiktionary (English), {dump}: CC BY-SA 4.0, by Wiktionary contributors (https://en.wiktionary.org). This file is a derived work under the same licence.\n"));
    }
    h
}
