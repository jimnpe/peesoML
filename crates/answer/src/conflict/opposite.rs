//! Two words listed as synonyms and as opposites: signs in the graph and in the words themselves
//! that they are opposites. Sources can't settle most of these, since the same dictionary lists
//! both, or a synonym holds in one sense only. There is no such sign for synonyms: words that are
//! opposites share as many neighbours as words that mean the same (DECISIONS.md, 2026-12-23).

use storage_mmap::Relation;

use crate::fact::Fact;

/// What negates a word when put in front of it or behind it.
const BEFORE: [&str; 6] = ["un", "in", "im", "ir", "dis", "non"];

/// How many letters two words must share at the end to count as one word with another start.
const SHARED_END: usize = 3;

fn names(facts: &[Fact], r: Relation) -> Vec<String> {
    facts.iter().filter(|f| f.relation == r).map(|f| f.to.to_lowercase()).collect()
}

/// One word is the other one negated ("should", "shouldn't"; "draw", "undraw").
fn negated(x: &str, y: &str) -> bool {
    let of = |a: &str, b: &str| {
        let b = b.replace('’', "'");
        b.strip_suffix("n't") == Some(a) || BEFORE.iter().any(|p| b.strip_prefix(p).is_some_and(|rest| rest.trim_start_matches('-') == a))
    };
    of(x, y) || of(y, x)
}

/// The same phrase but for one word, and those two words are opposites ("factor in", "factor out").
fn one_word_swapped(x: &str, y: &str, opposites: &dyn Fn(&str, &str) -> bool) -> bool {
    let (a, b): (Vec<&str>, Vec<&str>) = (x.split(' ').collect(), y.split(' ').collect());
    let mut differ = a.iter().zip(&b).filter(|(p, q)| p != q);
    a.len() > 1 && a.len() == b.len() && matches!((differ.next(), differ.next()), (Some((p, q)), None) if opposites(p, q))
}

/// The same word but for how it starts, and those two starts are opposites ("infielder",
/// "outfielder"; "subset", "superset").
fn start_swapped(x: &str, y: &str, opposites: &dyn Fn(&str, &str) -> bool) -> bool {
    let shared: Vec<usize> = x.chars().rev().zip(y.chars().rev()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).collect();
    // The two starts may end in the same letters themselves, so every place to cut is tried.
    (SHARED_END..=shared.len()).any(|n| {
        let end: usize = shared[..n].iter().sum();
        let (p, q) = (&x[..x.len() - end], &y[..y.len() - end]);
        p.len() > 1 && q.len() > 1 && (opposites(p, q) || opposites(&format!("{p}-"), &format!("{q}-")))
    })
}

/// Words that mean the same as one are opposites of the other, more often than they are the same
/// to both.
fn neighbours_disagree(x: &str, of_x: &[Fact], y: &str, of_y: &[Fact]) -> bool {
    let both = |a: Vec<String>, b: Vec<String>| a.iter().filter(|w| *w != x && *w != y && b.contains(w)).count();
    let (syn, ant) = (Relation::Synonym, Relation::Antonym);
    let same = both(names(of_x, syn), names(of_y, syn)) + both(names(of_x, ant), names(of_y, ant));
    both(names(of_x, syn), names(of_y, ant)) + both(names(of_x, ant), names(of_y, syn)) > same
}

/// Whether `x` and `y`, with all that is known of each, are opposites whatever else is listed.
/// `curated`: a curated source has them as synonyms, which outweighs a prefix ("ravel", "unravel").
pub fn clearly(x: &str, of_x: &[Fact], y: &str, of_y: &[Fact], curated: bool, opposites: &dyn Fn(&str, &str) -> bool) -> bool {
    one_word_swapped(x, y, opposites) || start_swapped(x, y, opposites) || neighbours_disagree(x, of_x, y, of_y) || (!curated && negated(x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(r: Relation, to: &[&str]) -> Vec<Fact> {
        let fact = |t: &&str| Fact { from: String::new(), relation: r, to: t.to_string(), incoming: false, weight: 1.0, sources: 1, credits: Vec::new(), text: None, matched: 1.0, sense: 0, ids: (0, 0), role: Default::default() };
        to.iter().map(fact).collect()
    }

    #[test]
    fn signs_of_opposites() {
        let opp = |a: &str, b: &str| (a, b) == ("blim", "blom");
        let clear = |x, y, curated| clearly(x, &[], y, &[], curated, &opp);
        assert!(clear("blimzorb", "blomzorb", true) && !clear("blimzo", "blomzo", true) && !clear("glorpzorb", "blomzorb", true));
        assert!(clear("zorb", "unzorb", false) && clear("zorbn't", "zorb", false));
        assert!(!clear("zorb", "unzorb", true) && !clear("zorb", "glorp", false));
        assert!(clear("zorb blim", "zorb blom", true) && !clear("zorb blim", "glorp blom", true));
        let (syn, ant) = (facts(Relation::Synonym, &["wug"]), facts(Relation::Antonym, &["wug"]));
        assert!(clearly("a", &syn, "b", &ant, true, &opp) && !clearly("a", &syn, "b", &syn, true, &opp));
    }
}
