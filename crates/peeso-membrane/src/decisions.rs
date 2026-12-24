//! Every decision of the matcher written down, so it can be read later: what it chose, how sure
//! it was, how much each kind of clue pushed, and why a wrong one went wrong.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io;
use std::path::Path;

use crate::features::GROUPS;
use crate::links::Key;
use crate::match_cmd::{Item, Outcome};
use crate::matcher::Model;

pub const HEAD: &str = "#outcome\tclass\tcause\tleft\tchosen\tconfidence\tstated\tleft shown\tchosen shown\tstated shown";

/// What went wrong, by rule.
pub fn cause(i: &Item, chosen: usize) -> &'static str {
    if i.class.is_none() {
        return "peesoML doesn't have the right one";
    }
    if !i.found.iter().any(|f| i.right.contains(f.id.as_str())) {
        return "the right one goes by a name the search didn't find";
    }
    let same = |n: usize| i.entry.names.iter().any(|x| i.found[n].names.contains(x));
    let right_same = (0..i.found.len()).any(|n| i.right.contains(i.found[n].id.as_str()) && same(n));
    match (same(chosen), right_same) {
        (true, true) => "another meaning of the same name",
        (true, false) => "a namesake instead of the one with another name",
        (false, true) => "one with another name instead of the namesake",
        (false, false) => "the wrong one of several with other names",
    }
}

pub fn write(path: &Path, list: &[Item], m: &Model, k: &Key) -> io::Result<()> {
    let mut t = format!("{HEAD}\t{}\tother candidates\n", GROUPS.join("\t"));
    for i in list {
        let best = m.best(&i.rows);
        let given = best.filter(|b| b.1 >= m.cutoff);
        let outcome = i.outcome(given.map(|g| i.found[g.0].id.as_str()));
        let stated: BTreeSet<&str> = i.right.iter().copied().collect();
        let shown: Vec<&str> = stated.iter().filter_map(|b| k.right.get(b)).map(|b| b.shown.as_str()).collect();
        let (id, name, sure, why) = best.map_or(("", "", 0.0, [0.0; GROUPS.len()]), |(n, c)| (i.found[n].id.as_str(), i.found[n].shown.as_str(), c, m.why(&i.rows[n])));
        let why_wrong = if outcome == Outcome::Wrong { cause(i, best.expect("answered").0) } else { "" };
        // For a blind check later: a person sees these beside the matcher's and the key's.
        let others: Vec<String> = i.found.iter().filter(|f| f.id != id && !i.right.contains(f.id.as_str())).take(3).map(|f| format!("{}|{}", f.id, f.shown)).collect();
        t += &format!("{outcome:?}\t{}\t{why_wrong}\t{}\t{id}\t{sure:.3}\t{}\t{}\t{name}\t{}\t{}\t{}\n", i.class.map_or("none of these", |c| c.name()), i.entry.id, stated.into_iter().collect::<Vec<_>>().join(" "), i.entry.shown, shown.join(" / "), why.map(|x| format!("{x:.2}")).join("\t"), others.join(" // "));
    }
    fs::write(path, t)
}

/// Wrong answers counted by cause.
pub fn causes(list: &[Item], m: &Model) -> String {
    let mut n: BTreeMap<&str, usize> = BTreeMap::new();
    for i in list {
        if let Some((chosen, _)) = m.answer(&i.rows)
            && i.outcome(Some(&i.found[chosen].id)) == Outcome::Wrong
        {
            *n.entry(cause(i, chosen)).or_default() += 1;
        }
    }
    let mut rows: Vec<_> = n.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    rows.iter().fold(String::from("| Why wrong | Number |\n|---|---|\n"), |t, r| t + &format!("| {} | {} |\n", r.0, r.1))
}

/// Four-digit years in a text.
fn years(text: &str) -> BTreeSet<&str> {
    text.split(|c: char| !c.is_ascii_digit()).filter(|w| w.len() == 4 && ("1000".."2100").contains(w)).collect()
}

/// Matches where both sources name years and share none: both are written down with their
/// credits, and neither is picked. `facts`: an item's facts as (text, credit).
pub fn conflicts(path: &Path, list: &[Item], m: &Model, facts: &HashMap<String, Vec<(String, String)>>) -> io::Result<usize> {
    let mut t = String::from("#left\tright\tone source says\tits credit\tthe other says\tits credit\n");
    let mut n = 0;
    for i in list {
        let Some((chosen, _)) = m.answer(&i.rows) else { continue };
        let (b, mine) = (i.found[chosen], facts.get(&i.entry.id).map(Vec::as_slice).unwrap_or_default());
        let theirs = years(&b.shown);
        let dated: Vec<&(String, String)> = mine.iter().filter(|f| !years(&f.0).is_empty()).collect();
        if theirs.is_empty() || dated.is_empty() || dated.iter().any(|f| !years(&f.0).is_disjoint(&theirs)) {
            continue;
        }
        n += 1;
        for (text, credit) in dated {
            t += &format!("{}\t{}\t{text}\tWikidata {credit}\t{}\tOpen English WordNet {}\n", i.entry.shown, b.id, b.shown, b.id);
        }
    }
    fs::write(path, t)?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::N;
    use crate::links::Class;
    use crate::names::Entry;
    use crate::split::Part;

    #[test]
    fn a_wrong_answer_has_its_cause_and_a_conflict_shows_both_sides() {
        let e = |id: &str, shown: &str, name: &str| Entry { id: id.into(), shown: shown.into(), names: vec![name.into()], ..Entry::default() };
        let (council, war, other) = (e("Q1", "Council", "council"), e("1-n", "council: held in 1311", "council"), e("2-n", "council: a town body", "council"));
        let mut row = [0.0; N];
        row[0] = 1.0;
        let mut weights = [0.0; N];
        weights[0] = 5.0;
        let m = Model { weights, cutoff: 0.5 };
        let mut i = Item { entry: &council, part: Part::Dev, class: Some(Class::Shared), right: ["2-n"].into(), found: vec![&war, &other], rows: vec![row, [0.0; N]] };
        assert_eq!(cause(&i, 0), "another meaning of the same name");
        assert!(causes(std::slice::from_ref(&i), &m).contains("| another meaning of the same name | 1 |"));
        let facts = HashMap::from([("Q1".to_string(), vec![("founded in 1545".to_string(), "P571 statement x".to_string())])]);
        let file = std::env::temp_dir().join(format!("conflicts-{}", std::process::id()));
        assert_eq!(conflicts(&file, std::slice::from_ref(&i), &m, &facts).unwrap(), 1);
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.contains("founded in 1545\tWikidata P571 statement x\tcouncil: held in 1311"), "{text}");
        fs::remove_file(file).unwrap();
        i.class = None;
        assert_eq!(cause(&i, 0), "peesoML doesn't have the right one");
        assert_eq!(years("born 106 BC, 1311-1313, room 9999"), BTreeSet::from(["1311", "1313"]));
    }
}
