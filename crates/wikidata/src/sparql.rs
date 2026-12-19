//! The SPARQL queries (all bounded by LIMIT or by a fixed list of items) and a reader for the
//! service's tab-separated answers (`<http://www.wikidata.org/entity/Q42>`, `"text"@en`).

use crate::PROPERTIES;

/// Most items one root may contribute.
pub const MEMBER_LIMIT: u32 = 20_000;
/// Items per statement or label query.
pub const BATCH: usize = 200;
/// Cache folders of the batch answers; the name changes whenever their query does, so an old
/// answer is never read as a new one.
pub const STATEMENTS_DIR: &str = "statements-v2";
pub const LABELS_DIR: &str = "labels-v2";
pub const SITELINKS_DIR: &str = "sitelinks-v1";
/// Label languages, best first: English, then Wikidata's language-neutral `mul` labels (many
/// items, ext4 and Btrfs among them, now carry their name only there).
const LANGS: &str = "(\"en\", \"mul\")";

const ENTITY: &str = "http://www.wikidata.org/entity/";
const STATEMENT: &str = "http://www.wikidata.org/entity/statement/";

/// The class itself and its English label, to check a root before using it.
pub fn root_check(qid: &str) -> String {
    format!("SELECT ?label WHERE {{ wd:{qid} rdfs:label ?label . FILTER(LANG(?label) = \"en\") }} LIMIT 1")
}

/// The root's subclasses (any depth), and, when `min_sitelinks > 0`, instances of them with at
/// least that many sitelinks (notable things such as ext4 or Ethernet).
pub fn members(qid: &str, min_sitelinks: u32) -> String {
    let instances = if min_sitelinks > 0 {
        format!(
            " UNION {{ ?class wdt:P279* wd:{qid} . ?item wdt:P31 ?class . ?item wikibase:sitelinks ?n . FILTER(?n >= {min_sitelinks}) }}"
        )
    } else {
        String::new()
    };
    format!("SELECT DISTINCT ?item WHERE {{ {{ ?item wdt:P279* wd:{qid} . }}{instances} }} ORDER BY ?item LIMIT {MEMBER_LIMIT}")
}

fn values(items: &[String]) -> String {
    items.iter().map(|q| format!("wd:{q}")).collect::<Vec<_>>().join(" ")
}

/// Every non-deprecated statement of the imported properties whose value is an item with an
/// English or `mul` label: item, property, statement, value, value label, its language.
pub fn statements(items: &[String]) -> String {
    // The properties go in a VALUES table, not a UNION of BIND blocks: the service evaluates
    // a UNION branch with a BIND before joining it with the item list and times out.
    let props: Vec<String> = PROPERTIES.iter().map(|(p, _, _)| format!("(\"{p}\" p:{p} ps:{p})")).collect();
    format!(
        "SELECT ?item ?prop ?st ?value ?vlabel ?vlang WHERE {{ VALUES ?item {{ {} }} VALUES (?prop ?p ?ps) {{ {} }} ?item ?p ?st . ?st ?ps ?value . ?st wikibase:rank ?rank . FILTER(?rank != wikibase:DeprecatedRank) FILTER(isIRI(?value)) ?value rdfs:label ?vlabel . BIND(LANG(?vlabel) AS ?vlang) FILTER(?vlang IN {LANGS}) }}",
        values(items),
        props.join(" ")
    )
}

/// English and `mul` labels and aliases of the items: item, kind ("label" or "alias"), text,
/// language.
pub fn labels(items: &[String]) -> String {
    format!(
        "SELECT ?item ?kind ?text ?lang WHERE {{ VALUES ?item {{ {} }} {{ ?item rdfs:label ?text . BIND(\"label\" AS ?kind) }} UNION {{ ?item skos:altLabel ?text . BIND(\"alias\" AS ?kind) }} BIND(LANG(?text) AS ?lang) FILTER(?lang IN {LANGS}) }}",
        values(items)
    )
}

/// The items' English Wikipedia articles: item, article title.
pub fn sitelinks(items: &[String]) -> String {
    format!(
        "SELECT ?item ?title WHERE {{ VALUES ?item {{ {} }} ?article schema:about ?item ; schema:isPartOf <https://en.wikipedia.org/> ; schema:name ?title . }}",
        values(items)
    )
}

/// One cell of a TSV answer: an entity's QID, a statement's ID (`Q42$UUID`), or a literal's
/// text. Anything else is returned as it is.
pub fn cell(raw: &str) -> String {
    let raw = raw.trim();
    if let Some(iri) = raw.strip_prefix('<').and_then(|r| r.strip_suffix('>')) {
        if let Some(st) = iri.strip_prefix(STATEMENT) {
            // `Q42-F078E5B3-…` → `Q42$F078E5B3-…`, the form Wikidata shows.
            return st.split_once('-').map_or_else(|| st.to_string(), |(q, rest)| format!("{q}${rest}"));
        }
        return iri.strip_prefix(ENTITY).unwrap_or(iri).to_string();
    }
    if let Some(body) = raw.strip_prefix('"')
        && let Some(end) = body.rfind('"')
    {
        return unescape(&body[..end]);
    }
    raw.to_string()
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push(' '),
            Some('n') | Some('r') => out.push(' '),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// The rows of a TSV answer (header skipped), each cell read with [`cell`].
pub fn rows(tsv: &str) -> Vec<Vec<String>> {
    tsv.lines().skip(1).filter(|l| !l.is_empty()).map(|l| l.split('\t').map(cell).collect()).collect()
}

/// Is `s` an item ID (`Q` and digits)?
pub fn is_qid(s: &str) -> bool {
    s.len() > 1 && s.starts_with('Q') && s[1..].bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_cells_and_rows() {
        assert_eq!(cell("<http://www.wikidata.org/entity/Q9135>"), "Q9135");
        assert_eq!(cell("<http://www.wikidata.org/entity/statement/Q9135-AB12-CD>"), "Q9135$AB12-CD");
        assert_eq!(cell("\"file \\\"system\\\"\"@en"), "file \"system\"");
        assert_eq!(cell("\"P31\""), "P31");
        let r = rows("?item\t?kind\t?text\n<http://www.wikidata.org/entity/Q1>\t\"alias\"\t\"OS\"@en\n");
        assert_eq!(r, vec![vec!["Q1".to_string(), "alias".into(), "OS".into()]]);
        assert!(is_qid("Q42") && !is_qid("Q") && !is_qid("P31"));
    }

    #[test]
    fn queries_are_bounded() {
        assert!(members("Q9135", 0).contains("LIMIT 20000"));
        assert!(members("Q9135", 10).contains("FILTER(?n >= 10)"));
        let s = statements(&["Q1".into(), "Q2".into()]);
        assert!(s.contains("VALUES ?item { wd:Q1 wd:Q2 }") && s.contains("p:P1542") && s.contains("DeprecatedRank"));
    }
}
