//! Puts a record's facts into a sentence: past tense for what has ended, the verb that fits the
//! thing, and enough of a name to know which one is meant.

use std::path::{Path, PathBuf};

use almanac::{Fact, Item, Prop, Sort, key, with_the};
use understand::records::Asked;
use understand::text::normalise;

use crate::Answerer;
use crate::records::{asks_event, is_area, prop};
use crate::templates::join;

/// "in Daxton", but "at Wug Farm, Daxton": a building's name starts with "at " in the almanac.
fn placed(place: &str) -> String {
    if place.starts_with("at ") { place.into() } else { format!("in {place}") }
}

fn the_place(place: &str) -> String {
    place.strip_prefix("at ").map_or_else(|| with_the(place), |p| format!("at {}", with_the(p)))
}

/// How the user says it was founded, said back the same way where it fits.
const FOUNDING: [&str; 5] = ["established", "created", "formed", "started", "founded"];
/// "The Guam" is said by nobody, even when the question has it.
const NO_THE: [&str; 12] = ["city", "town", "village", "municipality", "country", "territory", "state", "county", "seat", "capital", "settlement", "province"];

/// "2103778" → "2,103,778".
pub(crate) fn grouped(n: &str) -> String {
    let mut out = String::new();
    for (i, c) in n.chars().enumerate() {
        if i > 0 && (n.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A label that is about a part of the thing: "Construction started".
fn part_of(label: &str) -> Option<(&'static str, &'static str)> {
    match label {
        "construction started" => Some(("construction", "started")),
        "first flight" => Some(("first flight", "was")),
        "premiere" => Some(("premiere", "was")),
        _ => None,
    }
}

/// A label of a box as what was done: "date released" → "released".
fn participle(label: &str) -> &str {
    match label {
        "date released" => "released",
        "formation" => "formed",
        "inception" => "begun",
        "year" => "made",
        l => l,
    }
}

fn named<'a>(facts: impl Iterator<Item = &'a Fact>) -> String {
    join(&facts.map(|f| with_the(&f.value)).collect::<Vec<_>>())
}

/// More than this many others are counted, not named.
const MOST_WITH: usize = 4;

/// "founded Wug Works, and co-founded Dax Corps with Bo Dax": one part for each verb.
fn deeds(facts: &[&Fact]) -> String {
    let mut parts: Vec<(&str, Vec<&Fact>)> = Vec::new();
    let mut shared = Vec::new();
    for f in facts {
        let did = f.sort.did(!f.with.is_empty());
        if did == "co-founded" {
            // Whoever says "co-founded" names the others too.
            shared.push(match f.with.len() {
                0..=MOST_WITH => format!("co-founded {} with {}", with_the(&f.value), join(&f.with)),
                n => format!("was one of the {} founders of {}", n + 1, with_the(&f.value)),
            });
            continue;
        }
        match parts.iter_mut().find(|p| p.0 == did) {
            Some(p) => p.1.push(f),
            None => parts.push((did, vec![f])),
        }
    }
    parts.iter().map(|(did, f)| format!("{did} {}", named(f.iter().copied()))).chain(shared).collect::<Vec<_>>().join(", and ")
}

/// A team or a range of mountains whose name is a plural: "the Daxton Wugs are", but not "the
/// Daxton Heat".
fn is_plural(item: &Item) -> bool {
    let (kind, name) = (item.kind.rsplit(' ').next().unwrap_or(""), item.name.to_lowercase());
    let many = name.ends_with('s') && !["ss", "us", "is"].iter().any(|e| name.ends_with(e)) || name.ends_with(" sox");
    many && match kind {
        "team" | "franchise" => name.contains(' '),
        "range" | "mountains" | "archipelago" | "islands" | "group" => !item.kind.contains("musical") || name.starts_with("the "),
        "band" | "duo" | "trio" => name.starts_with("the "),
        _ => ["islands", "mountains", "alps", "andes", "lakes", "caves", "highlands"].iter().any(|m| name.ends_with(m)) && !item.kind.split(' ').any(|w| NO_THE.contains(&w) && w != "territory"),
    }
}

/// The item's name as a sentence has it; `the`: the user said "the" before it.
fn name_of(item: &Item, the: bool) -> String {
    let x = with_the(&item.name);
    if x != item.name || item.name.to_lowercase().starts_with("the ") {
        return x;
    }
    let river = item.kind == "river" && item.name.contains(' ');
    let place = item.kind == "country" || !item.name.contains(' ') && item.kind.split(' ').any(|w| NO_THE.contains(&w));
    if is_plural(item) || river || the && !place { format!("the {x}") } else { x }
}

/// The areas and countries of an item in one line, the smallest first.
fn whereabouts(facts: &[&Fact], county: bool) -> String {
    let (areas, wider): (Vec<&Fact>, Vec<&Fact>) = facts.iter().copied().partition(|f| is_area(f));
    // An organisation is told by its town and region; the county only when it is asked for.
    let seat = areas.first().is_some_and(|f| !f.source.starts_with("P131"));
    let hides = |n: usize| seat && !county && n > 0 && areas[n].value.contains("County") && !areas[n - 1].value.starts_with("at ");
    let mut out: Vec<String> = areas.iter().enumerate().filter(|(n, _)| !hides(*n)).map(|(_, f)| the_place(&f.value)).collect();
    let most = if out.first().is_some_and(|p| p.starts_with("at ")) { 4 } else { 3 };
    if seat && out.len() > most {
        // The smallest ones and the widest.
        out.drain(most - 1..out.len() - 1);
    }
    out.extend(Some(named(wider.into_iter())).filter(|w| !w.is_empty()));
    out.join(", ")
}

/// Your own "never say" list, beside what you told peesoML.
pub(crate) fn never_path(personal: &Path) -> PathBuf {
    PathBuf::from(format!("{}.never-say", personal.display()))
}

/// The widest area an item is in, below its country; the country for an organisation, whose town
/// tells less ("the House of Representatives (Japan)").
fn region(item: &Item) -> Option<&Fact> {
    let places = item.of(Prop::In);
    if places.first()?.source.starts_with("P131") { places.iter().rfind(|f| is_area(f)).copied() } else { places.last().copied() }
}

impl Answerer {
    /// The area that tells `item` from a namesake as well known as it or better.
    fn apart(&self, item: &Item) -> Option<String> {
        let area = region(item)?;
        let found = self.knowledge.almanacs.iter().flat_map(|a| a.find(&item.name));
        let rival = found.into_iter().any(|(_, i)| i.id != item.id && key(&i.name) == key(&item.name) && i.links >= item.links && !i.of(Prop::In).is_empty());
        (rival && key(&area.value) != key(&item.name)).then(|| area.value.clone())
    }

    /// The name with what tells it from `other`: two people by when they were born, two towns by
    /// where they are, anything else by what it is ("Zorbia (province)").
    pub(crate) fn label(&self, item: &Item, asked: Asked, other: &Item) -> String {
        let born = item.of(Prop::Born).first().filter(|_| asked != Asked::Born).map(|f| format!("born {}", f.value));
        let area = || region(item).filter(|_| other.kind == item.kind).map(|f| f.value.clone());
        let died = || item.of(Prop::Died).first().filter(|_| asked != Asked::Died).map(|f| format!("died {}", f.value));
        let what = || if item.kind == other.kind { died().unwrap_or_else(|| item.id.clone()) } else { item.kind.clone() };
        format!("{} ({})", name_of(item, false), born.or_else(area).unwrap_or_else(what))
    }

    /// Dates from a page's box, each said as the box's label has it: "Daxton was founded in 1824,
    /// and incorporated in 1833 (village) and in 1851 (city). Its construction started in 1820."
    fn labelled(&self, x: &str, facts: &[&Fact], many: bool) -> String {
        let mut groups: Vec<(String, Vec<String>)> = Vec::new();
        for f in facts {
            let label = f.label.to_lowercase();
            match groups.iter_mut().find(|g| g.0 == label) {
                Some(g) => g.1.push(f.value.clone()),
                None => groups.push((label, vec![f.value.clone()])),
            }
        }
        let (its, were) = if many { ("their", "were") } else { ("its", "was") };
        let say = |x: &str, began: &str, y: &str| self.templates.say("record_founded", &[("x", x), ("began", began), ("y", y)]);
        // "Founded" is said of the thing, "Construction started" of its construction.
        let (own, done): (Vec<_>, Vec<_>) = groups.into_iter().partition(|(l, _)| part_of(l).is_some());
        let several = done.iter().any(|d| d.1.len() > 1);
        let done: Vec<String> = done.iter().map(|(l, v)| format!("{} {}", participle(l), join(v))).collect();
        let done = match &done[..] {
            [first @ .., last] if several && !first.is_empty() => format!("{}, and {last}", first.join(", ")),
            _ => join(&done),
        };
        let mut out: Vec<String> = Some(done).filter(|d| !d.is_empty()).map(|d| say(x, were, &d)).into_iter().collect();
        for (l, v) in own {
            let (part, verb) = part_of(&l).unwrap_or_default();
            let of = if out.is_empty() { format!("the {part} of {x}") } else { format!("{its} {part}") };
            out.push(say(&of, verb, &join(&v)));
        }
        out.join(" ")
    }

    /// `the`: the user said "the" before the name; `other`: a second item told beside this one.
    pub(crate) fn told_of(&self, item: &Item, asked: Asked, line: &str, the: bool, other: Option<&Item>) -> String {
        let facts = item.of(prop(asked));
        let first = facts[0].value.as_str();
        let mut x = name_of(item, the);
        if let Some(other) = other {
            x = self.label(item, asked, other);
        } else if asked != Asked::In
            && let Some(area) = self.apart(item)
        {
            x = format!("{x}, {area},");
        }
        let was = facts.iter().all(|f| f.was);
        let many = is_plural(item);
        let (is, has) = match (was, many) {
            (true, false) => ("was", "had"),
            (true, true) => ("were", "had"),
            (false, false) => ("is", "has"),
            (false, true) => ("are", "have"),
        };
        let were = if many { "were" } else { "was" };
        let list = named(facts.iter().copied());
        let asked_verb = FOUNDING.into_iter().find(|v| normalise(line).contains(v));
        let say = |name: &str, y: &str| self.templates.say(name, &[("x", &x), ("y", y), ("is", is), ("has", has)]);
        let made = |verb: &str| self.templates.say("record_founder", &[("x", &x), ("y", &list), ("were", were), ("verb", verb)]);
        match asked {
            Asked::Born => say("record_born", first),
            Asked::Died => say("record_died", first),
            Asked::BornIn => say("record_born_in", &placed(&if first.contains(", ") { first.into() } else { the_place(first) })),
            Asked::Founded if facts.iter().any(|f| !f.label.is_empty()) => self.labelled(&x, &facts, many),
            Asked::Founded => self.templates.say("record_founded", &[("x", &x), ("y", first), ("began", &item.sort.began(asked_verb).replacen("was", were, 1))]),
            Asked::Founder => made(item.sort.done(asked_verb, facts.len() > 1)),
            Asked::Started => say("record_started", &deeds(&facts)),
            Asked::Author if item.sort == Sort::Attributed => say("record_attributed", &list),
            Asked::Author => made(if item.sort.is_written() { Sort::Written.name() } else { item.sort.did(false) }),
            Asked::Wrote => {
                let (old, new): (Vec<&Fact>, Vec<&Fact>) = facts.iter().partition(|f| f.sort == Sort::Attributed);
                let part = |name: &str, f: Vec<&Fact>| Some(f).filter(|f| !f.is_empty()).map(|f| say(name, &named(f.into_iter())));
                [part("record_wrote", new), part("record_credited", old)].into_iter().flatten().collect::<Vec<_>>().join(" ")
            }
            Asked::Capital if facts.len() > 1 => say("record_capitals", &list),
            Asked::Capital => self.templates.say("record_capital", &[("x", &x), ("y", &list), ("is", if was { "was" } else { "is" })]),
            Asked::CapitalOf => {
                let (past, now): (Vec<&Fact>, Vec<&Fact>) = facts.iter().partition(|f| f.was);
                if past.is_empty() || now.is_empty() {
                    say("record_capital_of", &list)
                } else {
                    self.templates.say("record_capital_of_both", &[("x", &x), ("y", &named(now.into_iter())), ("z", &named(past.into_iter()))])
                }
            }
            Asked::People => match first.split_once(';') {
                Some((n, year)) => self.templates.say("record_people", &[("x", &x), ("n", &grouped(n)), ("y", year)]),
                None => self.templates.say("record_people_undated", &[("x", &x), ("n", &grouped(first))]),
            },
            Asked::In => {
                let around = whereabouts(&facts, normalise(line).contains("county"));
                if asks_event(line) {
                    return self.templates.say("record_event", &[("x", &x), ("y", &placed(&around))]);
                }
                let how = match facts[0].source.split(' ').next() {
                    Some("P159") => "based ",
                    Some("P115") => return self.templates.say("record_plays", &[("x", &x), ("y", &placed(&around)), ("play", if was { "played" } else if many { "play" } else { "plays" })]),
                    _ => "",
                };
                say("record_in", &format!("{how}{}", placed(&around)))
            }
        }
    }
}
