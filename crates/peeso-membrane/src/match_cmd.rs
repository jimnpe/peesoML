//! `peeso-membrane match`: trains the matcher on the train part, chooses on dev, and, only with
//! `match-final`, scores the held-out half once.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::clues::{self, Clues, Vocab};
use crate::features::{Kinds, Row, Side, rows};
use crate::links::{Class, Key};
use crate::matcher::{Case, Model, cutoff, train};
use crate::names::Entry;
use crate::near;
use crate::own_cmd::{Paths, Sources, load};
use crate::split::{Groups, Part, leaks};
use crate::tally::{at_their_rate, count, memory, named, recount, table};

/// Seed of the split.
pub const SEED: u64 = 20270503;
/// False answers among those given may not be more than this.
pub const MOST_FALSE: f64 = 0.05;
pub const PAIRS: [&str; 3] = ["ConceptNet to dictionary", "ConceptNet to Wikidata", "Wikidata to dictionary"];
/// What came from WordNet is left out of the first, and allowed in the second.
pub const MODES: [&str; 2] = ["without-wordnet", "with-wordnet"];

pub struct Opts {
    pub near: PathBuf,
    /// Where models and reports go.
    pub out: PathBuf,
    pub seed: u64,
    /// Seed of the first split, only to report its leaks.
    pub old_seed: u64,
    /// Where to write the compared features of train and dev, to try another kind of model.
    pub dump: Option<PathBuf>,
}

/// part, entry number, right, features.
fn dump(path: &Path, learn: &[Item], dev: &[Item]) -> io::Result<()> {
    let mut t = String::new();
    for (part, list) in [("train", learn), ("dev", dev)] {
        for (n, i) in list.iter().enumerate() {
            for (f, r) in i.found.iter().zip(&i.rows) {
                t += &format!("{part}\t{n}\t{}\t{}\t{}\n", u8::from(i.right.contains(f.id.as_str())), i.class.map_or("none", |c| c.name()), r.map(|x| x.to_string()).join("\t"));
            }
        }
    }
    fs::write(path, t)
}

/// One entry to be matched, with everything known about it.
pub struct Item<'a> {
    pub entry: &'a Entry,
    pub part: Part,
    /// `None`: all its stated partners are missing from peesoML, so silence is right.
    pub class: Option<Class>,
    pub right: BTreeSet<&'a str>,
    pub found: Vec<&'a Entry>,
    pub rows: Vec<Row>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Right,
    Wrong,
    Silent,
}

impl Item<'_> {
    pub fn outcome(&self, given: Option<&str>) -> Outcome {
        match given {
            None => Outcome::Silent,
            Some(id) if self.right.contains(id) => Outcome::Right,
            Some(_) => Outcome::Wrong,
        }
    }
}

pub fn slug(name: &str) -> String {
    name.to_lowercase().replace(' ', "-")
}

pub fn keys(s: &Sources) -> [Key<'_>; 3] {
    [Key::new(&s.cn, &s.dict, s.cn_dict.clone()), Key::new(&s.cn, &s.wd, s.cn_wd.clone()), Key::new(&s.wd, &s.dict, s.wd_dict.clone())]
}

pub fn parts(s: &Sources, seed: u64) -> (HashMap<String, Part>, (usize, usize)) {
    let mut g = Groups::default();
    g.add(&s.cn, &s.cn_dict);
    g.add(&s.cn, &s.cn_wd);
    g.add(&s.wd, &s.wd_dict);
    (g.parts(seed), g.sizes())
}

/// Which kinds go together, from the right pairs of the train part.
pub fn kinds(k: &Key, clue: &Clues, side: &Side, part: &HashMap<String, Part>) -> Kinds {
    let mut out = Kinds::default();
    for (a, b) in k.pairs.keys().filter(|p| part[&p.0] == Part::Train) {
        out.learn(&clue[a].kind, &side.clues[b].main);
    }
    out
}

