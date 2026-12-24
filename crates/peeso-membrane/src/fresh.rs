//! Does it help to answer only when the two share a name? Asked on entries that peesoML never
//! had: ConceptNet words its image leaves out, and Wikidata items its almanac leaves out. None is
//! joined to anything the matcher learned from. The matcher is the one of Phase 1b, unchanged.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use wikidata::concept_id;
use wikidata::fetch::{Cache, Endpoint};
use wikidata::sparql::{self, BATCH, LABELS_DIR, STATEMENTS_DIR};

use crate::clues;
use crate::features::Side;
use crate::links::{Class, Key, Pairs, share_name};
use crate::match_cmd::{Item, MODES, MOST_FALSE, Opts, Outcome, PAIRS, all_clues, answered, items, keys, kinds, model_path, parts, slug};
use crate::matcher::{Case, Model, cutoff, range, train};
use crate::near;
use crate::own;
use crate::own_cmd::{Paths, Sources, load};
use crate::split::{Part, changed_over};

/// Wikidata items asked for.
pub const MOST: usize = 6000;

/// Its links lead to nothing the matcher learned or chose from.
fn untouched<'a>(ends: impl IntoIterator<Item = &'a String>, part: &HashMap<String, Part>) -> bool {
    ends.into_iter().all(|b| part.get(b).is_none_or(|p| *p == Part::HeldOut))
}

fn by_left(p: &Pairs) -> BTreeMap<&String, Vec<&String>> {
    let mut out: BTreeMap<&String, Vec<&String>> = BTreeMap::new();
    for (a, b) in p.keys() {
        out.entry(a).or_default().push(b);
    }
    out
}

/// Items with a WordNet ID that peesoML doesn't have, drawn by seed.
fn draw(s: &Sources, part: &HashMap<String, Part>, seed: u64) -> Vec<String> {
    let mut list: Vec<&String> = by_left(&s.wd_dict).into_iter().filter(|(a, b)| s.wd.get(a).is_none() && untouched(b.iter().copied(), part)).map(|x| x.0).collect();
    list.sort_by_key(|q| concept_id(&format!("fresh/{seed}/{q}")));
    list.truncate(MOST);
    list.into_iter().cloned().collect()
}

/// Names and statements of the drawn items, for this test only: nothing is added to peesoML.
pub fn fetch(p: &Paths, o: &Opts, cache: &Cache, ep: &mut dyn Endpoint) -> io::Result<usize> {
    let s = load(p)?;
    let list = draw(&s, &parts(&s, o.seed).0, o.seed);
    for (n, chunk) in list.chunks(BATCH).enumerate() {
        cache.get(&format!("{LABELS_DIR}/{n:05}.tsv"), &sparql::labels(chunk), ep)?;
        cache.get(&format!("{STATEMENTS_DIR}/{n:05}.tsv"), &sparql::statements(chunk), ep)?;
    }
    fs::write(cache.path("almanac.none"), "")?;
    Ok(list.len())
}

/// Right, wrong, silent.
type Three = [usize; 3];

fn share(c: Three) -> String {
    let n = c[0] + c[1];
    let (low, high) = range(c[1], n);
    if n == 0 { "no answers".into() } else { format!("{:.1}% ({} of {n}; {:.1}% to {:.1}%)", 100.0 * c[1] as f64 / n as f64, c[1], 100.0 * low, 100.0 * high) }
}

