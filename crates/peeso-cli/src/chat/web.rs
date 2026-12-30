//! Online search in `chat` (`--search`, `--search-always`; `offers` decides when it runs):
//! look up the question's name (and nothing else) in Wikipedia and ArchWiki, keep what the
//! pages' opening sentences say in the quarantine overlay (dates, places and
//! founders in the almanac beside it), and answer again with the page named. Off by default; with
//! the network off the answer stays "I don't know", and a failure says what failed.

use std::io;
use std::path::{Path, PathBuf};

use answer::research::Target;
use answer::{Answerer, Tier};
use online::disambig::words;
use online::extract::{Legible, Trafilatura, WithFallback};
use online::fetch::Fetcher;
use online::notes;
use online::read::PageResult;
use online::search::{ArchWiki, Found, Miss, Provider, Query, Wikipedia, log_path, search};
use online::store::Store;
use online::today;
use understand::thoughts::{Queue, Status};

/// What to look up: the name in lower case, as typed, and the question in full with it in.
#[derive(Clone, Debug)]
pub struct Lookup {
    pub name: String,
    pub typed: String,
    pub question: String,
    /// A newer count is wanted than the one already told.
    pub newer: bool,
}

/// What came of a look-up.
pub enum Outcome {
    Found(String),
    /// Nothing usable: the most telling reason, and the sites it is about ("Wikipedia or ArchWiki").
    Missed(Miss, String),
}

pub struct Web {
    overlay: PathBuf,
    providers: Vec<Box<dyn Provider>>,
    fetcher: Box<dyn Fetcher + Send>,
    ex: WithFallback<Trafilatura, Legible>,
    /// Doesn't say on the screen what is looked up.
    pub quiet: bool,
}

/// "Dynamic Host Configuration Protocol - Wikipedia" → "Dynamic Host Configuration Protocol".
fn page_name(title: &str) -> &str {
    title.trim_end_matches(" - Wikipedia").trim_end_matches(" - ArchWiki").trim_end_matches(" - Wikidata")
}

/// The name written as the records or the user write it, wherever a reply has it in lower case
/// ("Tate mcrae is …" → "Tate McRae is …").
/// What a look-up that found nothing says.
pub fn missed(miss: Miss) -> &'static str {
    match miss {
        Miss::NoPage => "search_no_page",
        Miss::Unclear => "search_unclear",
        Miss::Blocked => "search_blocked",
        Miss::NoFacts => "search_none",
        Miss::Busy => "search_busy",
        Miss::Unreached => "search_failed",
    }
}

pub fn with_name(text: &str, name: &str, shown: &str) -> String {
    let mut out = text.to_string();
    let first_up = |s: &str| {
        let mut c = s.chars();
        c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
    };
    // Whole words only: "in" is no part of "find".
    let word = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    for form in [first_up(name), name.to_string()] {
        // "Wien (Vienna)" is for saying what is looked up, not for rewriting an answer.
        if form == shown || form.is_empty() || shown.contains(" (") {
            continue;
        }
        let mut done = String::new();
        let mut rest = out.as_str();
        while let Some(at) = rest.find(&form) {
            // "Sonic the Hedgehog" already says it in full.
            let whole = word(rest[..at].chars().next_back()) && word(rest[at + form.len()..].chars().next()) && !rest[at..].starts_with(shown);
            done.push_str(&rest[..at]);
            done.push_str(if whole { shown } else { &form });
            rest = &rest[at + form.len()..];
        }
        done.push_str(rest);
        out = done;
    }
    out
}

impl Web {
    pub fn new(overlay: PathBuf) -> Self {
        let providers: Vec<Box<dyn Provider>> = vec![Box::new(Wikipedia), Box::new(ArchWiki)];
        Self { overlay, providers, fetcher: super::pages::fetcher(), ex: WithFallback::new(Trafilatura::new(), Legible), quiet: false }
    }

