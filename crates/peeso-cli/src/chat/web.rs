//! Online search in `chat` (`--search`, `--search-always`; `offers` decides when it runs):
//! search Wikipedia and ArchWiki for the question's concept (and nothing else), keep what the
//! pages' lead sentences say in the quarantine overlay, and answer again with the page named.
//! Off by default; with the network off the answer stays "I don't know".

use std::io;
use std::path::PathBuf;

use answer::graph::Graph;
use answer::intent::Intent;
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
    /// Doesn't say on the screen what is looked up.
    pub quiet: bool,
}

/// The concept a knowledge question asks about: the whole search query.
pub fn concept(intent: &Intent) -> Option<&str> {
    match intent {
        Intent::WhatIs(x) | Intent::UsedFor(x) | Intent::Where(x) | Intent::Effects(x) | Intent::CausesOf(x) | Intent::Why(x) | Intent::Opposite(x) | Intent::WhatIf(x) => Some(x),
        Intent::IsProperty(x, _) => Some(x),
        _ => None,
    }
}

/// "Dynamic Host Configuration Protocol - Wikipedia" → "Dynamic Host Configuration Protocol".
fn page_name(title: &str) -> &str {
    title.trim_end_matches(" - Wikipedia").trim_end_matches(" - ArchWiki")
}

impl Web {
    pub fn new(overlay: PathBuf) -> Self {
        Self { overlay, providers: vec![Box::new(Wikipedia), Box::new(ArchWiki)], fetcher: HttpFetcher::new(), ex: WithFallback::new(Trafilatura::new(), Legible), quiet: false }
    }

    /// Looks up the concept of a question that ended in "I don't know". `None` when the search
    /// finds no lead facts that answer it.
    pub fn answer(&mut self, a: &mut Answerer, question: &str, reply: &Reply) -> io::Result<Option<String>> {
        let Some(query) = concept(&reply.intent).filter(|_| reply.tier == Tier::DontKnow).map(str::to_string) else { return Ok(None) };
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
        let again = a.answer(question)?;
        let used: Vec<String> = found
            .iter()
            .filter_map(|f| f.result.as_ref().map(|r| (f.provider, r)))
            .filter(|(_, r)| again.facts.iter().any(|fact| fact.credits.iter().any(|c| c.contains(&r.url))))
            .map(|(provider, r)| format!("the {provider} page on {}", page_name(&r.title)))
            .collect();
        Ok((!used.is_empty()).then(|| format!("According to {}: {}", used.join(" and "), again.text)))
    }
}
