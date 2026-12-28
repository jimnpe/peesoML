//! Turns the cached answers of the `wide` import into facts, with no network.
//!
//! Kept out here: birth and death dates of anything that isn't one real person, the day and
//! month of a living person's birth, and every fact on people under 18.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::path::Path;

use almanac::when::{When, agreed};
use almanac::{Fact, Never, Prop, Sort, key};

use crate::wide_read::{Names, Raw, names, number, value_ends};

pub(crate) const HUMAN: &str = "Q5";
/// Country and sovereign state: said as "country", whatever else the item is ("republic").
const COUNTRY: [&str; 2] = ["Q6256", "Q3624078"];
/// Someone born longer ago than this, with no date of death, is taken to have died.
const LONGEST_LIFE: i64 = 115;
const ADULT: i64 = 18;
/// Days until a death is told: six weeks.
const DEATH_WAITS: i64 = 42;
/// Words in the kind of works that are performed or played, not read.
const PERFORMED: [&str; 16] = ["choreographic", "ballet", "opera", "operetta", "musical", "composition", "song", "single", "album", "film", "television", "limited", "miniseries", "video", "game", "franchise"];
/// Alone, these name an office, not the one person some list has them for.
const TITLES: [&str; 14] = ["king", "queen", "prince", "princess", "duke", "duchess", "emperor", "empress", "pope", "president", "sultan", "prophet", "messiah", "boss"];
/// In the kind of a religious text ("book of the Bible", "Hindu text").
const HOLY: [&str; 14] = ["religious text", "sacred", "holy", "scripture", "bible", "biblical", "testament", "epistle", "gospel", "sutra", "hindu text", "quran", "surah", "tanakh"];
/// Texts and authors from before this year are ancient.
const ANCIENT: i64 = 500;
/// Stand for "not known": "the Analects was written by anonymous" says nothing.
const NOBODY: [&str; 4] = ["group of authors", "anonymous", "unknown", "various authors"];
/// Most values said of one property; the made-by-them lists keep the best known.
pub(crate) const MOST: usize = 5;
/// Something in more countries than this isn't told by country.
const MOST_COUNTRIES: usize = 3;
/// Fewest items a country has in it.
const COUNTRY_USES: usize = 5;
/// Most areas around an area that are told ("York County, South Carolina").
pub(crate) const MOST_AREAS: usize = 4;

#[derive(Debug, Default)]
pub struct Stats {
    pub items: usize,
    pub names: usize,
    pub per_property: BTreeMap<&'static str, usize>,
    pub under_18: usize,
    pub year_only: usize,
    /// Deaths too recent to be told.
    pub recent_deaths: usize,
    /// Founders held back: item, founder, statement, why.
    pub held: Vec<[String; 4]>,
    /// Items whose country is left out because it hardly is one.
    pub odd_countries: usize,
    pub missing: Vec<String>,
    pub fetched: (String, String),
}

/// What the whole cache says that one item's facts need.
pub struct Known {
    pub names: Names,
    /// Items that have ended.
    pub ended: HashSet<String>,
    pub countries: HashSet<String>,
    /// Names of areas with a capital of another name: not the same place as their biggest town.
    ruled: HashSet<String>,
    /// Ancient and religious texts: their authors are a tradition.
    attributed: HashSet<u64>,
    /// When the answers were fetched, as a day number and a year.
    today: i64,
    year: i64,
}

impl Known {
    pub(crate) fn new(cache: &Path, items: &BTreeMap<u64, Raw>, never: &Never, st: &mut Stats) -> io::Result<Self> {
        let mut names = names(cache, items, &mut st.missing)?;
        names.retain(|id, name| !never.has(id) && !never.has(name));
        let fetched = When::read(&st.fetched.1, 11, false).ok_or_else(|| io::Error::other("the cache has no dated answers: run wikidata-fetch --wide first"))?;
        let mut out = Self { names, ended: HashSet::new(), countries: HashSet::new(), ruled: HashSet::new(), attributed: HashSet::new(), today: fetched.last_day(), year: fetched.year };
        let ends = value_ends(cache, &mut st.missing)?;
        out.ended = items.iter().flat_map(|(id, raw)| raw.ended.iter().map(move |w| (format!("Q{id}"), *w))).chain(ends).filter(|e| out.past(e.1)).map(|e| e.0).collect();
        // Countries that are gone count too: "historical country".
        let state = |k: &String| COUNTRY.contains(&k.as_str()) || out.names.get(k).is_some_and(|n| n.ends_with("country") || n.ends_with(" state"));
        out.countries = items.iter().filter(|(_, raw)| raw.kinds.iter().any(state)).map(|(id, _)| format!("Q{id}")).collect();
        out.ruled = items.values().filter_map(|raw| {
            let (_, capital, _) = *raw.of("P36", &out.names).first()?;
            Some(key(raw.name()?)).filter(|n| *n != key(capital))
        }).collect();
        out.attributed = items.iter().filter(|(_, raw)| raw.values.iter().any(|v| v.0 == "P50") && raw.sort(&out.names).is_written() && out.is_tradition(raw, items)).map(|(id, _)| *id).collect();
        Ok(out)
    }

