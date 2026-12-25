//! `peeso-membrane link`: the links between peesoML's own sources, written down with where each
//! comes from. A link a source states is "stated". Everything else is "inferred": between
//! ConceptNet and Wikidata and between Wikidata and the dictionary by the matcher (the repo admin's
//! exception, 2026-12-24, it didn't pass its gate), between ConceptNet and the dictionary by
//! names alone. No other program reads the files.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use crate::clues::{self, Clues, Vocab};
use crate::features::{GROUPS, Kinds, Side, rows};
use crate::links::{Key, by_name, share_name};
use crate::match_cmd::{MODES, Opts, PAIRS, all_clues, keys, kinds, model_path, parts, slug};
use crate::matcher::Model;
use crate::names::{Entries, Entry, key};
use crate::near;
use crate::own_cmd::{Paths, Sources, load};

pub const HEAD: &str = "#left\tright\ttag\tby\tconfidence\tname in common\twhy\tleft shown\tright shown";

/// ConceptNet's plain words that a Wikidata item goes by and that have no link of their own.
fn open_words(s: &Sources, names: &Path) -> io::Result<Entries> {
    let linked: HashSet<&str> = s.cn_wd.keys().filter_map(|k| k.0.split('/').nth(3)).collect();
    let mut out = Entries::default();
    for word in fs::read_to_string(names)?.lines().filter_map(|l| l.split('\t').nth(1)) {
        let (id, name) = (word.replace(' ', "_"), key(word));
        if !linked.contains(id.as_str()) && (s.wd.called(&name, true).next().is_some() || s.dict.called(&name, false).next().is_some()) {
            out.add(Entry { id: format!("/c/en/{id}"), shown: word.into(), names: vec![name], ..Entry::default() });
        }
    }
    out.index();
    Ok(out)
}

/// The words whose facts `conceptnet-near` has to collect first.
pub fn words(p: &Paths, out: &Path) -> io::Result<usize> {
    let list = open_words(&load(p)?, &p.conceptnet_names)?;
    fs::write(out, list.list.iter().map(|e| format!("{}\n", e.id)).collect::<String>())?;
    Ok(list.list.len())
}

fn line(w: &mut impl Write, a: &Entry, b: &Entry, tag: &str, by: &str, sure: &str, why: &str) -> io::Result<()> {
    writeln!(w, "{}\t{}\t{tag}\t{by}\t{sure}\t{}\t{why}\t{}\t{}", a.id, b.id, if share_name(a, b) { "yes" } else { "no" }, a.shown, b.shown)
}

/// The groups of clues that spoke for it, the strongest first.
fn why(m: &Model, row: &crate::features::Row) -> String {
    let mut g: Vec<(f32, &str)> = m.why(row).into_iter().zip(GROUPS).filter(|x| x.0 > 0.0 && x.1 != "bias").collect();
    g.sort_by(|a, b| b.0.total_cmp(&a.0));
    g.iter().map(|(x, n)| format!("{n} +{x:.1}")).collect::<Vec<_>>().join(", ")
}

struct Matching<'a> {
    model: Model,
    kinds: Kinds,
    side: &'a Side<'a>,
    vocab: &'a Vocab,
}

impl Matching<'_> {
    fn links(&self, w: &mut impl Write, list: &[Entry], clue: &Clues, skip: &HashSet<&str>) -> io::Result<usize> {
        let mut n = 0;
        for a in list.iter().filter(|a| !skip.contains(a.id.as_str())) {
            let found = self.side.candidates(a, &clue[&a.id]);
            let r = rows(a, &clue[&a.id], &found, self.side, self.vocab, &self.kinds, &BTreeSet::new());
            if let Some((i, sure)) = self.model.answer(&r) {
                line(w, a, found[i], "inferred", "the matcher", &format!("{sure:.3}"), &why(&self.model, &r[i]))?;
                n += 1;
            }
        }
        Ok(n)
    }
}

fn stated(w: &mut impl Write, k: &Key) -> io::Result<usize> {
    for ((a, b), credit) in &k.pairs {
        let credit: Vec<&str> = credit.iter().map(String::as_str).collect();
        line(w, k.left.get(a).expect("kept"), k.right.get(b).expect("kept"), "stated", &credit.join("; "), "", "")?;
    }
    Ok(k.pairs.len())
}

/// `more_near`: the facts around the words of [`words`].
pub fn run(p: &Paths, o: &Opts, more_near: &Path, out: &Path) -> io::Result<()> {
    fs::create_dir_all(out)?;
    let s = load(p)?;
    let ks = keys(&s);
    let (part, _) = parts(&s, o.seed);
    let (mut v, cn, wd, dict) = all_clues(p, o, &s, false)?;
    let open = open_words(&s, &p.conceptnet_names)?;
    let counts = v.counts();
    let open_clues = clues::conceptnet(&open, &near::read(more_near)?, false, &mut v);
    v.put_back(counts);
    let (dict, wikidata) = (Side::new(&s.dict, dict), Side::new(&s.wd, wd.clone()));
    let file = |i: usize| -> io::Result<BufWriter<fs::File>> {
        let mut w = BufWriter::new(fs::File::create(out.join(format!("{}.links.tsv", slug(PAIRS[i]))))?);
        writeln!(w, "{HEAD}")?;
        Ok(w)
    };
    println!("| Sources | Stated | Inferred | By |\n|---|---|---|---|");

    let mut w = file(0)?;
    let said = stated(&mut w, &ks[0])?;
    let has: HashSet<&str> = s.cn_dict.keys().filter_map(|k| k.0.split('/').nth(3)).collect();
    let mut n = 0;
    for a in open.list.iter().filter(|a| !has.contains(&a.id[6..])) {
        if let Some(b) = by_name(a, &s.dict, false) {
            line(&mut w, a, b, "inferred", "the only one with the name", "", "")?;
            n += 1;
        }
    }
    w.flush()?;
    println!("| {} | {said} | {n} | names alone |", PAIRS[0]);

    let known: HashMap<usize, HashSet<&str>> = HashMap::from([(1, s.cn_wd.keys().map(|k| k.0.as_str()).collect()), (2, s.wd_dict.keys().map(|k| k.0.as_str()).collect())]);
    for (i, learned, side, list, clue) in [(1, &cn, &wikidata, &open.list, &open_clues), (2, &wd, &dict, &s.wd.list, &wd)] {
        let m = Matching { model: Model::read(&model_path(o, PAIRS[i], MODES[0]))?, kinds: kinds(&ks[i], learned, side, &part), side, vocab: &v };
        let mut w = file(i)?;
        let said = stated(&mut w, &ks[i])?;
        let n = m.links(&mut w, list, clue, &known[&i])?;
        w.flush()?;
        println!("| {} | {said} | {n} | the matcher, not passed: the repo admin's exception |", PAIRS[i]);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_says_whether_it_is_stated_or_inferred() {
        let e = |id: &str, name: &str| Entry { id: id.into(), shown: name.into(), names: vec![name.into()], ..Entry::default() };
        let mut out = Vec::new();
        line(&mut out, &e("/c/en/router", "router"), &e("Q5318", "router"), "inferred", "the matcher", "0.910", "name +6.0").unwrap();
        let text = String::from_utf8(out).unwrap();
        assert_eq!(text, "/c/en/router\tQ5318\tinferred\tthe matcher\t0.910\tyes\tname +6.0\trouter\trouter\n");
        assert_eq!(text.trim_end().split('\t').count(), HEAD.split('\t').count());
    }
}