/// The matcher as it is, beside the matcher that stays silent when no name is shared.
fn compare(list: &[Item], m: &Model) -> String {
    let mut rows: BTreeMap<Option<Class>, [Three; 2]> = BTreeMap::new();
    let mut all = [[0; 3]; 2];
    let mut lost = [0; 3];
    for i in list {
        let given = answered(m, i);
        let named = given.filter(|g| share_name(i.entry, g.0));
        for (n, g) in [given, named].into_iter().enumerate() {
            let k = i.outcome(g.map(|g| g.1)) as usize;
            rows.entry(i.class).or_default()[n][k] += 1;
            all[n][k] += 1;
        }
        if given.is_some() && named.is_none() {
            lost[i.outcome(given.map(|g| g.1)) as usize] += 1;
        }
    }
    let mut t = String::from("| Entries | Number | Matcher: right | wrong | silent | Only with a shared name: right | wrong | silent |\n|---|---|---|---|---|---|---|---|\n");
    // The entries with no right partner come last.
    for (c, [a, b]) in rows.iter().filter(|r| r.0.is_some()).chain(rows.iter().filter(|r| r.0.is_none())) {
        t += &format!("| {} | {} | {} | {} | {} | {} | {} | {} |\n", c.map_or("none of these is right", |c| c.name()), a.iter().sum::<usize>(), a[0], a[1], a[2], b[0], b[1], b[2]);
    }
    t + &format!("\nFalse among the answers: {} as it is, {} with the rule. The rule takes away {} right and {} wrong answers.\n", share(all[0]), share(all[1]), lost[Outcome::Right as usize], lost[Outcome::Wrong as usize])
}

fn write(path: &Path, list: &[Item], m: &Model, k: &Key) -> io::Result<()> {
    crate::decisions::write(path, list, m, k)
}