/// Entries of the wanted parts, with their candidates compared.
pub fn items<'a>(k: &Key<'a>, clue: &Clues, side: &Side<'a>, v: &Vocab, part: &HashMap<String, Part>, kinds: &Kinds, want: &[Part]) -> Vec<Item<'a>> {
    let known = k.entries();
    let of = known.iter().map(|(id, e)| (*id, Some(e.0), e.1.iter().filter_map(|b| k.right.get(b)).map(|b| b.id.as_str()).collect()));
    let none = k.none.iter().map(|id| (id.as_str(), None, BTreeSet::new()));
    let mut out = Vec::new();
    for (id, class, right) in of.chain(none).filter(|x| want.contains(&part[x.0])) {
        let entry = k.left.get(id).expect("kept");
        let found = side.candidates(entry, &clue[id]);
        let none = BTreeSet::new();
        let rows = rows(entry, &clue[id], &found, side, v, kinds, if part[id] == Part::Train { &right } else { &none });
        out.push(Item { entry, part: part[id], class, right, found, rows });
    }
    out
}

pub fn answered<'a>(m: &Model, i: &Item<'a>) -> Option<(&'a Entry, &'a str, f32, usize)> {
    m.answer(&i.rows).map(|(n, c)| (i.found[n], i.found[n].id.as_str(), c, n))
}

/// Which clue groups a mode's data has, per source.
fn coverage(name: &str, c: &Clues) {
    let [a, d, n, k] = clues::coverage(c).map(|x| 100.0 * x);
    println!("| {name} | {a:.0}% | {d:.0}% | {n:.0}% | {k:.0}% |");
}

/// Clues of the three sources in one mode.
pub fn all_clues(p: &Paths, o: &Opts, s: &Sources, wordnet: bool) -> io::Result<(Vocab, Clues, Clues, Clues)> {
    let mut v = Vocab::default();
    let dict = clues::dictionary(&s.dict, &p.dictionary_xml, &mut v)?;
    let wd = clues::wikidata(&s.wd, &p.wikidata_cache, &p.almanac, &mut v)?;
    let cn = clues::conceptnet(&s.cn, &near::read(&o.near)?, wordnet, &mut v);
    Ok((v, cn, wd, dict))
}

pub fn model_path(o: &Opts, pair: &str, mode: &str) -> PathBuf {
    o.out.join(format!("{}.{mode}.matcher", slug(pair)))
}

pub fn choose(p: &Paths, o: &Opts) -> io::Result<()> {
    fs::create_dir_all(&o.out)?;
    let start = Instant::now();
    let s = load(p)?;
    let ks = keys(&s);
    println!("# Matching between peesoML's own sources: train and dev (split seed {})\n\n## Leaks of the first split (seed {})\n", o.seed, o.old_seed);
    println!("| Sources | Words with senses in both halves | Right ends in both halves | Practice pairs sharing an end with a held-out pair | Joined to one in any way, third source included |\n|---|---|---|---|---|");
    for (name, l) in PAIRS.iter().zip(leaks(&[&ks[0].pairs, &ks[1].pairs, &ks[2].pairs], o.old_seed)) {
        println!("| {name} | {} | {} | {} of {} | {} |", l.words, l.right, l.same_key, l.practice, l.any_way);
    }
    println!("\n## Baselines on the first split's practice half, each left entry once\n");
    for (name, k) in PAIRS.iter().zip(&ks) {
        println!("{name}:\n\n| Entries | Number | Only namesake: right | wrong | silent | Best known namesake: right | wrong | silent |\n|---|---|---|---|---|---|---|---|\n{}", recount(k, o.old_seed));
    }
    let (part, (groups, biggest)) = parts(&s, o.seed);
    println!("\nThe new split keeps every group of joined IDs on one side: {groups} groups, {biggest} IDs in the biggest.");
    for (m, mode) in MODES.iter().enumerate() {
        let (v, cn, wd, dict) = all_clues(p, o, &s, m == 1)?;
        println!("\n# {mode}\n\n| Source | Other names | Definition | Neighbours | Kind |\n|---|---|---|---|---|");
        for (n, c) in [("ConceptNet", &cn), ("Wikidata", &wd), ("Dictionary", &dict)] {
            coverage(n, c);
        }
        let (dict, wikidata) = (Side::new(&s.dict, dict), Side::new(&s.wd, wd.clone()));
        for (i, (clue, side)) in [(&cn, &dict), (&cn, &wikidata), (&wd, &dict)].into_iter().enumerate() {
            let (k, name) = (&ks[i], PAIRS[i]);
            let kinds = kinds(k, clue, side, &part);
            let all = items(k, clue, side, &v, &part, &kinds, &[Part::Train, Part::Dev]);
            let (learn, dev): (Vec<Item>, Vec<Item>) = all.into_iter().partition(|i| i.part == Part::Train);
            let cases: Vec<Case> = learn.iter().map(|i| Case { rows: i.rows.clone(), right: i.found.iter().map(|f| i.right.contains(f.id.as_str())).collect() }).collect();
            let t = Instant::now();
            let mut model = train(&cases, &[]);
            let took = t.elapsed();
            model.cutoff = cutoff(dev.iter().filter_map(|i| model.best(&i.rows).map(|(n, c)| (c, i.right.contains(i.found[n].id.as_str())))).collect(), MOST_FALSE);
            model.write(&model_path(o, name, mode))?;
            fs::write(model_path(o, name, mode).with_extension("kinds"), kinds.lines(&v).join("\n"))?;
            let reach = |list: &[Item]| list.iter().filter(|i| i.found.iter().any(|f| i.right.contains(f.id.as_str()))).count();
            println!("\n## {name}, dev ({mode})\n\n{} train and {} dev entries; the right one is among the candidates for {} of the {} dev entries that have one. Trained in {:.1} s. Cut-off {:.3}.\n", learn.len(), dev.len(), reach(&dev), dev.iter().filter(|i| i.class.is_some()).count(), took.as_secs_f32(), model.cutoff);
            let methods = [("only namesake", count(&dev, |i| named(i, k, false))), ("best known namesake", count(&dev, |i| named(i, k, true))), ("matcher", count(&dev, |i| i.outcome(answered(&model, i).map(|a| a.1))))];
            println!("{}\n{}", table(&methods).0, at_their_rate(&dev, &model, &methods[..2]));
            if let Some(dir) = &o.dump {
                dump(&dir.join(format!("{}.{mode}.rows", slug(name))), &learn, &dev)?;
            }
            crate::decisions::write(&o.out.join(format!("{}.{mode}.dev.tsv", slug(name))), &dev, &model, k)?;
        }
    }
    println!("Whole run: {:.0} s, at most {} MB of memory.", start.elapsed().as_secs_f32(), memory());
    Ok(())
}