    /// Looks up the name a question that ended in "I don't know" asks about, and answers it
    /// again. When the pages have no answer, what they say of the thing itself is told, as just
    /// that.
    pub fn answer(&mut self, a: &mut Answerer, look: &Lookup) -> io::Result<Outcome> {
        let names: Vec<&str> = self.providers.iter().map(|p| p.name()).collect();
        let shown_name = a.shown_name(&look.name, &look.typed);
        // A word the safety net blocks is looked up like any other, but not repeated here.
        let shown = |s: &str| if a.net.find(s).is_some() { "the term you asked about".to_string() } else { format!("\"{s}\"") };
        if !self.quiet {
            println!("(not known offline; searching {} for {})", names.join(" and "), shown(&shown_name));
        }
        // The dominant sense's own Wikipedia title (a Wikidata sitelink), and words for choosing
        // on a disambiguation page; only the name or that title is sent anywhere.
        let context = a.knowledge.sense_words(&look.name, &look.question).iter().flat_map(|w| words(w)).collect();
        let q = Query { typed: look.typed.clone(), known: a.known_name(&look.name), wikipedia_title: a.knowledge.wikipedia_title(&look.name, &look.question), context, ..Query::new(&look.name) };
        if let Some(t) = q.wikipedia_title.as_ref().filter(|_| !self.quiet) {
            println!("(Wikipedia title from Wikidata: {})", shown(t));
        }
        let found = search(&self.providers, self.fetcher.as_mut(), &self.ex, &q, &today(), &log_path(&self.overlay))?;
        let read: Vec<&Found> = found.iter().filter(|f| f.result.is_some()).collect();
        if read.is_empty() {
            let worst = found.iter().map(|f| f.miss).max().unwrap_or_default();
            let sites: Vec<&str> = found.iter().filter(|f| f.miss == worst).map(|f| f.provider).collect();
            return Ok(Outcome::Missed(worst, sites.join(" or ")));
        }
        // The page's own title says how the name is written ("The Mountain Goats").
        let titled = |t: &&str| [look.name.clone(), format!("the {}", look.name)].contains(&t.to_lowercase());
        let shown_name = read.iter().filter_map(|f| f.result.as_ref()).map(|r| page_name(&r.title)).find(titled).map_or(shown_name, str::to_string);
        self.keep(&read, look)?;
        a.knowledge.reopen_online(&self.overlay)?;
        let pages = |r: &answer::Reply| -> Vec<String> {
            let used = found.iter().filter_map(|f| f.result.as_ref().map(|r| (f.provider, r))).filter(|(_, p)| r.facts.iter().any(|fact| fact.credits.iter().any(|c| c.contains(&p.url))));
            used.map(|(provider, p)| format!("the {provider} page on {}", page_name(&p.title))).collect()
        };
        let again = a.answer_looked_up(&look.question, &look.name)?;
        let used = pages(&again);
        // A page on one thing can say something about another: that is no answer about this one.
        if !used.is_empty() && again.is_about(&look.name) {
            return Ok(Outcome::Found(with_name(&format!("According to {}: {}", used.join(" and "), again.text), &look.name, &shown_name)));
        }
        if look.newer {
            let all: Vec<String> = found.iter().filter_map(|f| f.result.as_ref().map(|r| format!("the {} page on {}", f.provider, page_name(&r.title)))).collect();
            return Ok(Outcome::Found(a.templates.say("search_no_newer", &[("pages", &all.join(" and "))])));
        }
        let about = a.read_online_only(&format!("what is {}?", look.name))?;
        let used = pages(&about);
        if used.is_empty() || !about.is_about(&look.name) {
            return Ok(Outcome::Missed(Miss::NoFacts, read[0].provider.to_string()));
        }
        // "Who is X?" is answered by what X is; anything else only gets told about X.
        let text = if understand::research::named(&look.question).is_some_and(|x| x == look.name) {
            format!("According to {}: {}", used.join(" and "), about.text)
        } else {
            a.templates.say("search_about", &[("pages", &used.join(" and ")), ("answer", &about.text)])
        };
        Ok(Outcome::Found(with_name(&text, &look.name, &shown_name)))
    }

    /// Facts into the overlay; dates, places and founders into the almanac beside it.
    fn keep(&self, read: &[&Found], look: &Lookup) -> io::Result<()> {
        let mut store = Store::open(&self.overlay)?;
        for r in read.iter().filter_map(|f| f.result.as_ref()) {
            for (rec, ..) in &r.facts {
                store.add(rec.clone());
            }
        }
        store.save()?;
        for r in read.iter().filter_map(|f| f.result.as_ref()).filter(|r| !r.dated.is_empty()) {
            notes::keep(&self.overlay, &item(r, look), std::slice::from_ref(&look.name))?;
        }
        Ok(())
    }
}

/// The almanac item for what one page said.
fn item(r: &PageResult, look: &Lookup) -> almanac::Item {
    let name = Some(page_name(&r.title)).filter(|n| !n.is_empty() && !n.starts_with("http")).map_or_else(|| look.typed.clone(), str::to_string);
    notes::from_page(&r.url, &name, &r.dated, &online::today())
}

/// Thinks about every waiting question: asks it again of what is known now and, when the user
/// had agreed to a search for it and search is on, looks it up once more. Returns how many.
pub fn think(a: &mut Answerer, personal: &Path, mut web: Option<&mut Web>) -> io::Result<usize> {
    let mut queue = Queue::open(personal)?;
    let waiting: Vec<_> = queue.items.iter().filter(|t| t.status == Status::Waiting).cloned().collect();
    for t in &waiting {
        a.reset_topics();
        let reply = a.answer(&t.question)?;
        let found = match (&mut web, reply.tier) {
            (Some(w), Tier::DontKnow) if t.search => match a.target(&t.question, &reply) {
                Target::Name { name, typed, question } => match w.answer(a, &Lookup { name, typed, question, newer: false })? {
                    Outcome::Found(text) => Some(text),
                    Outcome::Missed(..) => None,
                },
                _ => None,
            },
            (_, Tier::DontKnow | Tier::Asked) => None,
            _ => Some(reply.text),
        };
        queue.finish(t.id, found.as_deref())?;
    }
    a.reset_topics();
    Ok(waiting.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_as_written() {
        assert_eq!(with_name("Tate mcrae is a canadian singer.", "tate mcrae", "Tate McRae"), "Tate McRae is a canadian singer.");
        assert_eq!(with_name("Born on 1 July 2003.", "tate mcrae", "Tate McRae"), "Born on 1 July 2003.");
        assert_eq!(with_name("I didn't find the answer.", "in", "India"), "I didn't find the answer.");
        assert_eq!(with_name("Giver is a novel.", "give", "The Giver"), "Giver is a novel.");
        assert_eq!(with_name("Sonic the Hedgehog is a game.", "sonic", "Sonic the Hedgehog"), "Sonic the Hedgehog is a game.");
    }
}
