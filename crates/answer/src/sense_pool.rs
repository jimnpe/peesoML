//! Word senses across sources. Every source's concept for a word is its own sense: each
//! WordNet sense of a ConceptNet concept, each Wikidata item with that name. Senses from
//! different sources that are the same meaning are merged first (alignment): they share an
//! IsA target, a synonym, or at least `min_shared` facts (relation and target); merged senses
//! pool their facts and their counts and keep every source's facts (and so its credit).
//! Then the groups compete:
//!
//! 1. A group the question names ("cat, the person") wins.
//! 2. Context: words of the question (other than the word itself) and of recent topics that
//!    appear in a group's own facts; the groups with the most such words go on.
//! 3. Dominance: most facts; a tie goes to the one WordNet lists first.
//! 4. Case hint, only to break a tie that is left, and only for an ordinary dictionary word
//!    (one WordNet has): a group whose labels are all capitals ("HAMMER") is demoted.
//! 5. A tie nothing settles keeps every tied group.
//!
//! A ConceptNet concept's untagged facts ride with its leading WordNet sense and count
//! towards it; a concept with fewer than two WordNet senses (or a WordNet tie) is one sense.

use std::collections::HashSet;

use storage_mmap::Relation;

use crate::graph::Graph;
use crate::senses::sense_choice;

