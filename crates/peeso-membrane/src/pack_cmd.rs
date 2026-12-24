//! The IT pack states no links, so a person marks them: everything another source has under one
//! of the pack's names, in plain words. What the matcher would answer goes to a file of its own,
//! written before anyone marks anything.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io;

use crate::clues::{Clue, Clues};
use crate::features::{Kinds, Side, rows};
use crate::match_cmd::{MODES, Opts, PAIRS, all_clues, keys, kinds, model_path, parts};
use crate::matcher::Model;
use crate::names::{Entries, Entry, key};
use crate::near::{self, Near};
use crate::own_cmd::{Paths, load};

/// "is a network device", from the pack's own lines.
fn said(facts: &str) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for line in facts.lines().filter(|l| !l.starts_with('#')) {
        let c: Vec<&str> = line.split('|').map(str::trim).collect();
        if let [a, relation, b, ..] = c[..] {
            let words = plain(relation);
            out.entry(a.into()).or_default().push(format!("{words} {b}"));
            out.entry(b.into()).or_default().push(format!("{a} {words} it"));
        }
    }
    out
}

/// A relation in words: "UsedFor" is "used for".
fn plain(relation: &str) -> String {
    let mut out = String::new();
    for c in relation.chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push(' ');
        }
        out.extend(c.to_lowercase());
    }
    out.replace("is a", "is a kind of")
}

/// What ConceptNet says about a word, a few facts of the more telling kinds first.
fn about(near: &[Near]) -> String {
    let mut list: Vec<(usize, String)> = near
        .iter()
        .filter_map(|n| {
            let rank = ["IsA", "UsedFor", "AtLocation", "PartOf", "HasContext", "Synonym", "RelatedTo"].iter().position(|r| *r == n.relation)?;
            (n.from).then(|| (rank, format!("{} {}", plain(&n.relation), n.other)))
        })
        .collect();
    list.sort();
    list.dedup();
    list.into_iter().map(|x| x.1).take(6).collect::<Vec<_>>().join("; ")
}

/// Writes `pack-sheet.tsv` (name, source, what the pack says, candidate ID, candidate in words)
/// and `pack-answers.tsv` (name, source, answer, confidence). Returns the number of questions.
pub fn sheet(p: &Paths, o: &Opts) -> io::Result<usize> {
    let s = load(p)?;
    let ks = keys(&s);
    let (part, _) = parts(&s, o.seed);
    let (mut v, cn, wd, dict) = all_clues(p, o, &s, false)?;
    let facts = said(&fs::read_to_string(&p.pack)?);
    let words: HashMap<String, Vec<Near>> = near::read(&o.near)?.into_iter().map(|(w, n)| (key(&w), n)).collect();
    let conceptnet: BTreeSet<String> = fs::read_to_string(&p.conceptnet_names)?.lines().filter_map(|l| l.split('\t').nth(1)).map(key).collect();
    let mut clue = Clues::new();
    for e in &s.pack.list {
        let list = facts.get(&e.id).cloned().unwrap_or_default();
        let kind = v.bag(list.iter().filter_map(|f| f.strip_prefix("is a kind of ")));
        clue.insert(e.id.clone(), Clue { near: v.bag(list.iter().map(String::as_str)), kind, ..Clue::default() });
    }
    let (mut sheet, mut answers) = (String::from("#name\tsource\tthe pack says\tcandidate\tin words\n"), String::from("#name\tsource\tanswer\tconfidence\n"));
    let mut n = 0;
    let line = |e: &Entry, source: &str, id: &str, words: &str| format!("{}\t{source}\t{}\t{id}\t{words}\n", e.shown, facts.get(&e.id).map(|f| f.iter().take(4).cloned().collect::<Vec<_>>().join("; ")).unwrap_or_default());
    for e in &s.pack.list {
        if conceptnet.contains(&e.names[0]) {
            n += 1;
            let says = words.get(&e.names[0]).map(|x| about(x)).unwrap_or_default();
            sheet += &line(e, "ConceptNet", &e.names[0], &format!("the word \"{}\"{}", e.names[0], if says.is_empty() { String::new() } else { format!(": {says}") }));
        }
    }
    let (dict, wikidata) = (Side::new(&s.dict, dict), Side::new(&s.wd, wd));
    // The pack has no key to learn from, so it borrows the matchers trained on ConceptNet.
    for (source, side, i) in [("the dictionary", &dict, 0), ("Wikidata", &wikidata, 1)] {
        let model = Model::read(&model_path(o, PAIRS[i], MODES[0]))?;
        let kinds: Kinds = kinds(&ks[i], &cn, side, &part);
        for e in &s.pack.list {
            let same = called(side.list, e);
            if same.is_empty() {
                continue;
            }
            n += 1;
            for b in &same {
                sheet += &line(e, source, &b.id, &b.shown);
            }
            let found = side.candidates(e, &clue[&e.id]);
            let rows = rows(e, &clue[&e.id], &found, side, &v, &kinds, &BTreeSet::new());
            let answer = model.answer(&rows);
            answers += &format!("{}\t{source}\t{}\t{:.3}\n", e.shown, answer.map_or("", |a| &found[a.0].id), answer.map_or(0.0, |a| a.1));
        }
    }
    fs::write(o.out.join("pack-sheet.tsv"), sheet)?;
    fs::write(o.out.join("pack-answers.tsv"), answers)?;
    Ok(n)
}

/// Everything that goes by the entry's name, best known first.
fn called<'a>(list: &'a Entries, e: &Entry) -> Vec<&'a Entry> {
    let mut out: Vec<&Entry> = e.names.iter().flat_map(|n| list.called(n, true)).collect();
    out.sort_by(|x, y| y.known.cmp(&x.known).then_with(|| x.id.cmp(&y.id)));
    out.dedup_by(|x, y| x.id == y.id);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facts_read_as_words_from_both_ends() {
        assert_eq!(plain("UsedFor"), "used for");
        let f = said("# c\nrouter | IsA | network device\n");
        assert_eq!(f["router"], ["is a kind of network device"]);
        assert_eq!(f["network device"], ["router is a kind of it"]);
        let near = |r: &str, o: &str| Near { uri: "/c/en/x".into(), relation: r.into(), from: true, other: o.into(), wordnet: false };
        assert_eq!(about(&[near("RelatedTo", "net"), near("IsA", "device"), near("IsA", "device")]), "is a kind of device; related to net");
    }
}
