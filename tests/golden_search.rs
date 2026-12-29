//! Search with no network: a fake fetcher plays Wikipedia and ArchWiki. The query is the
//! concept alone, Wikipedia is asked by title (a page reached at the concept's title takes
//! the concept as subject), ArchWiki through its OpenSearch answer with exact titles only
//! (a translation is never read), only lead sentences give facts, every query is logged, and
//! a refused or failed search leaves nothing behind.

use std::fs;

use online::extract::Trafilatura;
use online::fetch::{Fetcher, Page, Refusal};
use online::search::{ArchWiki, Provider, Query, Wikipedia, search};

struct Fake {
    asked: Vec<String>,
    offline: bool,
}

fn article(title: &str, lead: &str) -> Vec<u8> {
    format!(
        "<!DOCTYPE html><html lang=\"en\"><head><title>{title}</title></head><body><main><article><h1>{title}</h1>\
<p>{lead} It has been part of many systems for years and is described here in some detail for readers.</p>\
<p>Later sections say much more about it, including that it can cause confusion when misconfigured.</p></article></main></body></html>"
    )
    .into_bytes()
}

impl Fetcher for Fake {
    fn fetch(&mut self, url: &str) -> Result<Page, Refusal> {
        self.asked.push(url.to_string());
        if self.offline {
            return Err(Refusal::Network("offline".into()));
        }
        let html = match url {
            "https://en.wikipedia.org/wiki/Dhcp" => article("Dynamic Host Configuration Protocol - Wikipedia", "The Dynamic Host Configuration Protocol (DHCP) is a network management protocol used on IP networks."),
            "https://wiki.archlinux.org/title/Dhcp" => article("dhcp", "A DHCP server is a program that gives addresses to clients, which then use them."),
            "https://en.wikipedia.org/wiki/Firewall" => DISAMBIG.as_bytes().to_vec(),
            "https://en.wikipedia.org/wiki/Firewall_(computing)" => article("Firewall (computing) - Wikipedia", "In computing, a firewall is a network security system that monitors and controls traffic."),
            "https://wiki.archlinux.org/title/Dhcp_(Magyar)" => article("dhcp (Magyar)", "A DHCP is a magyar oldal, which must not be read."),
            "https://en.wikipedia.org/wiki/Ada_Blick" => article("Ada Blick - Wikipedia", "Ada Rosner Blick (born July 1, 1960) is a Zorbian singer-songwriter and dancer. Born in Dax City, Zorbia, she began singing at the age of nine."),
            "https://en.wikipedia.org/wiki/The_Wug_Goats" => article("The Wug Goats - Wikipedia", "The Wug Goats is a Zorbian folk band formed in Dax by Ada Blick. The band was founded in 1991 by Ada Blick and Bo Dax."),
            "https://en.wikipedia.org/wiki/Daxton" => boxed(),
            "https://en.wikipedia.org/wiki/Bo_Wug" => article("Bo Wug - Wikipedia", "Bo Wug (born 3 May 1931) was a Zorbian painter.").into_iter().chain(BO_WUG_BOX.bytes()).collect(),
            "https://en.wikipedia.org/wiki/Wug_Tower" => article("Wug Tower - Wikipedia", "Wug Tower is a tower in Daxton.").into_iter().chain(r#"<table class="infobox"><tr><th class="infobox-label">Built</th><td class="infobox-data">1887–1889</td></tr></table>"#.bytes()).collect(),
            "https://en.wikipedia.org/wiki/Quiet_page" => article("Quiet page - Wikipedia", "Quiet page has nothing that the rules read in it at all."),
            "https://en.wikipedia.org/wiki/Shut" => return Err(Refusal::Robots),
            "https://en.wikipedia.org/wiki/Crowded" => return Err(Refusal::Busy(std::time::Duration::from_secs(60))),
            _ => return Err(Refusal::Http(404)),
        };
        Ok(Page { url: url.to_string(), html })
    }

    fn fetch_json(&mut self, url: &str) -> Result<Page, Refusal> {
        self.asked.push(url.to_string());
        if self.offline {
            return Err(Refusal::Network("offline".into()));
        }
        let json = r#"["dhcp",["Dhcp (Magyar)","Dhcp"],["",""],["https://wiki.archlinux.org/title/Dhcp_(Magyar)","https://wiki.archlinux.org/title/Dhcp"]]"#;
        Ok(Page { url: url.to_string(), html: json.as_bytes().to_vec() })
    }
}

/// A town's page with a box of key facts, as Wikipedia writes it.
fn boxed() -> Vec<u8> {
    let row = |l: &str, d: &str| format!("<tr><th scope=\"row\" class=\"infobox-label\">{l}</th><td class=\"infobox-data\">{d}</td></tr>");
    let table = format!("<table class=\"infobox ib-settlement vcard\"><tbody>{}{}{}{}</tbody></table>", row("Country", "Zorbia"), row("Founded", "1824"), row("Incorporated", "1833 (village)<br/>1851<span class=\"noprint\">; 175 years ago</span> (city)"), row("Founder", "<a href=\"/wiki/Ada_Blick\">Ada Blick</a> and Bo Dax"));
    let page = String::from_utf8(article("Daxton - Wikipedia", "Daxton is a city in Zorbia. The city was founded in 1820 by Cy Dax.")).unwrap();
    page.replace("<article>", &format!("<article>{table}")).into_bytes()
}

/// A box that disagrees with the page's opening: the box comes first.
const BO_WUG_BOX: &str = r#"<table class="infobox"><tr><th class="infobox-label">Born</th><td class="infobox-data">3 May 1931<br/>Wugville, Zorbia</td></tr><tr><th class="infobox-label">Died</th><td class="infobox-data">9 June 1990 (aged 59)</td></tr></table>"#;

const DISAMBIG: &str = r#"<html><head><title>Firewall - Wikipedia</title></head><body><div id="mw-content-text"><p><b>Firewall</b> may refer to:</p><ul><li><a href="/wiki/Firewall_(computing)" title="Firewall (computing)">Firewall (computing)</a>, a technological barrier designed to prevent unauthorized communications between computer networks or hosts</li><li><a href="/wiki/Firewall_(construction)" title="Firewall (construction)">Firewall (construction)</a>, a barrier inside a building, designed to limit the spread of fire</li></ul><div id="disambigbox" class="dmbox-disambig"></div></div></body></html>"#;

#[test]
fn follows_a_disambiguation_link_only_when_it_matches() {
    let root = std::env::temp_dir().join("peesoml_golden_search_disambig");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let log = root.join("search.log");
    let providers: Vec<Box<dyn Provider>> = vec![Box::new(Wikipedia)];
    let mut web = Fake { asked: Vec::new(), offline: false };
    let q = Query { context: online::disambig::words("network security computer"), ..Query::new("firewall") };
    let found = search(&providers, &mut web, &Trafilatura::new(), &q, "2026-12-19", &log).unwrap();
    let r = found[0].result.as_ref().expect("the computing sense is read");
    assert_eq!(r.facts[0].0.from, "firewall");
    assert_eq!(r.facts[0].0.to, "network security system");
    assert!(fs::read_to_string(&log).unwrap().contains("chose \"Firewall (computing)\""));

    let q = Query { context: online::disambig::words("music album"), ..Query::new("firewall") };
    let found = search(&providers, &mut web, &Trafilatura::new(), &q, "2026-12-19", &log).unwrap();
    assert!(found[0].result.is_none());
    assert!(fs::read_to_string(&log).unwrap().contains("none matches the sense or question, so I don't know"));
}

#[test]
fn searches_by_concept_reads_leads_and_logs() {
    let root = std::env::temp_dir().join("peesoml_golden_search");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let log = root.join("online.hdc.search.log");
    let providers: Vec<Box<dyn Provider>> = vec![Box::new(Wikipedia), Box::new(ArchWiki)];
    let mut web = Fake { asked: Vec::new(), offline: false };
    let found = search(&providers, &mut web, &Trafilatura::new(), &Query::new("dhcp"), "2026-12-19", &log).unwrap();

    let facts: Vec<String> = found.iter().filter_map(|f| f.result.as_ref()).flat_map(|r| &r.facts).map(|(rec, ..)| format!("{} {} {}", rec.from, rec.relation.name(), rec.to)).collect();
    assert_eq!(facts, ["dhcp IsA network management protocol used on IP networks", "dhcp IsA program"]);
    // Only the concept is sent; the translation is never fetched.
    assert!(web.asked.iter().all(|u| !u.contains("Magyar")), "{:?}", web.asked);
    assert!(web.asked.iter().any(|u| u.ends_with("search=dhcp")));
    let logged = fs::read_to_string(&log).unwrap();
    assert_eq!(logged.lines().count(), 2);
    assert!(logged.contains("2026-12-19\tWikipedia\tdhcp\t1 facts from https://en.wikipedia.org/wiki/Dhcp"));

    let mut off = Fake { asked: Vec::new(), offline: true };
    let found = search(&providers, &mut off, &Trafilatura::new(), &Query::new("dhcp"), "2026-12-19", &log).unwrap();
    assert!(found.iter().all(|f| f.result.is_none()));
    assert_eq!(fs::read_to_string(&log).unwrap().lines().count(), 4);
}

#[test]
fn whole_names_in_their_capitals_and_honest_misses() {
    use online::search::Miss;
    let root = std::env::temp_dir().join("peesoml_golden_search_names");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let log = root.join("search.log");
    let providers: Vec<Box<dyn Provider>> = vec![Box::new(Wikipedia)];
    let mut web = Fake { asked: Vec::new(), offline: false };
    // Typed in lower case: the title case of the whole name is tried, never one word of it.
    let found = search(&providers, &mut web, &Trafilatura::new(), &Query::new("ada blick"), "2026-12-25", &log).unwrap();
    let r = found[0].result.as_ref().expect("the person's page is read");
    let dated: Vec<String> = r.dated.iter().map(|d| format!("{} {}", d.prop.name(), d.value)).collect();
    assert_eq!(dated, ["born on 1 July 1960", "born_in Dax City"]);
    assert_eq!(r.facts[0].0.to, "Zorbian singer-songwriter and dancer");
    assert!(web.asked.iter().all(|u| !u.ends_with("/Blick") && !u.ends_with("/Ada")), "{:?}", web.asked);
    // "The" names: tried with and without it; founders and the year read from the opening.
    let q = Query { typed: "the wug goats".into(), ..Query::new("the wug goats") };
    let found = search(&providers, &mut web, &Trafilatura::new(), &q, "2026-12-25", &log).unwrap();
    let r = found[0].result.as_ref().expect("the band's page is read");
    assert_eq!(r.facts[0].0.to, "Zorbian folk band");
    let dated: Vec<String> = r.dated.iter().map(|d| format!("{} {}", d.prop.name(), d.value)).collect();
    assert_eq!(dated, ["founded in 1991", "founder Ada Blick", "founder Bo Dax"]);
    // A box's dates come with their labels, and say what it was; the opening adds nothing of that kind.
    let found = search(&providers, &mut web, &Trafilatura::new(), &Query::new("daxton"), "2026-12-25", &log).unwrap();
    let r = found[0].result.as_ref().expect("the town's page is read");
    let dated: Vec<String> = r.dated.iter().map(|d| format!("{} {} {}", d.prop.name(), d.value, d.label.clone().unwrap_or_default())).collect();
    assert_eq!(dated, ["founded in 1824 Founded", "founded in 1833 (village) Incorporated", "founded in 1851 (city) Incorporated", "founder Ada Blick ", "founder Bo Dax "]);
    let overlay = root.join("online.hdc");
    online::notes::keep(&overlay, &online::notes::from_page(&r.url, "Daxton", &r.dated, "2026-12-25"), &[]).unwrap();
    let found = search(&providers, &mut web, &Trafilatura::new(), &Query::new("bo wug"), "2026-12-25", &log).unwrap();
    let r = found[0].result.as_ref().expect("the painter's page is read");
    online::notes::keep(&overlay, &online::notes::from_page(&r.url, "Bo Wug", &r.dated, "2026-12-25"), &[]).unwrap();
    let found = search(&providers, &mut web, &Trafilatura::new(), &Query::new("wug tower"), "2026-12-25", &log).unwrap();
    let r = found[0].result.as_ref().expect("the tower's page is read");
    online::notes::keep(&overlay, &online::notes::from_page(&r.url, "Wug Tower", &r.dated, "2026-12-25"), &[]).unwrap();
    let sources = answer::Sources { almanacs: vec![online::notes::path(&overlay)], ..answer::Sources::default() };
    let mut a = answer::Answerer::open_sources(&sources, std::path::Path::new("../../data/answer.lang"), &root.join("personal.hdc"), answer::Config::default()).unwrap();
    for (q, want) in [
        ("When was Daxton founded?", "Daxton was founded in 1824, and incorporated in 1833 (village) and in 1851 (city)."),
        ("Who founded Daxton?", "Daxton was co-founded by Ada Blick and Bo Dax."),
        ("When was Bo Wug born?", "Bo Wug was born on 3 May 1931."),
        ("Where was Bo Wug born?", "Bo Wug was born in Wugville, Zorbia."),
        ("When did Bo Wug die?", "Bo Wug died on 9 June 1990."),
        ("When was Wug Tower built?", "Wug Tower was built from 1887 to 1889."),
    ] {
        assert_eq!(a.answer(q).unwrap().text, want, "{q}");
    }
    // Every miss says why.
    let miss = |name: &str, web: &mut Fake| search(&providers, web, &Trafilatura::new(), &Query::new(name), "2026-12-25", &log).unwrap()[0].miss;
    assert_eq!(miss("nobody here", &mut web), Miss::NoPage);
    assert_eq!(miss("quiet page", &mut web), Miss::NoFacts);
    assert_eq!(miss("shut", &mut web), Miss::Blocked);
    // "Too many requests": it stops at once, and asks nothing more of the site.
    let before = web.asked.len();
    assert_eq!(miss("crowded", &mut web), Miss::Busy);
    assert_eq!(web.asked.len(), before + 1, "{:?}", &web.asked[before..]);
    assert_eq!(miss("ada blick", &mut Fake { asked: Vec::new(), offline: true }), Miss::Unreached);
}
