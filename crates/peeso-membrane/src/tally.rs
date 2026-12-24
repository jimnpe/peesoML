//! Counting right, wrong and silent, beside the names-only baselines, and the gate.

use std::collections::BTreeMap;
use std::fs;

use crate::links::{Class, Key, by_name, practice};
use crate::match_cmd::{Item, MOST_FALSE, Outcome};
use crate::matcher::{Model, range};

pub type Counts = BTreeMap<Option<Class>, [usize; 3]>;

pub fn count(items: &[Item], answer: impl Fn(&Item) -> Outcome) -> Counts {
    let mut out = Counts::new();
    for i in items {
        out.entry(i.class).or_default()[answer(i) as usize] += 1;
    }
    out
}

fn sum(c: &Counts, of: impl Fn(Option<Class>) -> bool) -> [usize; 3] {
    c.iter().filter(|x| of(*x.0)).fold([0; 3], |a, x| [a[0] + x.1[0], a[1] + x.1[1], a[2] + x.1[2]])
}

pub fn hard(c: Option<Class>) -> bool {
    c.is_some_and(|c| c != Class::Easy)
}

/// Wrong answers of all answers, as "2.1% (12 of 570; 1.2% to 3.7%)".
fn share(k: usize, n: usize) -> String {
    let (low, high) = range(k, n);
    if n == 0 { "no answers".into() } else { format!("{:.1}% ({k} of {n}; {:.1}% to {:.1}%)", 100.0 * k as f64 / n as f64, 100.0 * low, 100.0 * high) }
}

/// A table per class, and whether the gate holds. The first two methods are the baselines, the
/// third is the matcher.
pub fn table(methods: &[(&str, Counts)]) -> (String, bool) {
    let mut t = String::from("| Entries | Number |");
    t += &methods.iter().map(|m| format!(" {}: right | wrong | silent |", m.0)).collect::<String>();
    t += &format!("\n|---|---|{}\n", "---|".repeat(3 * methods.len()));
    let rows: Vec<(String, Vec<Option<Class>>)> = Class::ALL.iter().map(|c| (c.name().to_string(), vec![Some(*c)])).chain([("all hard ones".into(), Class::ALL[1..].iter().map(|c| Some(*c)).collect()), ("none of these is right".into(), vec![None])]).collect();
    for (name, of) in rows {
        let cells: Vec<[usize; 3]> = methods.iter().map(|m| sum(&m.1, |c| of.contains(&c))).collect();
        let n: usize = cells[0].iter().sum();
        t += &format!("| {name} | {n} |{}\n", cells.iter().map(|c| format!(" {} | {} | {} |", c[0], c[1], c[2])).collect::<String>());
    }
    t += "\nFalse among the answers given, with the 95% range:\n\n";
    for (name, c) in methods {
        let (all, inside) = (sum(c, |_| true), sum(c, |c| c.is_some()));
        t += &format!("- {name}: {}; without the \"none of these\" entries {}\n", share(all[1], all[0] + all[1]), share(inside[1], inside[0] + inside[1]));
    }
    let all = sum(&methods[2].1, |_| true);
    let few_false = all[0] + all[1] > 0 && all[1] as f64 <= MOST_FALSE * (all[0] + all[1]) as f64;
    let on_hard = |c: &Counts| sum(c, hard);
    let rate = |x: [usize; 3]| if x[0] + x[1] == 0 { 0.0 } else { x[1] as f64 / (x[0] + x[1]) as f64 };
    let mine = on_hard(&methods[2].1);
    let beats: Vec<bool> = methods[..2].iter().map(|m| { let b = on_hard(&m.1); mine[0] > b[0] && rate(mine) <= rate(b) }).collect();
    t += &format!("\nGate for {}: at most 5% false: {}. Hard ones, more right at the same or a lower share of wrong: against \"{}\" {}, against \"{}\" {}.\n", methods[2].0, yes(few_false), methods[0].0, yes(beats[0]), methods[1].0, yes(beats[1]));
    (t, few_false && beats.iter().all(|b| *b))
}

