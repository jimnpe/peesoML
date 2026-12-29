//! When a reply should name its sources, and the list of every dataset in use with its licence
//! ("what sources do you use?").

use understand::shape::fit;
use understand::text::{normalise, words};

use crate::roles::Roles;
use crate::{Answerer, Credit, Intent, ONLINE_CREDIT, Reply, Tier};

/// `data/sources.tsv`; the README has the same list.
const SOURCES: &str = include_str!("../../../data/sources.tsv");

/// How much the last reply needs its sources beside it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Due {
    /// It states no fact from a source.
    #[default]
    No,
    /// An everyday fact, said plainly.
    Plain,
    /// Read online, or said with a doubt ("can be", "probably", "traditionally").
    Needed,
    /// Its sources disagree: each one is to be named.
    Each,
}

/// Asking where the last answer came from.
const CREDIT: [&str; 14] = [
    "[and|so|but|ok|okay] [the|your|any] source|sources [please]",
    "[and|so|but|ok|okay] what is|was|are|were the|your source|sources [for|of] [that|this|it] [answer|fact|information|info]",
    "source|sources for|of that|this|it",
    "what|which source [is|was] [that|this|it] [from]",
    "what|which source says|said that|so|this",
    "[and|so|but] where did you read|hear|find|see|get|learn [that|this|it] [from]",
    "where does|did that|this information|info|fact|answer come from",
    "where is that|this information|info|fact|answer from",
    "[and|so|but] who says [so|that|this]",
    "says who",
    "according to who|whom|what",
    "[can|could] [you] [please] cite|give|show|name|tell [me] [your|the|a] source|sources [for|of] [that|this|it] [please]",
    "[and|so|but] how do|did you know [all] [that|this|it]",
    "do you have a|any source|sources [for] [that|this|it]",
];
/// Asking for all of them.
const LIST: [&str; 7] = [
    "what|which [data] sources|datasets|databases|data|dictionaries do you use|have [to] [answer] [questions]",
    "what|which [data] sources|datasets|databases|data are you using",
    "where do you get your|the [facts|information|info|knowledge|data|answers] [from]",
    "where does your information|info|knowledge|data come from",
    "where do your facts|answers come from",
    "[can|could] [you] [please] list|show|name [me] [all] [of] your sources|datasets|licences|licenses",
    "what|which licences|licenses do you use|have",
];
/// "What are your sources?" is about the last answer when there was one with a source.
const EITHER: [&str; 2] = ["[and|so|but] what are your sources", "[the|your] sources"];

fn any(shapes: &[&str], line: &str) -> bool {
    let w = words(line);
    shapes.iter().any(|s| fit(s, &w).is_some())
}

/// Whether a line asks for the source of the last answer, or for all sources.
pub(crate) fn asked(line: &str) -> Option<Intent> {
    let t = normalise(line);
    if any(&LIST, line) || any(&EITHER, line) {
        return Some(Intent::Sources);
    }
    let said = ["where did you learn", "where did you get", "what is your source", "source for that"].iter().any(|p| t.contains(p));
    (said || any(&CREDIT, line)).then_some(Intent::Credit)
}

/// A credit without its details: "ConceptNet 5.7 (Verbosity; CC BY 4.0)" → "ConceptNet 5.7".
/// `each`: with whom it comes from ("ConceptNet 5.7 (Verbosity)"), to tell two sides apart. A
/// page read online is its site and its address.
pub fn short(credit: &str, each: bool) -> String {
    if credit.starts_with(ONLINE_CREDIT)
        && let Some(at) = credit.find("https://").or_else(|| credit.find("http://"))
    {
        let url = credit[at..].split([' ', ',', '"']).next().unwrap_or_default();
        let host = url.split('/').nth(2).unwrap_or_default();
        let site = match host {
            "en.wikipedia.org" => "Wikipedia",
            "wiki.archlinux.org" => "ArchWiki",
            h => h,
        };
        return format!("{site}, read online: {url}");
    }
    let (name, rest) = credit.split_once(" (").unwrap_or((credit, ""));
    match rest.split_once("; ") {
        Some((who, _)) if each && !who.contains(')') => format!("{} ({who})", name.trim()),
        _ => name.trim().to_string(),
    }
}

/// One row of the list of sources.
struct Source<'a> {
    when: &'a str,
    credit: &'a str,
    /// Name, licence, link to the licence, link to the source, what for.
    shown: [&'a str; 5],
}

/// The roles `data/sources.tsv` declares for a dataset.
pub(crate) fn roles(dataset: &str) -> Option<Roles> {
    let line = SOURCES.lines().filter(|l| !l.starts_with('#')).find(|l| l.split('\t').nth(1).is_some_and(|key| !key.is_empty() && dataset.starts_with(key)))?;
    Roles::parse(line.split('\t').nth(7)?)
}

fn rows() -> impl Iterator<Item = Source<'static>> {
    SOURCES.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).map(|l| {
        let c: Vec<&str> = l.split('\t').collect();
        Source { when: c[0], credit: c[1], shown: [c[2], c[3], c[4], c[5], c[6]] }
    })
}

impl Answerer {
    /// How much the last answer needs its sources named.
    pub fn due(&self) -> Due {
        let Credit::Sources(s) = &self.last else { return Due::No };
        let online = s.iter().any(|c| c.starts_with(ONLINE_CREDIT));
        self.doubt.max(if online { Due::Needed } else { Due::Plain })
    }

