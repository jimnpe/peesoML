//! `chat --search`: when an answer would be "I don't know", search Wikipedia and ArchWiki for
//! the question's concept (and nothing else), keep what the pages' lead sentences say in the
//! quarantine overlay, and answer again with the page named. Off by default; with the
//! network off the answer stays "I don't know".

use std::io;
use std::path::PathBuf;

use answer::graph::Graph;
use answer::intent::Intent;
use answer::{Answerer, Reply, Tier};
use online::extract::Trafilatura;
use online::fetch::HttpFetcher;
use online::search::{ArchWiki, Provider, Wikipedia, log_path, search};
use online::store::Store;
use online::today;

pub struct Web {
    overlay: PathBuf,
    providers: Vec<Box<dyn Provider>>,
    fetcher: HttpFetcher,
    ex: Trafilatura,
}

/// The concept a knowledge question asks about: the whole search query.
fn concept(intent: &Intent) -> Option<&str> {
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
        Self { overlay, providers: vec![Box::new(Wikipedia), Box::new(ArchWiki)], fetcher: HttpFetcher::new(), ex: Trafilatura::new() }
    }

    /// The reply to show: `reply` itself unless it is "I don't know" about a concept and a
    /// search finds lead facts that answer it.
    pub fn answer(&mut self, a: &mut Answerer, question: &str, reply: Reply) -> io::Result<String> {
        let Some(query) = concept(&reply.intent).filter(|_| reply.tier == Tier::DontKnow).map(str::to_string) else { return Ok(reply.text) };
        let names: Vec<&str> = self.providers.iter().map(|p| p.name()).collect();
        println!("(not known offline; searching {} for \"{query}\")", names.join(" and "));
        let found = search(&self.providers, &mut self.fetcher, &self.ex, &query, &today(), &log_path(&self.overlay))?;
        let mut store = Store::open(&self.overlay)?;
        for r in found.iter().filter_map(|f| f.result.as_ref()) {
            for (rec, ..) in &r.facts {
                store.add(rec.clone());
            }
        }
        store.save()?;
        if !self.overlay.exists() {
            return Ok(reply.text);
        }
        a.knowledge.online = vec![Graph::open(&self.overlay)?];
        let again = a.answer(question)?;
        let used: Vec<String> = found
            .iter()
            .filter_map(|f| f.result.as_ref().map(|r| (f.provider, r)))
            .filter(|(_, r)| again.facts.iter().any(|fact| fact.credits.iter().any(|c| c.contains(&r.url))))
            .map(|(provider, r)| format!("the {provider} page on {}", page_name(&r.title)))
            .collect();
        Ok(if used.is_empty() { reply.text } else { format!("According to {}: {}", used.join(" and "), again.text) })
    }
}
