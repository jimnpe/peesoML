//! Which of several things with one name is meant: a people, a landmark or a famous place comes
//! before a club, a company or a town called after it, by how many Wikipedias write about each.

use almanac::{Item, Prop, Sort, key};
use understand::records::Asked;

/// A club, a company or a small town needs this many times the language links of the people or
/// place to be meant.
const TIMES: u32 = 2;
/// A town with fewer people is small.
const SMALL_TOWN: f64 = 50_000.0;

/// "city in the United States" → "city".
fn last(kind: &str) -> &str {
    kind.split(" of ").next().unwrap_or(kind).split(" in ").next().unwrap_or(kind).rsplit([' ', '/']).next().unwrap_or(kind)
}

fn is_people(i: &Item) -> bool {
    i.kind.contains("ethnic group") || ["people", "peoples", "tribe", "civilization", "culture"].contains(&last(&i.kind))
}

/// A landmark, a place on the map or a region: what others are called after.
fn is_landmark(i: &Item) -> bool {
    const PLACES: [&str; 40] = [
        "river", "mountain", "mountains", "range", "volcano", "lake", "sea", "ocean", "desert", "island", "islands", "archipelago", "peninsula", "continent", "country", "state", "region", "province", "territory", "metropolis",
        "strait", "gulf", "bay", "canyon", "valley", "waterfall", "glacier", "forest", "plateau", "monument", "temple", "tomb", "pyramid", "ruins", "site", "attraction", "wonder", "landform", "cave", "megalopolis",
    ];
    i.kind == "big city" || i.sort == Sort::Built || PLACES.contains(&last(&i.kind))
}

/// Not a people: "ethnic group" ends like "musical group".
fn is_club(i: &Item) -> bool {
    i.kind.contains("musical") || ["club", "team", "company", "business", "enterprise", "corporation", "organization", "band", "ship", "brand", "magazine", "newspaper", "chain", "airline", "manufacturer"].contains(&last(&i.kind)) && !is_people(i)
}

/// Fewer people than a city, or nobody counted them.
fn is_small(i: &Item) -> bool {
    let people = i.of(Prop::People).first().and_then(|f| f.value.split(';').next()?.parse::<f64>().ok());
    is_town(i) && people.is_none_or(|n| n < SMALL_TOWN)
}

fn is_town(i: &Item) -> bool {
    ["city", "town", "village", "municipality", "commune", "comune", "privileges", "settlement", "seat", "borough", "hamlet", "locality", "neighborhood", "suburb", "community", "place", "rights"].contains(&last(&i.kind))
}

/// Whether the name is some of the item's own words ("Baja", "the Clyde"), so that La Trinidad
/// isn't the Brazos River, which had that name once. The start of a word will do: Iberia is the
/// Iberian Peninsula.
fn sounds_like(i: &Item, name: &str) -> bool {
    let (own, asked) = (key(&i.name), key(name));
    let start = |w: &str| w.chars().take(4).collect::<String>();
    let same = |a: &str, b: &str| a.trim_end_matches('s') == b.trim_end_matches('s') || a.len() > 4 && b.starts_with(a) || is_people(i) && start(a) == start(b);
    asked.split(' ').all(|a| own.split(' ').any(|o| same(a, o)))
}

/// Leaves out the clubs, companies and towns that a better known people, landmark or place of
/// the same name comes before; one really called that decides, else one known by it too. `others`: what the name's singular or plural finds.
pub(crate) fn meant_first(found: &mut Vec<(u32, Item)>, others: &[(u32, Item)], name: &str, asked: Asked, line: &str) {
    // "What county is Aztec in?" asks for a town, and a river has no founder.
    let county = ["county", "state", "province", "city", "town"].iter().any(|w| understand::text::normalise(line).split(' ').any(|l| l == *w));
    if county || !matches!(asked, Asked::In | Asked::Founded | Asked::Founder) {
        return;
    }
    let first = |i: &Item| (is_people(i) || asked == Asked::In && is_landmark(i)) && sounds_like(i, name);
    let Some((id, links)) = found.iter().chain(others).filter(|f| first(&f.1)).map(|f| (f.1.id.clone(), f.1.links, key(&f.1.name) == key(name))).max_by_key(|f| (f.2, f.1)).map(|f| (f.0, f.1)) else { return };
    found.retain(|(_, i)| i.id == id || !((is_club(i) || is_small(i)) && links * TIMES >= i.links || is_town(i) && links >= i.links));
}