    /// Every dataset in use, with its licence and links. "What are your sources?" right after a
    /// fact is about that fact.
    pub(crate) fn sources_asked(&mut self, line: &str) -> Reply {
        if any(&EITHER, line) && !matches!(self.last, Credit::Nothing | Credit::NoFacts) {
            return self.credit(Intent::Credit);
        }
        let k = &self.knowledge;
        let loaded = self.loaded();
        let ranked = k.fairness.is_some() || k.graphs.iter().any(|g| g.has_ranks());
        let online = !k.online.is_empty() || k.also.contains(&"online") || loaded.iter().any(|c| c.starts_with(ONLINE_CREDIT));
        let in_use = |s: &Source| match s.when {
            "loaded" => loaded.iter().any(|c| c.starts_with(s.credit)),
            "online" => online,
            "near" => k.near.as_ref().is_some_and(|n| !n.is_empty()),
            "wordnet" => ranked,
            when => when == "always" || k.also.contains(&when),
        };
        let line = |s: &Source| {
            let [name, licence, terms, link, what] = s.shown;
            format!("- {name}: {what}. {link} Licence: {licence}, {terms}")
        };
        let list = |facts: bool| rows().filter(|s| matches!(s.when, "loaded" | "online") == facts && in_use(s)).map(|s| line(&s)).collect::<Vec<_>>();
        let mut told = list(true);
        // A file someone added: its licence is what the file says.
        let known = |c: &String| c.starts_with(ONLINE_CREDIT) || rows().any(|s| s.when == "loaded" && c.starts_with(s.credit));
        told.extend(loaded.iter().filter(|c| !known(c)).map(|c| format!("- {c}: added here. Licence: {}", self.licence_of(c))));
        let text = [self.templates.say("sources_facts", &[]), told.join("\n"), self.templates.say("sources_other", &[]), list(false).join("\n"), self.templates.say("sources_changed", &[])].join("\n\n");
        Reply { text, facts: Vec::new(), intent: Intent::Sources, tier: Tier::Plain }
    }

    /// The licence a loaded file names for itself.
    fn licence_of(&self, dataset: &str) -> String {
        let k = &self.knowledge;
        let source = k.graphs.iter().chain(&k.packs).find(|g| g.dataset() == dataset).map_or("", |g| &g.source);
        source.strip_prefix(dataset).map(|l| l.trim().trim_start_matches('(').trim_end_matches(')')).filter(|l| !l.is_empty()).unwrap_or("its file names none").to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A source that gives facts without a role wouldn't be used in answers: the build says so.
    #[test]
    fn every_source_says_what_it_is_for() {
        let undeclared: Vec<&str> = SOURCES.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).filter(|l| l.split('\t').nth(7).is_none_or(|r| r != "not facts" && Roles::parse(r).is_none())).collect();
        assert!(undeclared.is_empty(), "{undeclared:?}");
    }

    #[test]
    fn tells_asking_for_a_source_from_other_questions() {
        for l in ["source?", "Source please", "what's your source?", "what is the source for that?", "how do you know?", "How do you know that?", "where did you learn that?", "where did you read that", "says who?", "who says so?", "according to whom?", "can you cite your sources for that", "and where did you hear that?", "where does that information come from?", "do you have a source for that?"] {
            assert_eq!(asked(l), Some(Intent::Credit), "{l}");
        }
        for l in ["what sources do you use?", "which datasets do you use", "What data are you using?", "where do you get your information from?", "where does your knowledge come from?", "list your sources", "show me all your sources", "what licences do you use?", "what are your sources?", "sources?"] {
            assert_eq!(asked(l), Some(Intent::Sources), "{l}");
        }
        for l in ["what is the source of the Nile?", "what is a source?", "what is open source?", "what is a data source", "how do you know if bread is done?", "who says goodbye in Hamlet?", "where do you get bread?", "what data does a router use?", "where does it come from?", "show me sources of iron"] {
            assert_eq!(asked(l), None, "{l}");
        }
    }

    #[test]
    fn a_credit_is_short() {
        let page = "read online, not yet confirmed: https://en.wikipedia.org/wiki/Ada_Blick https://en.wikipedia.org/wiki/Ada_Blick";
        assert_eq!(short(page, false), "Wikipedia, read online: https://en.wikipedia.org/wiki/Ada_Blick");
        assert_eq!(short("read online [\"Btrfs\" on wiki.archlinux.org (https://wiki.archlinux.org/title/Btrfs, fetched 2026-12-19, licence GFDL; x)]", true), "ArchWiki, read online: https://wiki.archlinux.org/title/Btrfs");
        let crowd = "ConceptNet 5.7 (Open Mind Common Sense, Verbosity; CC BY 4.0)";
        assert_eq!((short(crowd, false).as_str(), short(crowd, true).as_str()), ("ConceptNet 5.7", "ConceptNet 5.7 (Open Mind Common Sense, Verbosity)"));
        assert_eq!(short("Wikidata (CC0 1.0): Q90 P131; x", true), "Wikidata");
    }

    #[test]
    fn the_readme_has_the_same_list() {
        let readme = include_str!("../../../README.md");
        let listed: Vec<&str> = readme.split("<!-- sources -->").nth(1).expect("the README's list of sources").lines().filter(|l| l.starts_with("| [")).collect();
        let want: Vec<String> = rows().map(|s| { let [name, licence, terms, link, what] = s.shown; format!("| [{name}]({link}) | [{licence}]({terms}) | {} |", crate::templates::capitalise(what)) }).collect();
        assert_eq!(listed, want);
    }
}