/// The held-out half, once: refuses when there already is a result.
pub fn finish(p: &Paths, o: &Opts) -> io::Result<()> {
    let done = o.out.join("held-out.scored");
    if done.exists() {
        return Err(io::Error::other(format!("the held-out half was scored already ({}); draw a new split first", done.display())));
    }
    let s = load(p)?;
    let ks = keys(&s);
    let (part, _) = parts(&s, o.seed);
    let mut models = Vec::new();
    for mode in MODES {
        for name in PAIRS {
            models.push(Model::read(&model_path(o, name, mode))?);
        }
    }
    fs::write(&done, format!("split seed {}\n", o.seed))?;
    println!("# Held-out half, scored once (split seed {})", o.seed);
    for (m, mode) in MODES.iter().enumerate() {
        let (v, cn, wd, dict) = all_clues(p, o, &s, m == 1)?;
        let (dict, wikidata) = (Side::new(&s.dict, dict), Side::new(&s.wd, wd.clone()));
        for (i, (clue, side)) in [(&cn, &dict), (&cn, &wikidata), (&wd, &dict)].into_iter().enumerate() {
            let (k, name, model) = (&ks[i], PAIRS[i], &models[m * 3 + i]);
            let kinds = kinds(k, clue, side, &part);
            let list = items(k, clue, side, &v, &part, &kinds, &[Part::HeldOut]);
            let methods = [("only namesake", count(&list, |i| named(i, k, false))), ("best known namesake", count(&list, |i| named(i, k, true))), ("matcher", count(&list, |i| i.outcome(answered(model, i).map(|a| a.1))))];
            let (text, passed) = table(&methods);
            println!("\n## {name} ({mode})\n\n{text}\n{}\n{}\n{}", at_their_rate(&list, model, &methods[..2]), crate::decisions::causes(&list, model), if passed { "PASSED." } else { "NOT PASSED: the names-only rule stays." });
            crate::decisions::write(&o.out.join(format!("{}.{mode}.held-out.tsv", slug(name))), &list, model, k)?;
            if m == 0 && i == 2 {
                let n = crate::decisions::conflicts(&o.out.join("conflicts.tsv"), &list, model, &crate::clues::facts(&p.almanac)?)?;
                println!("\n{n} matches where both sources name years and none is the same: side by side in conflicts.tsv.");
            }
        }
    }
    Ok(())
}