    /// "Washington, D.C., the District of Columbia" says one place twice, "New York City, New York"
    /// doesn't.
    pub(crate) fn same_place(&self, town: Option<&Raw>, area: &str) -> bool {
        !self.ruled.contains(&key(area)) && town.is_some_and(|r| r.all_names().any(|n| key(n) == key(area)))
    }

    /// A text that a religion holds, or one from before the year 500, by itself or by its author.
    fn is_tradition(&self, raw: &Raw, items: &BTreeMap<u64, Raw>) -> bool {
        let old = |raw: &Raw, props: &[&str]| raw.dates.iter().any(|d| props.contains(&d.0.as_str()) && d.1.year < ANCIENT);
        let holy = raw.kinds.iter().filter_map(|k| self.names.get(k)).any(|k| HOLY.iter().any(|w| k.to_lowercase().contains(w)));
        let authors = raw.values.iter().filter(|v| v.0 == "P50").filter_map(|v| items.get(&number(&v.1)?));
        holy || old(raw, &["P571"]) || authors.into_iter().any(|a| old(a, &["P569", "P570"]))
    }

    /// Which verbs fit the item.
    pub(crate) fn sort(&self, id: u64, raw: &Raw) -> Sort {
        if self.attributed.contains(&id) { Sort::Attributed } else { raw.sort(&self.names) }
    }

    pub(crate) fn past(&self, w: When) -> bool {
        w.last_day() < self.today
    }
}

pub(crate) fn source(prop: &str, statements: &[&str]) -> String {
    format!("{prop} statement {}", statements.join(" "))
}

impl Raw {
    /// Not a ballet, film or game: there "author" can be the composer, or one writer of many.
    fn is_written(&self, names: &Names) -> bool {
        !self.kinds.iter().filter_map(|k| names.get(k)).any(|k| k.split([' ', '-', '/']).any(|w| PERFORMED.contains(&w)))
    }

    pub(crate) fn sort(&self, names: &Names) -> Sort {
        // With no country, area, founder or author it is a thing, like the accordion.
        let thing = !self.values.iter().any(|v| ["P17", "P131", "P30", "P112", "P50"].contains(&v.0.as_str()));
        Sort::told(self.kinds.iter().filter_map(|k| names.get(k)).map(String::as_str)).unwrap_or(if thing { Sort::Created } else { Sort::Founded })
    }

    pub(crate) fn is_country(&self) -> bool {
        self.kinds.iter().any(|k| COUNTRY.contains(&k.as_str()))
    }

    fn date(&self, prop: &str, year_only: bool) -> Option<(String, String)> {
        let found: Vec<_> = self.dates.iter().filter(|d| d.0 == prop).collect();
        let said = agreed(found.iter().map(|d| if year_only { d.1.year_only() } else { d.1 }).collect())?;
        Some((said, source(prop, &found.iter().map(|d| d.2.as_str()).collect::<Vec<_>>())))
    }

    /// The property's values as facts: only those that still hold, if any does.
    fn told(&self, prop: Prop, id: &str, known: &Known) -> Vec<(String, Fact)> {
        let over = !self.ended.iter().all(|w| !known.past(*w));
        let mut out: Vec<(String, Fact)> = self.of(id, &known.names).into_iter().filter(|v| !NOBODY.contains(&v.1)).map(|v| {
            let was = known.ended.contains(v.0) || self.until.get(v.2).is_some_and(|w| known.past(*w));
            (v.0.to_string(), Fact { was, ..Fact::new(prop, v.1, &source(id, &[v.2])) })
        }).collect();
        if out.iter().any(|f| !f.1.was) {
            out.retain(|f| !f.1.was);
        }
        out.iter_mut().for_each(|f| f.1.was |= over);
        out
    }

