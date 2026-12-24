//! `peeso-membrane own-links`: which of peesoML's own sources already link to each other, how
//! hard the pairs are, and how far names alone get.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::keys_fetch::{MERGED_DIR, WORDNET_IDS};
use crate::links::{Class, Key, Pairs, practice};
use crate::names::Entries;
use crate::own;
use crate::solar_wikidata::read_rows;
use wikidata::sparql::rows;

pub struct Paths {
    pub conceptnet_links: PathBuf,
    pub conceptnet_names: PathBuf,
    pub dictionary_xml: PathBuf,
    pub dictionary: PathBuf,
    pub wikidata_cache: PathBuf,
    pub almanac: PathBuf,
    pub pack: PathBuf,
    pub drives: PathBuf,
    /// Where the pairs go, one file per answer key.
    pub out: PathBuf,
}

fn pairs(list: impl IntoIterator<Item = (String, String, String)>) -> Pairs {
    let mut out = Pairs::new();
    for (a, b, credit) in list {
        out.entry((a, b)).or_default().insert(credit);
    }
    out
}

/// Things two keys both speak about, and on how many they agree on at least one partner.
fn agree(a: &Pairs, b: &Pairs) -> (usize, usize) {
    let by_left = |p: &Pairs| {
        let mut m: HashMap<String, BTreeSet<String>> = HashMap::new();
        for (l, r) in p.keys() {
            m.entry(l.clone()).or_default().insert(r.clone());
        }
        m
    };
    let (a, b) = (by_left(a), by_left(b));
    let both: Vec<bool> = a.iter().filter_map(|(l, x)| b.get(l).map(|y| !x.is_disjoint(y))).collect();
    (both.len(), both.iter().filter(|x| **x).count())
}

fn table(name: &str, k: &Key, seed: u64, out: &Path) -> io::Result<()> {
    let (l, r) = k.several();
    println!("\n## {name}\n\n{} pairs with both ends in peesoML; {} more with an end it doesn't have. {l} things on the left have several partners, {r} on the right.\n", k.pairs.len(), k.outside);
    println!("| Pairs | All | Practice half | Only namesake: right | wrong | silent | Best known namesake: right | wrong | none, or another right one |\n|---|---|---|---|---|---|---|---|---|");
    let score = k.score(seed);
    for c in Class::ALL {
        let s = score.get(&c).copied().unwrap_or_default();
        let [a, b, d] = s.strict;
        let [e, f, g] = s.best;
        println!("| {} | {} | {} | {a} | {b} | {d} | {e} | {f} | {g} |", c.name(), s.pairs, s.practice);
    }
    let mut text = String::from("#half\tclass\tleft\tright\tleft shown\tright shown\tcredit\n");
    for (a, b, class, credit) in k.classes() {
        let half = if practice(seed, &a.id) { "practice" } else { "held-out" };
        let credit: Vec<&str> = credit.iter().map(String::as_str).collect();
        text += &format!("{half}\t{}\t{}\t{}\t{}\t{}\t{}\n", class.name(), a.id, b.id, a.shown, b.shown, credit.join("; "));
    }
    fs::write(out.join(format!("{}.pairs.tsv", name.to_lowercase().replace([' ', ','], "-"))), text)
}

/// How many of `of`'s things go by a name in `other`: one candidate, several.
fn names_in(of: &Entries, other: &Entries) -> (usize, usize) {
    let mut n = (0, 0);
    for e in &of.list {
        let ids: BTreeSet<&str> = e.names.iter().flat_map(|x| other.called(x, true)).map(|x| x.id.as_str()).collect();
        match ids.len() {
            0 => {}
            1 => n.0 += 1,
            _ => n.1 += 1,
        }
    }
    n
}

/// All sources, and what each states about another: pairs of IDs with their credits.
pub struct Sources {
    pub cn: Entries,
    pub dict: Entries,
    pub wd: Entries,
    pub pack: Entries,
    pub drives: Entries,
    pub cn_dict: Pairs,
    pub cn_wd: Pairs,
    pub wd_dict: Pairs,
    /// Wikidata's two WordNet properties apart, to see whether they agree.
    pub from_wd: BTreeMap<&'static str, Pairs>,
    pub notes: Vec<String>,
}

