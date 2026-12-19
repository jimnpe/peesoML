//! Search with no network: a fake fetcher plays Wikipedia and ArchWiki. The query is the
//! concept alone, Wikipedia is asked by title (a page reached at the concept's title takes
//! the concept as subject), ArchWiki through its OpenSearch answer with exact titles only
//! (a translation is never read), only lead sentences give facts, every query is logged, and
//! a refused or failed search leaves nothing behind.

use std::fs;

use online::extract::Trafilatura;
use online::fetch::{Fetcher, Page, Refusal};
use online::search::{ArchWiki, Provider, Wikipedia, search};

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
            "https://wiki.archlinux.org/title/Dhcp_(Magyar)" => article("dhcp (Magyar)", "A DHCP is a magyar oldal, which must not be read."),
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

#[test]
fn searches_by_concept_reads_leads_and_logs() {
    let root = std::env::temp_dir().join("peesoml_golden_search");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let log = root.join("online.hdc.search.log");
    let providers: Vec<Box<dyn Provider>> = vec![Box::new(Wikipedia), Box::new(ArchWiki)];
    let mut web = Fake { asked: Vec::new(), offline: false };
    let found = search(&providers, &mut web, &Trafilatura::new(), "dhcp", "2026-12-19", &log).unwrap();

    let facts: Vec<String> = found.iter().filter_map(|f| f.result.as_ref()).flat_map(|r| &r.facts).map(|(rec, ..)| format!("{} {} {}", rec.from, rec.relation.name(), rec.to)).collect();
    assert_eq!(facts, ["dhcp IsA network management protocol used on ip networks", "dhcp IsA program"]);
    // Only the concept is sent; the translation is never fetched.
    assert!(web.asked.iter().all(|u| !u.contains("Magyar")), "{:?}", web.asked);
    assert!(web.asked.iter().any(|u| u.ends_with("search=dhcp")));
    let logged = fs::read_to_string(&log).unwrap();
    assert_eq!(logged.lines().count(), 2);
    assert!(logged.contains("2026-12-19\tWikipedia\tdhcp\t1 facts from https://en.wikipedia.org/wiki/Dhcp"));

    let mut off = Fake { asked: Vec::new(), offline: true };
    let found = search(&providers, &mut off, &Trafilatura::new(), "dhcp", "2026-12-19", &log).unwrap();
    assert!(found.iter().all(|f| f.result.is_none()));
    assert_eq!(fs::read_to_string(&log).unwrap().lines().count(), 4);
}