/// On the hard ones: the most right answers the matcher gives at any cut-off while its share of
/// wrong ones stays at or under each baseline's. Only to see how far it could go; nothing is
/// chosen from it.
pub fn at_their_rate(list: &[Item], m: &Model, baselines: &[(&str, Counts)]) -> String {
    let mut given: Vec<(f32, bool)> = list.iter().filter(|i| hard(i.class)).filter_map(|i| m.best(&i.rows).map(|(n, c)| (c, i.right.contains(i.found[n].id.as_str())))).collect();
    given.sort_by(|a, b| b.0.total_cmp(&a.0));
    baselines
        .iter()
        .map(|(name, c)| {
            let [right, wrong, _] = sum(c, hard);
            let (mut bad, mut most) = (0, 0);
            for (i, g) in given.iter().enumerate() {
                bad += usize::from(!g.1);
                if bad * (right + wrong) <= wrong * (i + 1) {
                    most = most.max(i + 1 - bad);
                }
            }
            format!("At any cut-off with no larger a share of wrong ones than \"{name}\", the matcher finds up to {most} of the hard ones; \"{name}\" finds {right}.\n")
        })
        .collect()
}

/// The most memory this process has used, in MB (Linux; 0 elsewhere).
pub fn memory() -> u64 {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    status.lines().find_map(|l| l.strip_prefix("VmHWM:")).and_then(|l| l.trim().split(' ').next()?.parse::<u64>().ok()).unwrap_or(0) / 1024
}

/// Both baselines on the first split's practice half, each left entry counted once.
pub fn recount(k: &Key, seed: u64) -> String {
    let mut all: BTreeMap<Class, [[usize; 3]; 2]> = BTreeMap::new();
    for (id, (class, right)) in k.entries().into_iter().filter(|e| practice(seed, e.0)) {
        let entry = k.left.get(id).expect("kept");
        for (n, best) in [false, true].into_iter().enumerate() {
            let i = match by_name(entry, k.right, best) {
                Some(e) if right.contains(e.id.as_str()) => 0,
                Some(_) => 1,
                None => 2,
            };
            all.entry(class).or_default()[n][i] += 1;
        }
    }
    all.iter().map(|(c, [a, b])| format!("| {} | {} | {} | {} | {} | {} | {} | {} |\n", c.name(), a.iter().sum::<usize>(), a[0], a[1], a[2], b[0], b[1], b[2])).collect()
}

fn yes(x: bool) -> &'static str {
    if x { "yes" } else { "NO" }
}

pub fn named(i: &Item, k: &Key, best: bool) -> Outcome {
    i.outcome(by_name(i.entry, k.right, best).map(|e| e.id.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gate_wants_few_false_and_more_hard_ones_than_both_rules() {
        let c = |easy: [usize; 3], shared: [usize; 3], none: [usize; 3]| Counts::from([(Some(Class::Easy), easy), (Some(Class::Shared), shared), (None, none)]);
        let (only, best) = (c([50, 0, 0], [10, 2, 88], [0, 1, 9]), c([50, 0, 0], [40, 60, 0], [0, 3, 7]));
        let gate = |m: Counts| table(&[("only", only.clone()), ("best", best.clone()), ("matcher", m)]);
        let (text, passed) = gate(c([50, 0, 0], [60, 3, 37], [0, 1, 9]));
        assert!(passed && text.contains("| all hard ones | 100 | 10 | 2 | 88 | 40 | 60 | 0 | 60 | 3 | 37 |"), "{text}");
        assert!(!gate(c([50, 0, 0], [60, 3, 37], [0, 7, 3])).1, "answers where none is right count as false");
        assert!(!gate(c([50, 0, 0], [30, 0, 70], [0, 0, 10])).1, "fewer than the best known rule finds");
    }
}
