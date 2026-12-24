//! The candidates for an entry, and how each compares with it: the matcher's only input.

use std::collections::{BTreeSet, HashMap};

use crate::clues::{Bag, Clue, Clues, Vocab, stem, stop, union};
use crate::names::{Entries, Entry};

/// What the matcher weighs. Each belongs to a group, and an explanation adds up its group.
pub const FEATURES: [(&str, &str); 29] = [
    ("any answer at all", "bias"),
    ("same name", "name"),
    ("spelled alike", "name"),
    ("same words, written differently", "name"),
    ("the only namesake", "name"),
    ("both written with a capital, or neither", "name"),
    ("a proper name", "name"),
    ("its name is another name here", "alias"),
    ("this name is another name of it", "alias"),
    ("several names in common", "alias"),
    ("definition fits", "definition"),
    ("definition fits better than the others'", "definition"),
    ("share of the definition explained", "definition"),
    ("same neighbours", "neighbours"),
    ("more of the same neighbours than the others", "neighbours"),
    ("share of the neighbours in common", "neighbours"),
    ("same kind", "kind"),
    ("more the same kind than the others", "kind"),
    ("kinds that usually go together", "kind"),
    ("nothing known on whether the kinds go together", "kind"),
    ("the sense it names fits", "kind"),
    ("the sense it names doesn't fit", "kind"),
    ("same part of speech", "kind"),
    ("same category", "kind"),
    ("well known", "how well known"),
    ("the best known of them", "how well known"),
    ("the best known, though the entry names a sense", "how well known"),
    ("known less than the best known", "how well known"),
    ("number of candidates", "how well known"),
];
pub const N: usize = FEATURES.len();
pub const GROUPS: [&str; 7] = ["name", "alias", "definition", "neighbours", "kind", "how well known", "bias"];

pub type Row = [f32; N];

/// A name without small words, plurals, spaces or word order: "church of the brethren" and
/// "brethren church" are the same.
fn loose(name: &str) -> String {
    let mut w: Vec<String> = name.split(' ').filter(|w| !stop(w)).map(stem).collect();
    w.sort();
    w.concat()
}

/// One source's entries with their clues, ready to be looked up.
pub struct Side<'a> {
    pub list: &'a Entries,
    pub clues: Clues,
    by_loose: HashMap<String, Vec<usize>>,
}

/// Which kinds go together across two sources ("human" with "person"), counted on the training
/// pairs only.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kinds {
    both: HashMap<(u32, String), f32>,
    left: HashMap<u32, f32>,
    right: HashMap<String, f32>,
    all: f32,
}

impl Kinds {
    pub fn learn(&mut self, a: &Bag, main: &str) {
        self.all += 1.0;
        *self.right.entry(main.into()).or_default() += 1.0;
        for w in a {
            *self.left.entry(*w).or_default() += 1.0;
            *self.both.entry((*w, main.into())).or_default() += 1.0;
        }
    }

    /// Above 0 when the kinds are found together more than by chance, below when less. `None`
    /// when the kind words were never seen. `own`: this pair was itself counted.
    fn fit(&self, a: &Bag, main: &str, own: bool) -> Option<f32> {
        const DOUBT: f32 = 3.0;
        let less = if own { 1.0 } else { 0.0 };
        let base = (self.right.get(main).copied().unwrap_or(0.0) - less + 1.0) / (self.all + 50.0);
        let list: Vec<f32> = a
            .iter()
            .filter_map(|w| {
                let n = self.left.get(w)? - less;
                let both = self.both.get(&(*w, main.to_string())).copied().unwrap_or(0.0) - less;
                (n > 0.0).then(|| ((both.max(0.0) + DOUBT * base) / (n + DOUBT) / base).ln())
            })
            .collect();
        (!list.is_empty()).then(|| list.iter().sum::<f32>() / list.len() as f32)
    }

    /// Sorted lines, so the same training gives the same file.
    pub fn lines(&self, v: &Vocab) -> Vec<String> {
        let words = v.words();
        let mut out: Vec<String> = self.both.iter().map(|((w, m), n)| format!("{}\t{m}\t{n}", words[w])).collect();
        out.sort();
        out
    }
}

const MOST: usize = 40;

impl<'a> Side<'a> {
    pub fn new(list: &'a Entries, clues: Clues) -> Self {
        let mut by_loose: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, e) in list.list.iter().enumerate() {
            for k in e.names.iter().chain(&e.others).map(|n| loose(n)).collect::<BTreeSet<_>>() {
                if k.len() > 1 {
                    by_loose.entry(k).or_default().push(i);
                }
            }
        }
        Self { list, clues, by_loose }
    }

    /// Everything here that goes by one of the entry's names or other names, exactly or loosely.
    /// Those with its own name come first, then the better known.
    pub fn candidates(&self, a: &Entry, clue: &Clue) -> Vec<&'a Entry> {
        let mut found: Vec<(u8, &Entry)> = Vec::new();
        for n in &a.names {
            found.extend(self.list.called(n, false).map(|e| (0, e)));
            found.extend(self.list.called(n, true).map(|e| (1, e)));
            found.extend(self.by_loose.get(&loose(n)).into_iter().flatten().map(|&i| (2, &self.list.list[i])));
        }
        for n in &clue.aliases {
            found.extend(self.list.called(n, false).map(|e| (3, e)));
        }
        found.sort_by(|x, y| x.1.id.cmp(&y.1.id).then(x.0.cmp(&y.0)));
        found.dedup_by(|x, y| x.1.id == y.1.id);
        found.sort_by(|x, y| x.0.cmp(&y.0).then(y.1.known.cmp(&x.1.known)).then_with(|| x.1.id.cmp(&y.1.id)));
        found.truncate(MOST);
        found.into_iter().map(|f| f.1).collect()
    }
}