/// Whether the words asked for can't mean this town or area. "The Santa Claus" isn't a town, whose
/// name has no "the"; a town that was once called Frobisher Bay isn't the bay; and "Sardinia and
/// Corsica" are two islands, not a Roman province with both in its name.
pub(crate) fn is_other(i: &Item, name: &str, line: &str, known: impl Fn(&str) -> bool) -> bool {
    const LAND: [&str; 16] = ["bay", "river", "lake", "island", "islands", "mountain", "mountains", "sea", "strait", "gulf", "desert", "valley", "falls", "forest", "canyon", "peninsula"];
    let asked = key(name);
    let the = understand::text::normalise(line).contains(&format!("the {}", name.trim_start_matches("the ")));
    let end = asked.rsplit(' ').next().unwrap_or("");
    let own = key(&i.name);
    let both = i.kind != "country" && name.split_once(" and ").is_some_and(|(a, b)| own != asked && known(a) && known(b));
    both || is_town(i) && (the && own == asked && !i.name.to_lowercase().starts_with("the ") || own != asked && LAND.contains(&end) && !own.split(' ').any(|w| w == end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn some_words_cannot_mean_a_town() {
        let town = |name: &str| Item { name: name.into(), kind: "town in Zorbia".into(), ..Item::default() };
        let other = |i: &Item, name: &str| is_other(i, name.trim_start_matches("the "), &format!("where is {name}"), |n| n != "nowhere");
        assert!(other(&town("Dax"), "the dax") && !other(&town("Dax"), "dax") && !other(&town("The Dax"), "the dax"));
        assert!(other(&town("Dax"), "wug bay") && !other(&town("Wug Bay"), "wug bay"));
        let area = Item { name: "Dax and Wug".into(), kind: "Roman province".into(), ..Item::default() };
        assert!(other(&area, "wug and dax") && !other(&area, "dax and wug") && !other(&area, "wug and nowhere"));
    }

    #[test]
    fn a_people_or_a_river_comes_before_a_town_or_a_club() {
        let item = |id: &str, links: u32, kind: &str| (links, Item { id: id.into(), links, kind: kind.into(), name: "Wugs".into(), ..Item::default() });
        let mut big = item("big", 80, "city");
        big.1.facts.push(almanac::Fact::new(Prop::People, "900000;2020", "Q1$1"));
        let all = [item("people", 60, "ethnic group"), item("club", 90, "football club"), item("town", 40, "town in Zorbia"), big, item("film", 70, "film")];
        let left = |asked, line: &str, all: &[(u32, Item)], others: &[(u32, Item)]| {
            let mut f = all.to_vec();
            meant_first(&mut f, others, "wug", asked, line);
            f.into_iter().map(|f| f.1.id).collect::<Vec<_>>()
        };
        assert_eq!(left(Asked::In, "where are the wugs", &all, &[]), ["people", "big", "film"]);
        assert_eq!(left(Asked::In, "what county is wug in", &all, &[]).len(), 5);
        assert_eq!(left(Asked::People, "how many people live in wug", &all, &[]).len(), 5);
        let river = [item("river", 100, "river")];
        assert_eq!(left(Asked::In, "where is wug", &all[1..3], &river), Vec::<String>::new());
        let mut other = river.clone();
        other[0].1.name = "Dax River".into();
        assert_eq!(left(Asked::In, "where is wug", &all[1..3], &other).len(), 2);
        assert_eq!(left(Asked::Founder, "who founded wug", &all[1..3], &river).len(), 2);
    }
}