    /// The facts this item states itself.
    pub(crate) fn facts(&self, id: u64, known: &Known, st: &mut Stats) -> Vec<Fact> {
        let (names, mut out) = (&known.names, Vec::new());
        let own = format!("Q{id}");
        let human = self.kinds.iter().any(|k| *k == HUMAN);
        let country = self.is_country();
        let happens = Sort::happens(self.kinds.iter().filter_map(|k| names.get(k)).map(String::as_str));
        let joined = self.kinds.iter().filter_map(|k| names.get(k)).any(|k| k == "U.S. state");
        // Nothing in a story was ever founded, or is anywhere.
        let made_up = !human && self.kinds.iter().filter_map(|k| names.get(k)).any(|k| k.contains("fictional"));
        let born = self.dates.iter().filter(|d| d.0 == "P569").map(|d| d.1.year).max();
        // News of a death can be wrong at first, so it waits until it is some weeks old.
        let recent = self.dates.iter().any(|d| d.0 == "P570" && d.1.last_day() > known.today - DEATH_WAITS);
        let living = human && (recent || !self.dates.iter().any(|d| d.0 == "P570") && born.is_none_or(|y| known.year - y < LONGEST_LIFE));
        if living && born.is_some_and(|y| known.year - y <= ADULT) {
            st.under_18 += 1;
            return out;
        }
        if human {
            st.recent_deaths += usize::from(recent);
            for (prop, id) in [(Prop::Born, "P569"), (Prop::Died, "P570")] {
                if let Some((said, source)) = self.date(id, living).filter(|_| !(recent && prop == Prop::Died)) {
                    st.year_only += usize::from(living);
                    out.push(Fact::new(prop, &said, &source));
                }
            }
            if !living {
                out.extend(self.told(Prop::BornIn, "P19", known).into_iter().take(1).map(|f| Fact { was: false, ..f.1 }));
            }
        } else if let Some((said, source)) = self.date("P571", false).filter(|_| !country && !joined && !made_up && !happens && Sort::date_is_told(self.kinds.iter().filter_map(|k| names.get(k)).map(String::as_str))) {
            // When a country was founded depends on what is counted: Wikidata has 1784 for the
            // United States and 1921 for the United Kingdom. So it does for the states of the
            // United States: colony, independence or joining. Founding dates aren't made at all,
            // nor dates of things of no known kind (`Sort::date_is_told`).
            out.push(Fact::new(Prop::Founded, &said, &source));
        }
        if self.is_written(names) && !happens {
            out.extend(self.told(Prop::Author, "P50", known).into_iter().take(MOST).map(|f| Fact { was: false, ..f.1 }));
        }
        // "The capital of Luxembourg is Luxembourg" says something; of a town it doesn't.
        let itself = |v: &(String, Fact)| v.0 == own || !country && self.name().is_some_and(|n| key(n) == key(&v.1.value));
        out.extend(self.told(Prop::Capital, "P36", known).into_iter().filter(|v| !itself(v)).take(MOST).map(|f| f.1));
        if let Some((n, time, st)) = self.counts.iter().filter(|c| c.0 >= 1.0).max_by(|a, b| a.1.cmp(&b.1).then(b.0.total_cmp(&a.0))) {
            let year = time.split('-').next().filter(|y| !y.is_empty() && !time.starts_with('-')).map(|y| format!(";{}", y.trim_start_matches('0')));
            out.push(Fact::new(Prop::People, &format!("{n:.0}{}", year.unwrap_or_default()), &source("P1082", &[st])));
        }
        if !human && !made_up && Sort::has_a_place(self.kinds.iter().filter_map(|k| names.get(k)).map(String::as_str)) {
            let countries: Vec<_> = self.told(Prop::In, "P17", known).into_iter().filter(|v| v.0 != own).collect();
            // A country is told by its continent, anything else by its area and its country.
            let wider = if countries.is_empty() { self.told(Prop::In, "P30", known) } else { countries };
            // Something in several areas is told by its countries alone.
            for (places, most) in [(self.told(Prop::In, "P131", known), 1), (wider, MOST_COUNTRIES)] {
                if places.len() > most || places.iter().any(|v| v.0 == own) {
                    continue;
                }
                for (_, f) in places {
                    if !out.iter().any(|o| o.prop == Prop::In && o.value == f.value) {
                        out.push(f);
                    }
                }
            }
            // A river through two countries isn't in the one province that somebody added.
            if out.iter().filter(|f| f.source.starts_with("P17")).count() > 1 {
                out.retain(|f| !f.source.starts_with("P131"));
            }
        }
        out
    }
}

/// "Queen Elizabeth", said of Elizabeth I: it could be another one, so it names nobody.
pub(crate) fn is_unclear(alias: &str, name: &str) -> bool {
    let numbered = key(name).split(' ').any(|w| w == "i" || w.len() > 1 && w.bytes().all(|b| b"ivx".contains(&b)));
    numbered && matches!(key(alias).split(' ').collect::<Vec<_>>()[..], [title, _] if TITLES.contains(&title))
}

/// Whether `alias` can stand for the person: not a title or a description ("King of Thailand").
pub(crate) fn is_a_name(alias: &str, name: &str) -> bool {
    let (alias, name) = (key(alias), key(name));
    let words: Vec<&str> = alias.split(' ').collect();
    !TITLES.contains(&alias.as_str()) && (!words.contains(&"of") || words.iter().any(|w| *w != "of" && name.split(' ').any(|n| n == *w)))
}

/// Leaves out the countries of every item with a "country" hardly any other item is in: anyone
/// can edit Wikidata, and once it had the Virgin Islands in a politician. Returns how many.
pub(crate) fn drop_odd_countries(items: &mut BTreeMap<u64, Raw>) -> usize {
    let mut uses: HashMap<String, usize> = HashMap::new();
    for v in items.values().flat_map(|raw| &raw.values).filter(|v| v.0 == "P17") {
        *uses.entry(v.1.clone()).or_default() += 1;
    }
    let mut odd = 0;
    for raw in items.values_mut() {
        if raw.values.iter().any(|v| v.0 == "P17" && uses[&v.1] < COUNTRY_USES) {
            raw.values.retain(|v| v.0 != "P17");
            odd += 1;
        }
    }
    odd
}