pub fn load(p: &Paths) -> io::Result<Sources> {
    let (cn, cn_out, cn_left) = own::conceptnet(&p.conceptnet_links, &p.conceptnet_names, true)?;
    let (dict, by_ili, dict_left) = own::dictionary(&p.dictionary_xml, &p.dictionary)?;
    let wd = own::wikidata(&p.wikidata_cache, &p.almanac)?;
    let (pack, drives) = (own::pack(&p.pack)?, own::drives(&p.drives)?);
    let mut notes = vec![
        format!("ConceptNet: {} entries with a link out ({cn_left} links left out, their word isn't in peesoML's image)", cn.list.len()),
        format!("Dictionary: {} meanings ({dict_left} left out, not in peesoML's file)", dict.list.len()),
        format!("Wikidata: {} items", wd.list.len()),
        format!("IT pack: {} things", pack.list.len()),
        format!("Drive facts: {} things", drives.list.len()),
    ];
    let to = |whose: &'static str| pairs(cn_out.iter().filter(move |o| o.1 == whose).map(|(a, _, b, c)| (a.clone(), b.clone(), c.clone())));
    let mut from_wd: BTreeMap<&str, Pairs> = BTreeMap::new();
    for (prop, _, whose) in WORDNET_IDS {
        let text = fs::read_to_string(p.wikidata_cache.join(format!("keys/{prop}.tsv")))?;
        let all = rows(&text);
        // An interlingual ID of a meaning the dictionary doesn't have says nothing here.
        let list = all.iter().filter(|r| r.len() == 3).filter_map(|r| {
            let id = if whose == "ili" { by_ili.get(&r[2])?.clone() } else { r[2].replace("-s", "-a") };
            Some((r[0].clone(), id, format!("{} {prop} statement {}", r[0], r[1])))
        });
        let list = pairs(list);
        notes.push(format!("Wikidata {prop}: {} statements, {} of them with a meaning of the dictionary", all.len(), list.keys().filter(|k| dict.get(&k.1).is_some()).count()));
        from_wd.insert(prop, list);
    }
    let mut wd_dict = from_wd["P8814"].clone();
    for (k, c) in &from_wd["P5063"] {
        wd_dict.entry(k.clone()).or_default().extend(c.iter().cloned());
    }
    // ConceptNet's links are older than some merges on Wikidata: they follow the item.
    let merged: HashMap<String, String> = read_rows(&p.wikidata_cache, MERGED_DIR).unwrap_or_default().into_iter().filter(|r| r.len() == 2).map(|r| (r[0].clone(), r[1].clone())).collect();
    let (cn_dict, stated) = (to("wordnet31"), to("wikidata"));
    let moved = stated.keys().filter(|k| merged.contains_key(&k.1)).count();
    notes.push(format!("ConceptNet to Wikidata: {moved} links name an item since merged into another, and follow it"));
    let cn_wd = pairs(stated.into_iter().flat_map(|((a, b), credits)| {
        let (id, note) = merged.get(&b).map_or((b.clone(), String::new()), |new| (new.clone(), format!(" ({b}, since merged into {new})")));
        credits.into_iter().map(move |c| (a.clone(), id.clone(), c + &note)).collect::<Vec<_>>()
    }));
    Ok(Sources { cn, dict, wd, pack, drives, cn_dict, cn_wd, wd_dict, from_wd, notes })
}

pub fn run(p: &Paths, seed: u64) -> io::Result<()> {
    fs::create_dir_all(&p.out)?;
    let s = load(p)?;
    println!("# Links between peesoML's own sources (seed {seed})\n\n- {}", s.notes.join("\n- "));
    let Sources { cn, dict, wd, pack, drives, from_wd, .. } = &s;
    let cn_dict = Key::new(cn, dict, s.cn_dict.clone());
    let cn_wd = Key::new(cn, wd, s.cn_wd.clone());
    let wd_dict = Key::new(wd, dict, s.wd_dict.clone());

    table("ConceptNet to dictionary", &cn_dict, seed, &p.out)?;
    table("ConceptNet to Wikidata", &cn_wd, seed, &p.out)?;
    table("Wikidata to dictionary", &wd_dict, seed, &p.out)?;

    println!("\n## Do the keys agree?\n");
    let (both, same) = agree(&from_wd["P8814"], &from_wd["P5063"]);
    println!("- Wikidata's two WordNet properties (P8814, P5063): {both} items have both, {same} agree.");
    // ConceptNet → dictionary → Wikidata, by word, against ConceptNet's own link to Wikidata.
    let mut items_of: HashMap<&str, Vec<&str>> = HashMap::new();
    for (q, d) in wd_dict.pairs.keys() {
        items_of.entry(d).or_default().push(q);
    }
    let word = |uri: &str| uri.split('/').nth(3).unwrap_or("").to_string();
    let round = pairs(cn_dict.pairs.keys().flat_map(|(c, d)| items_of.get(d.as_str()).into_iter().flatten().map(|q| (word(c), q.to_string(), String::new()))));
    let direct = pairs(cn_wd.pairs.keys().map(|(c, q)| (word(c), q.clone(), String::new())));
    let (both, same) = agree(&direct, &round);
    println!("- ConceptNet to Wikidata directly, against the way round through the dictionary: {both} words have both, {same} agree on an item.");

    println!("\n## The IT pack and the drive facts state no links\n\nThings of theirs whose name another source has (one candidate, several):\n\n| | Things | ConceptNet | Dictionary | Wikidata |\n|---|---|---|---|---|");
    let words = own::words(&p.conceptnet_names)?;
    for (name, e) in [("IT pack", pack), ("Drive facts", drives)] {
        let (d, w) = (names_in(e, dict), names_in(e, wd));
        let c = names_in(e, &words);
        println!("| {name} | {} | {} | {}, {} | {}, {} |", e.list.len(), c.0 + c.1, d.0, d.1, w.0, w.1);
    }
    let (d, w) = (names_in(pack, drives), drives.list.len());
    println!("\nThe IT pack and the drive facts share {} name(s) ({w} things in the drive facts).", d.0 + d.1);
    Ok(())
}
