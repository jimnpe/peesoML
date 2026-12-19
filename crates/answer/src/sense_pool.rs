//! Word senses across sources. Every source's concept for a word is its own sense: each
//! WordNet sense of a ConceptNet concept, each Wikidata item with that name. They compete:
//!
//! 1. A sense the question names ("cat, the person") wins.
//! 2. Context: words of the question (other than the word itself) and of recent topics that
//!    appear in a sense's own facts boost it; the senses with the most such words go on.
//! 3. Case hint: when the question writes the word in lower case, a sense whose label is all
//!    capitals ("HAMMER") is demoted below the others.
//! 4. Dominance: the sense with the most facts; a tie goes to the one WordNet lists first; a
//!    tie nothing settles keeps every tied sense.
//!
//! A ConceptNet concept's untagged facts ride with its leading WordNet sense (they used to be
//! kept whatever the sense) and count towards it; a concept with fewer than two WordNet senses,
//! or a tie WordNet can't settle, is one sense.

use std::collections::HashSet;

use crate::graph::Graph;
use crate::senses::sense_choice;

/// One competing sense: a concept in one image, optionally narrowed to one WordNet sense bit.
#[derive(Clone, Debug, PartialEq)]
pub struct Sense {
    pub graph: usize,
    pub id: u64,
    pub bit: Option<usize>,
    /// Facts it stands for (its edges; for the leading WordNet sense, plus untagged ones).
    pub count: u32,
    pub rank: Option<u32>,
    /// The question names it (its WordNet tag's last part).
    pub named: bool,
    /// Context words found in its own facts.
    pub evidence: usize,
    pub demoted: bool,
}

const STOP: &[&str] = &[
    "a", "an", "the", "is", "are", "was", "were", "be", "what", "whats", "what's", "where", "when", "who", "why", "how", "which", "do", "does",
    "did", "of", "for", "to", "in", "on", "at", "by", "with", "and", "or", "it", "its", "this", "that", "these", "those", "my", "your", "i",
    "you", "me", "can", "could", "would", "should", "used", "use", "cause", "causes", "if", "then", "there", "about", "from", "as", "so",
    "not", "no", "yes", "like", "kind", "thing", "some", "any",
];

/// Content words of a text, lower case, without stopwords (a trailing plural "s" dropped).
pub fn content_words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 1 && !STOP.contains(w))
        .map(|w| if w.len() > 3 && w.ends_with('s') && !w.ends_with("ss") { w[..w.len() - 1].to_string() } else { w.to_string() })
        .collect()
}

/// Is `label` written in capitals ("HAMMER", not "Linux" or "x86") while the question writes
/// the word otherwise?
fn shouting(label: &str, line: &str) -> bool {
    let letters: Vec<char> = label.chars().filter(|c| c.is_alphabetic()).collect();
    letters.len() >= 2 && letters.iter().all(|c| c.is_uppercase()) && !line.contains(label)
}

/// The senses of `ids` (a word's concepts, per image), with their evidence from `context`.
pub fn senses(graphs: &[Graph], ids: &[(usize, u64)], line: &str, context: &HashSet<String>) -> Vec<Sense> {
    let mut out = Vec::new();
    for &(gi, id) in ids {
        let g = &graphs[gi];
        let all = g.outgoing(id, &storage_mmap::Relation::ALL);
        let evidence = |bit: Option<usize>, untagged: bool| -> usize {
            let mut words: HashSet<String> = HashSet::new();
            for f in &all {
                let ok = match bit {
                    Some(b) => f.sense & (1 << b) != 0 || (untagged && f.sense == 0),
                    None => true,
                };
                if ok {
                    words.extend(content_words(&f.to));
                }
            }
            if let Some(tag) = bit.and_then(|b| g.sense_names().get(b)).and_then(|t| t.rsplit('/').next()) {
                words.insert(tag.to_string());
            }
            words.intersection(context).count()
        };
        let demoted = g.label(id).is_some_and(|l| shouting(l, line));
        let counts = g.sense_counts(id);
        let leading = if g.has_senses() { sense_choice(&counts, g.sense_names(), line, |b| g.sense_rank(id, b)) } else { None };
        let Some(lead) = leading else {
            out.push(Sense { graph: gi, id, bit: None, count: u32::from(g.degree(id)), rank: None, named: false, evidence: evidence(None, true), demoted });
            continue;
        };
        let words: Vec<String> = line.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(str::to_string).collect();
        let untagged = g.untagged_count(id);
        for b in (0..64).filter(|&b| counts[b] > 0) {
            let tag = g.sense_names().get(b).and_then(|t| t.rsplit('/').next()).unwrap_or("");
            out.push(Sense {
                graph: gi,
                id,
                bit: Some(b),
                count: counts[b] + if b == lead { untagged } else { 0 },
                rank: g.sense_rank(id, b),
                named: words.iter().any(|w| w == tag),
                evidence: evidence(Some(b), false),
                demoted,
            });
        }
    }
    out
}

