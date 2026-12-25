//! The two sites read by page: Wikipedia, by title, and ArchWiki, through its OpenSearch API
//! (see `search` for why each is read the way it is).

use std::collections::HashSet;

use understand::research::title_case;
use understand::text::normalise;

use crate::fetch::{Fetcher, Refusal};
use crate::search::{Candidate, Provider, Query};

/// The titles a name may have, best first: as the record writes it, as typed when it has
/// capitals, in title case (also without "the"), with only a first capital, and in capitals
/// for a short word ("DHCP").
pub fn titles(q: &Query) -> Vec<String> {
    let query = q.concept.as_str();
    let mut c = query.chars();
    let first = c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default();
    let typed = Some(q.typed.clone()).filter(|t| t.chars().any(char::is_uppercase) && normalise(t) == query);
    let mut all: Vec<String> = q.known.iter().cloned().chain(typed).collect();
    all.push(title_case(query));
    if let Some(rest) = query.strip_prefix("the ") {
        all.push(title_case(rest));
    }
    all.push(first);
    if !query.contains(' ') && query.len() <= 5 && query.chars().all(|ch| ch.is_ascii_alphanumeric()) {
        all.push(query.to_uppercase());
    }
    let mut seen = HashSet::new();
    all.retain(|t| seen.insert(t.clone()));
    all
}

/// Path-safe form of a page title (spaces as `_`, the rest percent-encoded).
pub fn title_path(title: &str) -> String {
    title
        .replace(' ', "_")
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"_-.()".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

pub struct Wikipedia;

impl Provider for Wikipedia {
    fn name(&self) -> &'static str {
        "Wikipedia"
    }

    fn candidates(&self, _: &mut dyn Fetcher, q: &Query) -> Result<Vec<Candidate>, Refusal> {
        let query = q.concept.as_str();
        if let Some(title) = &q.wikipedia_title {
            return Ok(vec![Candidate { url: format!("https://en.wikipedia.org/wiki/{}", title_path(title)), subject: Some(query.to_string()) }]);
        }
        Ok(titles(q).iter().map(|t| Candidate { url: format!("https://en.wikipedia.org/wiki/{}", title_path(t)), subject: Some(query.to_string()) }).collect())
    }
}

pub struct ArchWiki;

impl Provider for ArchWiki {
    fn name(&self) -> &'static str {
        "ArchWiki"
    }

    fn candidates(&self, fetcher: &mut dyn Fetcher, q: &Query) -> Result<Vec<Candidate>, Refusal> {
        let query = q.concept.as_str();
        let url = format!("https://wiki.archlinux.org/api.php?action=opensearch&format=json&namespace=0&limit=5&search={}", title_path(query));
        let page = fetcher.fetch_json(&url)?;
        let arrays = json_string_arrays(&String::from_utf8_lossy(&page.html));
        let (titles, urls) = (arrays.first().cloned().unwrap_or_default(), arrays.get(2).cloned().unwrap_or_default());
        Ok(titles
            .iter()
            .zip(urls)
            .filter(|(t, _)| t.to_lowercase() == query.to_lowercase()) // exact: "Fail2ban (Magyar)" is a translation
            .map(|(_, url)| Candidate { url, subject: None })
            .collect())
    }
}

/// The string arrays inside an OpenSearch answer `["q", [titles], [descriptions], [urls]]`.
pub fn json_string_arrays(json: &str) -> Vec<Vec<String>> {
    let (mut out, mut depth, mut chars) = (Vec::new(), 0usize, json.chars());
    while let Some(c) = chars.next() {
        match c {
            '[' => {
                depth += 1;
                if depth == 2 {
                    out.push(Vec::new());
                }
            }
            ']' => depth = depth.saturating_sub(1),
            '"' => {
                let mut s = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => match chars.next() {
                            Some('u') => {
                                let hex: String = chars.by_ref().take(4).collect();
                                s.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
                            }
                            Some('n') => s.push('\n'),
                            Some('t') => s.push('\t'),
                            Some(o) => s.push(o),
                            None => {}
                        },
                        _ => s.push(c),
                    }
                }
                if depth == 2
                    && let Some(last) = out.last_mut()
                {
                    last.push(s);
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fetch::Page;

    #[test]
    fn opensearch_and_titles() {
        let a = json_string_arrays(r#"["nfs",["NFS","NFS/Troubleshooting"],["",""],["https://wiki.archlinux.org/title/NFS","https://wiki.archlinux.org/title/NFS/Troubleshooting"]]"#);
        assert_eq!(a[0], ["NFS", "NFS/Troubleshooting"]);
        assert_eq!(a[2][0], "https://wiki.archlinux.org/title/NFS");
        assert_eq!(title_path("Usb flash drive"), "Usb_flash_drive");
        assert_eq!(title_path("C++"), "C%2B%2B");
        let c = Wikipedia.candidates(&mut NoNet, &Query::new("dhcp")).unwrap_or_default();
        assert_eq!(c.iter().map(|c| c.url.as_str()).collect::<Vec<_>>(), ["https://en.wikipedia.org/wiki/Dhcp", "https://en.wikipedia.org/wiki/DHCP"]);
        let q = Query { wikipedia_title: Some("Dynamic Host Configuration Protocol".into()), ..Query::new("dhcp") };
        let c = Wikipedia.candidates(&mut NoNet, &q).unwrap_or_default();
        assert_eq!(c.iter().map(|c| c.url.as_str()).collect::<Vec<_>>(), ["https://en.wikipedia.org/wiki/Dynamic_Host_Configuration_Protocol"]);
    }

    struct NoNet;
    impl Fetcher for NoNet {
        fn fetch(&mut self, _: &str) -> Result<Page, Refusal> {
            Err(Refusal::Network("offline".into()))
        }
    }
}