/// Shared words by weight: how alike two sets are, and how much of the second the first covers.
fn alike(a: &Bag, b: &Bag, v: &Vocab) -> (f32, f32) {
    let square = |x: &Bag| x.iter().map(|w| v.weight(*w).powi(2)).sum::<f32>();
    let both: f32 = a.iter().filter(|w| b.binary_search(w).is_ok()).map(|w| v.weight(*w).powi(2)).sum();
    if both == 0.0 { (0.0, 0.0) } else { (both / (square(a) * square(b)).sqrt(), both / square(b)) }
}

fn trigrams(s: &str) -> BTreeSet<Vec<char>> {
    let c: Vec<char> = format!("  {s} ").chars().collect();
    c.windows(3).map(<[char]>::to_vec).collect()
}

fn spelled(a: &str, b: &str) -> f32 {
    let (x, y) = (trigrams(a), trigrams(b));
    2.0 * x.intersection(&y).count() as f32 / (x.len() + y.len()) as f32
}

/// One row per candidate. `of` is the entry's own side, to see whether it is the only namesake.
/// `learned_from` holds the right partners when the entry itself was used to learn `kinds`: its
/// own part is then taken out, so it doesn't see its own answer.
pub fn rows(a: &Entry, ca: &Clue, found: &[&Entry], side: &Side, v: &Vocab, kinds: &Kinds, learned_from: &BTreeSet<&str>) -> Vec<Row> {
    let own_right = learned_from;
    let context = union(&[&ca.near, &ca.kind, &ca.definition]);
    let known = |e: &Entry| (1.0 + e.known as f32).ln() / 5.0;
    let top = found.iter().map(|e| known(e)).fold(0.0, f32::max);
    let namesakes = found.iter().filter(|e| a.names.iter().any(|n| e.names.contains(n))).count();
    let mut out: Vec<Row> = found
        .iter()
        .map(|b| {
            let cb = &side.clues[&b.id];
            let yes = |x: bool| f32::from(u8::from(x));
            let same = a.names.iter().any(|n| b.names.contains(n));
            let closest = a.names.iter().flat_map(|x| b.names.iter().map(|y| spelled(x, y))).fold(0.0, f32::max);
            let is_loose = !same && a.names.iter().any(|x| b.names.iter().chain(&b.others).any(|y| loose(x) == loose(y)));
            let mine: BTreeSet<&String> = a.names.iter().chain(&ca.aliases).collect();
            let theirs: BTreeSet<&String> = b.names.iter().chain(&b.others).collect();
            let shared = mine.intersection(&theirs).count() as f32;
            let (fits, explained) = alike(&context, &cb.definition, v);
            let (near, near_share) = alike(&union(&[&ca.near, &ca.kind]), &union(&[&cb.near, &cb.kind]), v);
            let kind = alike(&ca.kind, &cb.kind, v).0.max(alike(&ca.kind, &cb.definition, v).0);
            let sense = alike(&ca.sense, &union(&[&cb.kind, &cb.near, &cb.definition]), v).0;
            let usual = kinds.fit(&ca.kind, &cb.main, own_right.contains(b.id.as_str()));
            let pair = |x: Option<bool>| if x.is_some_and(|x| x) { 1.0 } else { 0.0 };
            let agree = |x: Option<bool>| x.map_or(0.0, |x| if x { 1.0 } else { -1.0 });
            [
                1.0,
                yes(same),
                closest,
                yes(is_loose),
                yes(same && namesakes == 1),
                agree(ca.proper.zip(cb.proper).map(|(x, y)| x == y)),
                pair(cb.proper),
                yes(a.names.iter().any(|n| b.others.contains(n))),
                yes(b.names.iter().any(|n| ca.aliases.contains(n))),
                (shared - 1.0).max(0.0).ln_1p(),
                fits,
                0.0,
                explained,
                near,
                0.0,
                near_share,
                kind,
                0.0,
                usual.unwrap_or(0.0),
                yes(usual.is_none()),
                yes(!ca.sense.is_empty() && sense > 0.0),
                yes(!ca.sense.is_empty() && sense == 0.0),
                agree(ca.speech.zip(cb.speech).map(|(x, y)| x == y)),
                agree(ca.category.as_ref().zip(cb.category.as_ref()).map(|(x, y)| x == y)),
                known(b),
                yes(known(b) == top),
                yes(!ca.sense.is_empty() && known(b) == top),
                top - known(b),
                (found.len() as f32).ln(),
            ]
        })
        .collect();
    // How each compares with the best of the others.
    for (of, against) in [(10, 11), (13, 14), (16, 17)] {
        let all: Vec<f32> = out.iter().map(|r| r[of]).collect();
        for (i, r) in out.iter_mut().enumerate() {
            let rest = all.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, x)| *x).fold(0.0, f32::max);
            r[against] = r[of] - rest;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_words_plurals_and_order_do_not_matter_loosely() {
        assert_eq!(loose("church of the brethren"), loose("brethren church"));
        assert_eq!(loose("network cards"), loose("network card"));
        assert_ne!(loose("router"), loose("route"));
        assert_eq!(spelled("router", "router"), 1.0);
        assert!(spelled("seismometer", "seismograph") > 0.4);
        assert!(FEATURES.iter().all(|f| GROUPS.contains(&f.1)));
    }
}