/// The winning senses (more than one only on a tie nothing settles); every sense when there is
/// at most one.
pub fn choose(senses: &[Sense]) -> Vec<Sense> {
    if senses.len() < 2 {
        return senses.to_vec();
    }
    let named: Vec<Sense> = senses.iter().filter(|s| s.named).cloned().collect();
    let mut pool = if named.is_empty() { senses.to_vec() } else { named };
    let top = pool.iter().map(|s| s.evidence).max().unwrap_or(0);
    pool.retain(|s| s.evidence == top);
    if pool.iter().any(|s| !s.demoted) {
        pool.retain(|s| !s.demoted);
    }
    let most = pool.iter().map(|s| s.count).max().unwrap_or(0);
    pool.retain(|s| s.count == most);
    if pool.len() > 1 {
        let mut ranked: Vec<&Sense> = pool.iter().filter(|s| s.rank.is_some()).collect();
        ranked.sort_by_key(|s| s.rank);
        if let [a, rest @ ..] = ranked.as_slice()
            && rest.first().is_none_or(|b| a.rank < b.rank)
            && ranked.len() == pool.len()
        {
            return vec![(*a).clone()];
        }
    }
    pool
}

/// Keeps a fact found on concept `id` of image `gi` (WordNet bits `sense`) if a chosen sense
/// covers it: the whole concept, its WordNet sense, or (for a chosen WordNet sense of that
/// concept) an untagged fact.
pub fn keeps(chosen: &[Sense], gi: usize, id: u64, sense: u64) -> bool {
    chosen.iter().any(|s| s.graph == gi && s.id == id && s.bit.is_none_or(|b| sense == 0 || sense & (1 << b) != 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(graph: usize, bit: Option<usize>, count: u32, rank: Option<u32>) -> Sense {
        Sense { graph, id: graph as u64 + 1, bit, count, rank, named: false, evidence: 0, demoted: false }
    }

    #[test]
    fn dominance_context_case_and_names() {
        let cat_animal = s(0, Some(0), 40, Some(1));
        let cat_person = s(0, Some(1), 3, Some(2));
        let unix_cat = s(1, None, 6, None);
        assert_eq!(choose(&[cat_animal.clone(), cat_person.clone(), unix_cat.clone()]), vec![cat_animal.clone()]);
        let mut unix_ctx = unix_cat.clone();
        unix_ctx.evidence = 1;
        assert_eq!(choose(&[cat_animal.clone(), unix_ctx.clone()]), vec![unix_ctx], "context overrides dominance");
        let mut person = cat_person.clone();
        person.named = true;
        assert_eq!(choose(&[cat_animal.clone(), person.clone()]), vec![person]);
        let mut loud = s(1, None, 90, None);
        loud.demoted = true;
        assert_eq!(choose(&[cat_animal.clone(), loud]), vec![cat_animal.clone()], "an all-caps label is demoted");
        let tie = [s(0, None, 5, None), s(1, None, 5, None)];
        assert_eq!(choose(&tie).len(), 2, "a tie nothing settles keeps both");
        assert!(keeps(&[cat_animal.clone()], 0, 1, 0) && keeps(&[cat_animal.clone()], 0, 1, 1) && !keeps(&[cat_animal], 0, 1, 2));
    }

    #[test]
    fn words_and_shouting() {
        assert_eq!(content_words("What is a file system used for?"), ["file", "system"]);
        assert!(shouting("HAMMER", "what is a hammer?") && !shouting("HAMMER", "what is HAMMER?"));
        assert!(!shouting("Linux", "what is linux?") && !shouting("x", "what is x?"));
    }
}