/// Shared facts that align two senses unless the dev list says otherwise.
pub const MIN_SHARED: usize = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct Sense {
    pub graph: usize,
    pub id: u64,
    pub bit: Option<usize>,
    pub count: u32,
    pub rank: Option<u32>,
    pub named: bool,
    pub shouting: bool,
    /// What it is called in the merge log ("ConceptNet 5.7 'cat' n/wn/animal").
    pub what: String,
    /// (relation id, target name) of its own facts.
    pub facts: HashSet<(u8, String)>,
    /// Content words of its facts' targets (and its WordNet tag), for context.
    pub words: HashSet<String>,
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

/// Is `label` written in capitals ("HAMMER", not "Linux") while the question writes it otherwise?
fn shouting(label: &str, line: &str) -> bool {
    let letters: Vec<char> = label.chars().filter(|c| c.is_alphabetic()).collect();
    letters.len() >= 2 && letters.iter().all(|c| c.is_uppercase()) && !line.contains(label)
}

/// The senses of a word's concepts `ids` (per image).
pub fn senses(graphs: &[Graph], ids: &[(usize, u64)], line: &str) -> Vec<Sense> {
    let words: Vec<String> = line.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(str::to_string).collect();
    let mut out = Vec::new();
    for &(gi, id) in ids {
        let g = &graphs[gi];
        let all = g.outgoing(id, &Relation::ALL);
        let own = |bit: Option<usize>, untagged: bool| -> (HashSet<(u8, String)>, HashSet<String>) {
            let keep = |s: u64| bit.is_none_or(|b| s & (1 << b) != 0 || (untagged && s == 0));
            let facts: HashSet<(u8, String)> = all.iter().filter(|f| keep(f.sense)).map(|f| (f.relation.id(), f.to.clone())).collect();
            let mut w: HashSet<String> = facts.iter().flat_map(|(_, t)| content_words(t)).collect();
            w.extend(bit.and_then(|b| g.sense_names().get(b)).and_then(|t| t.rsplit('/').next()).map(str::to_string));
            (facts, w)
        };
        let loud = g.label(id).is_some_and(|l| shouting(l, line));
        let name = g.name(id);
        let what = format!("{} '{}'{}", g.dataset(), g.label(id).unwrap_or(&name), g.first_credit_id(id).map(|q| format!(" {q}")).unwrap_or_default());
        let counts = g.sense_counts(id);
        let lead = if g.has_senses() { sense_choice(&counts, g.sense_names(), line, |b| g.sense_rank(id, b)) } else { None };
        let Some(lead) = lead else {
            let (facts, w) = own(None, true);
            out.push(Sense { graph: gi, id, bit: None, count: u32::from(g.degree(id)), rank: None, named: false, shouting: loud, what, facts, words: w });
            continue;
        };
        let untagged = g.untagged_count(id);
        for b in (0..64).filter(|&b| counts[b] > 0) {
            let tag = g.sense_names().get(b).map_or("", String::as_str);
            let (facts, w) = own(Some(b), b == lead);
            out.push(Sense {
                graph: gi,
                id,
                bit: Some(b),
                count: counts[b] + if b == lead { untagged } else { 0 },
                rank: g.sense_rank(id, b),
                named: words.iter().any(|x| tag.rsplit('/').next() == Some(x.as_str())),
                shouting: loud,
                what: format!("{what} {tag}"),
                facts,
                words: w,
            });
        }
    }
    out
}

/// Why two senses of different sources are one meaning, if they are.
fn aligned(a: &Sense, b: &Sense, min_shared: usize) -> Option<String> {
    if a.graph == b.graph {
        return None;
    }
    let mut shared: Vec<&(u8, String)> = a.facts.intersection(&b.facts).collect();
    shared.sort();
    if let Some((_, t)) = shared.iter().find(|(r, _)| *r == Relation::IsA.id()) {
        return Some(format!("both IsA {t}"));
    }
    if let Some((_, t)) = shared.iter().find(|(r, _)| *r == Relation::Synonym.id()) {
        return Some(format!("both have synonym {t}"));
    }
    (shared.len() >= min_shared).then(|| format!("{} shared facts", shared.len()))
}

/// Groups of aligned senses (indices into `senses`), and one log line per merge.
pub fn align(senses: &[Sense], min_shared: usize) -> (Vec<Vec<usize>>, Vec<String>) {
    let mut group: Vec<usize> = (0..senses.len()).collect();
    let mut log = Vec::new();
    for i in 0..senses.len() {
        for j in i + 1..senses.len() {
            if let Some(why) = aligned(&senses[i], &senses[j], min_shared) {
                let (gi, gj) = (group[i], group[j]);
                if gi != gj {
                    group.iter_mut().filter(|g| **g == gj).for_each(|g| *g = gi);
                    log.push(format!("{} = {} ({why})", senses[i].what, senses[j].what));
                }
            }
        }
    }
    let mut ids: Vec<usize> = group.clone();
    ids.sort_unstable();
    ids.dedup();
    (ids.iter().map(|g| (0..senses.len()).filter(|&i| group[i] == *g).collect()).collect(), log)
}

/// The winning senses (every member of the winning group or groups), and the merge log.
pub fn choose(senses: &[Sense], context: &HashSet<String>, in_wordnet: bool, min_shared: usize) -> (Vec<Sense>, Vec<String>) {
    let (groups, log) = align(senses, min_shared);
    if groups.len() < 2 {
        return (senses.to_vec(), log);
    }
    struct G<'a> {
        m: Vec<&'a Sense>,
        named: bool,
        evidence: usize,
        count: u32,
        rank: Option<u32>,
        loud: bool,
    }
    let mut pool: Vec<G> = groups
        .iter()
        .map(|g| {
            let m: Vec<&Sense> = g.iter().map(|&i| &senses[i]).collect();
            let words: HashSet<&String> = m.iter().flat_map(|s| &s.words).collect();
            G {
                named: m.iter().any(|s| s.named),
                evidence: words.iter().filter(|w| context.contains(**w)).count(),
                count: m.iter().map(|s| s.count).sum(),
                rank: m.iter().filter_map(|s| s.rank).min(),
                loud: m.iter().all(|s| s.shouting),
                m,
            }
        })
        .collect();
    if pool.iter().any(|g| g.named) {
        pool.retain(|g| g.named);
    }
    let top = pool.iter().map(|g| g.evidence).max().unwrap_or(0);
    pool.retain(|g| g.evidence == top);
    let most = pool.iter().map(|g| g.count).max().unwrap_or(0);
    pool.retain(|g| g.count == most);
    if pool.len() > 1 && pool.iter().all(|g| g.rank.is_some()) {
        let best = pool.iter().filter_map(|g| g.rank).min();
        if pool.iter().filter(|g| g.rank == best).count() == 1 {
            pool.retain(|g| g.rank == best);
        }
    }
    if pool.len() > 1 && in_wordnet && pool.iter().any(|g| !g.loud) {
        pool.retain(|g| !g.loud);
    }
    (pool.iter().flat_map(|g| g.m.iter().map(|s| (*s).clone())).collect(), log)
}