/// Scores once, then refuses.
pub fn score(p: &Paths, o: &Opts, cache: &Path) -> io::Result<()> {
    let out = o.out.join("fresh");
    if out.exists() {
        return Err(io::Error::other(format!("the fresh entries were scored already ({})", out.display())));
    }
    let s = load(p)?;
    let ks = keys(&s);
    let (part, _) = parts(&s, o.seed);
    let (mut v, cn, wd, dict) = all_clues(p, o, &s, false)?;
    let (dict, wikidata) = (Side::new(&s.dict, dict), Side::new(&s.wd, wd.clone()));

    // ConceptNet's words that the image leaves out, and the fetched items.
    let (new_cn, links, _) = own::conceptnet(&p.conceptnet_links, &p.conceptnet_names, false)?;
    let none: PathBuf = cache.join("almanac.none");
    let new_wd = own::wikidata(cache, &none)?;
    let counts = v.counts();
    let new_cn_clues = clues::conceptnet(&new_cn, &near::read(&o.near)?, false, &mut v);
    let new_wd_clues = clues::wikidata(&new_wd, cache, &none, &mut v)?;
    v.put_back(counts);
    let stated = |whose: &str| -> Pairs { links.iter().filter(|l| l.1 == whose).map(|l| ((l.0.clone(), l.2.clone()), BTreeSet::from([l.3.clone()]))).collect() };
    let to_dict: Pairs = s.wd_dict.iter().filter(|(k, _)| new_wd.get(&k.0).is_some()).map(|(k, c)| (k.clone(), c.clone())).collect();
    let fresh = |all: Pairs, names: &crate::names::Entries| -> Pairs {
        let touched: BTreeSet<String> = by_left(&all)
            .into_iter()
            .filter(|(a, b)| !untouched(b.iter().copied(), &part) || names.get(a).is_some_and(|e| e.names.iter().any(|n| !untouched([&format!("name:{n}")], &part))))
            .map(|x| x.0.clone())
            .collect();
        all.into_iter().filter(|(k, _)| !touched.contains(&k.0)).collect()
    };
    let new = [Key::new(&new_cn, &s.dict, fresh(stated("wordnet31"), &new_cn)), Key::new(&new_cn, &s.wd, fresh(stated("wikidata"), &new_cn)), Key::new(&new_wd, &s.dict, fresh(to_dict, &new_wd))];
    fs::create_dir_all(&out)?;
    println!("# Answering only when a name is shared: entries peesoML never had, scored once (without WordNet)\n\nThe matcher and its cut-off are those of Phase 1b.");
    let used = [(&cn, &new_cn_clues, &dict), (&cn, &new_cn_clues, &wikidata), (&wd, &new_wd_clues, &dict)];
    for (i, (clue, new_clue, side)) in used.into_iter().enumerate() {
        let m = Model::read(&model_path(o, PAIRS[i], MODES[0]))?;
        let kinds = kinds(&ks[i], clue, side, &part);
        let k = &new[i];
        let here: HashMap<String, Part> = k.pairs.keys().map(|x| &x.0).chain(&k.none).map(|a| (a.clone(), Part::HeldOut)).collect();
        let list = items(k, new_clue, side, &v, &here, &kinds, &[Part::HeldOut]);
        println!("\n## {}\n\n{}", PAIRS[i], compare(&list, &m));
        write(&out.join(format!("{}.tsv", slug(PAIRS[i]))), &list, &m, k)?;
    }

    println!("\n# Second look: the halves changed over\n\nA matcher trained the same way on the half that was held out, scored on what the first one learned from. No matcher was scored on those entries before, but they are not new to the project.");
    let over = changed_over(&part, o.seed);
    for (i, (clue, _, side)) in used.into_iter().enumerate() {
        let k = &ks[i];
        let kinds = kinds(k, clue, side, &over);
        let (learn, rest): (Vec<Item>, Vec<Item>) = items(k, clue, side, &v, &over, &kinds, &[Part::Train, Part::Dev, Part::HeldOut]).into_iter().partition(|i| i.part == Part::Train);
        let (dev, list): (Vec<Item>, Vec<Item>) = rest.into_iter().partition(|i| i.part == Part::Dev);
        let cases: Vec<Case> = learn.iter().map(|i| Case { rows: i.rows.clone(), right: i.found.iter().map(|f| i.right.contains(f.id.as_str())).collect() }).collect();
        let mut m = train(&cases, &[]);
        m.cutoff = cutoff(dev.iter().filter_map(|i| m.best(&i.rows).map(|(n, c)| (c, i.right.contains(i.found[n].id.as_str())))).collect(), MOST_FALSE);
        println!("\n## {}\n\n{}", PAIRS[i], compare(&list, &m));
        write(&out.join(format!("{}.changed-over.tsv", slug(PAIRS[i]))), &list, &m, k)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::N;
    use crate::names::Entry;

    #[test]
    fn the_rule_takes_away_answers_without_a_shared_name_only() {
        let e = |id: &str, name: &str, other: &str| Entry { id: id.into(), shown: id.into(), names: vec![name.into()], others: vec![other.into()], ..Entry::default() };
        let (vise, bench, clamp) = (e("1", "vise", "screw vise"), e("a", "bench vise", "vise"), e("b", "clamp", "cramp"));
        assert!(share_name(&vise, &bench) && !share_name(&vise, &clamp));
        let mut row = [0.0; N];
        row[0] = 1.0;
        let mut weights = [0.0; N];
        weights[0] = 5.0;
        let m = Model { weights, cutoff: 0.5 };
        let item = |found, right: &'static str| Item { entry: &vise, part: Part::HeldOut, class: Some(Class::OtherName), right: [right].into(), found: vec![found], rows: vec![row] };
        let text = compare(&[item(&bench, "a"), item(&clamp, "a"), item(&clamp, "b")], &m);
        assert!(text.contains("| 3 | 2 | 1 | 0 | 1 | 0 | 2 |") && text.contains("takes away 1 right and 1 wrong"), "{text}");
    }

    #[test]
    fn an_entry_joined_to_a_learned_one_is_not_fresh() {
        let part = HashMap::from([("1-n".to_string(), Part::Train), ("2-n".to_string(), Part::HeldOut)]);
        let id = |s: &str| s.to_string();
        assert!(!untouched([&id("2-n"), &id("1-n")], &part));
        assert!(untouched([&id("2-n"), &id("3-n")], &part));
        let over = changed_over(&part, 7);
        assert_eq!(over["1-n"], Part::HeldOut);
        assert_ne!(over["2-n"], Part::HeldOut);
    }
}
