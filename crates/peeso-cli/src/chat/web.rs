//! Online search in `chat` (`--search`, `--search-always`; `offers` decides when it runs):
//! search Wikipedia and ArchWiki for the question's concept (and nothing else), keep what the
//! pages' lead sentences say in the quarantine overlay, and answer again with the page named.
//! Off by default; with the network off the answer stays "I don't know".

use std::io;
use std::path::PathBuf;

use answer::graph::Graph;
use answer::{Answerer, Reply, Tier};
use online::extract::{Legible, Trafilatura, WithFallback};
use online::fetch::HttpFetcher;
use online::disambig::words;
use online::search::{ArchWiki, Provider, Query, Wikipedia, log_path, search};
use online::store::Store;
use online::today;

pub struct Web {
    overlay: PathBuf,
    providers: Vec<Box<dyn Provider>>,
    fetcher: HttpFetcher,
    ex: WithFallback<Trafilatura, Legible>,
    /// The last search could not read a page that may be there.
    pub unreached: bool,
    /// Doesn't say on the screen what is looked up.
    pub quiet: bool,
}

/// "Dynamic Host Configuration Protocol - Wikipedia" → "Dynamic Host Configuration Protocol".
fn page_name(title: &str) -> &str {
    title.trim_end_matches(" - Wikipedia").trim_end_matches(" - ArchWiki")
}

impl Web {
    pub fn new(overlay: PathBuf) -> Self {
        Self { overlay, providers: vec![Box::new(Wikipedia), Box::new(ArchWiki)], fetcher: HttpFetcher::new(), ex: WithFallback::new(Trafilatura::new(), Legible), unreached: false, quiet: false }
    }

    /// Looks up what a question that ended in "I don't know" is about, and answers it again. When
    /// the page has no answer, what it says of the thing itself is told, as just that. `None`
    /// when no page has a usable fact.
    pub fn answer(&mut self, a: &mut Answerer, question: &str, reply: &Reply) -> io::Result<Option<String>> {
        let Some(query) = a.subject(question, reply).filter(|_| reply.tier == Tier::DontKnow) else { return Ok(None) };
        let names: Vec<&str> = self.providers.iter().map(|p| p.name()).collect();
        // A word the safety net blocks is looked up like any other, but not repeated here.
        let shown = |s: &str| if a.net.find(s).is_some() { "the term you asked about".to_string() } else { format!("\"{s}\"") };
        if !self.quiet {
            println!("(not known offline; searching {} for {})", names.join(" and "), shown(&query));
        }
        // The dominant sense's own Wikipedia title (a Wikidata sitelink), and words for choosing
        // on a disambiguation page; only the concept or that title is sent anywhere.
        let context = a.knowledge.sense_words(&query, question).iter().flat_map(|w| words(w)).collect();
        let q = Query { wikipedia_title: a.knowledge.wikipedia_title(&query, question), context, ..Query::new(&query) };
        if let Some(t) = q.wikipedia_title.as_ref().filter(|_| !self.quiet) {
            println!("(Wikipedia title from Wikidata: {})", shown(t));
        }
        let found = search(&self.providers, &mut self.fetcher, &self.ex, &q, &today(), &log_path(&self.overlay))?;
        self.unreached = found.iter().any(|f| f.unreached) && found.iter().all(|f| f.result.is_none());
        let mut store = Store::open(&self.overlay)?;
        for r in found.iter().filter_map(|f| f.result.as_ref()) {
            for (rec, ..) in &r.facts {
                store.add(rec.clone());
            }
        }
        store.save()?;
        if !self.overlay.exists() {
            return Ok(None);
        }
        a.knowledge.online = vec![Graph::open(&self.overlay)?];
        let pages = |r: &Reply| -> Vec<String> {
            let read = found.iter().filter_map(|f| f.result.as_ref().map(|r| (f.provider, r)));
            let used = read.filter(|(_, p)| r.facts.iter().any(|fact| fact.credits.iter().any(|c| c.contains(&p.url))));
            used.map(|(provider, p)| format!("the {provider} page on {}", page_name(&p.title))).collect()
        };
        let again = a.answer(question)?;
        let used = pages(&again);
        if !used.is_empty() {
            return Ok(Some(format!("According to {}: {}", used.join(" and "), again.text)));
        }
        let about = a.read_online_only(&format!("what is {query}?"))?;
        let used = pages(&about);
        Ok((!used.is_empty()).then(|| a.templates.say("search_about", &[("pages", &used.join(" and ")), ("answer", &about.text)])))
    }
}