/// Keeps a fact found on concept `id` of image `gi` (WordNet bits `sense`) if a chosen sense
/// covers it: the whole concept, its WordNet sense, or an untagged fact of that concept.
pub fn keeps(chosen: &[Sense], gi: usize, id: u64, sense: u64) -> bool {
    chosen.iter().any(|s| s.graph == gi && s.id == id && s.bit.is_none_or(|b| sense == 0 || sense & (1 << b) != 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(graph: usize, bit: Option<usize>, count: u32, rank: Option<u32>, facts: &[(Relation, &str)]) -> Sense {
        let facts: HashSet<(u8, String)> = facts.iter().map(|(r, t)| (r.id(), t.to_string())).collect();
        let words = facts.iter().flat_map(|(_, t)| content_words(t)).collect();
        Sense { graph, id: graph as u64 + 1, bit, count, rank, named: false, shouting: false, what: format!("s{graph}"), facts, words }
    }

    #[test]
    fn align_then_compete() {
        let none = HashSet::new();
        let animal = s(0, Some(0), 40, Some(1), &[(Relation::IsA, "feline")]);
        let unix = s(1, None, 6, None, &[(Relation::IsA, "unix utility")]);
        let (won, log) = choose(&[animal.clone(), unix.clone()], &none, true, 2);
        assert_eq!((won, log.len()), (vec![animal.clone()], 0));
        let ctx: HashSet<String> = ["unix".to_string()].into();
        assert_eq!(choose(&[animal.clone(), unix.clone()], &ctx, true, 2).0, vec![unix], "context overrides dominance");
        // Same IsA target: one meaning, both kept, counts pooled (3 + 3 beats 5).
        let router_cn = s(0, None, 3, None, &[(Relation::IsA, "device")]);
        let router_wd = s(1, None, 3, None, &[(Relation::IsA, "device"), (Relation::Synonym, "network router")]);
        let worker = s(2, Some(1), 5, Some(2), &[(Relation::IsA, "worker")]);
        let (won, log) = choose(&[router_cn.clone(), router_wd.clone(), worker], &none, true, 2);
        assert_eq!((won, log), (vec![router_cn.clone(), router_wd], vec!["s0 = s1 (both IsA device)".to_string()]));
        // Case hint only breaks a tie, and only for a WordNet word.
        let mut loud = s(1, None, 40, None, &[(Relation::IsA, "file system")]);
        loud.shouting = true;
        let hammer = s(0, None, 40, None, &[(Relation::IsA, "tool")]);
        assert_eq!(choose(&[hammer.clone(), loud.clone()], &none, true, 2).0, vec![hammer.clone()]);
        assert_eq!(choose(&[hammer.clone(), loud.clone()], &none, false, 2).0.len(), 2, "not a WordNet word: no demotion");
        let mut big = loud.clone();
        big.count = 50;
        assert_eq!(choose(&[hammer, big.clone()], &none, true, 2).0, vec![big], "never against dominance");
        assert!(keeps(std::slice::from_ref(&animal), 0, 1, 0) && keeps(std::slice::from_ref(&animal), 0, 1, 1) && !keeps(&[animal], 0, 1, 2));
    }

    #[test]
    fn words_and_shouting() {
        assert_eq!(content_words("What is a file system used for?"), ["file", "system"]);
        assert!(shouting("HAMMER", "what is a hammer?") && !shouting("HAMMER", "what is HAMMER?"));
        assert!(!shouting("Linux", "what is linux?"));
    }
}
