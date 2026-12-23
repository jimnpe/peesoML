//! Streaming ConceptNet 5.7 assertions (`.csv` / `.csv.gz` TSV) -> `.hdc` + `.lang` compiler.

mod graph;
pub mod provenance;

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;

use flate2::read::MultiGzDecoder;
use storage_mmap::Relation;

use graph::ConceptGraph;

/// High-signal semantic relations kept by the compiler, with the relation id stored on each
/// edge (format v2). `true` marks inhibitory relations.
const RELATIONS: [(&str, Relation, bool); 13] = [
    ("/r/Causes", Relation::Causes, false),
    ("/r/UsedFor", Relation::UsedFor, false),
    ("/r/IsA", Relation::IsA, false),
    ("/r/PartOf", Relation::PartOf, false),
    ("/r/AtLocation", Relation::AtLocation, false),
    ("/r/HasProperty", Relation::HasProperty, false),
    ("/r/CapableOf", Relation::CapableOf, false),
    ("/r/HasPrerequisite", Relation::HasPrerequisite, false),
    ("/r/MotivatedByGoal", Relation::MotivatedByGoal, false),
    ("/r/RelatedTo", Relation::RelatedTo, false),
    ("/r/Synonym", Relation::Synonym, false),
    ("/r/Antonym", Relation::Antonym, true),
    ("/r/DistinctFrom", Relation::DistinctFrom, true),
];

/// Dataset credit written next to the image as `<out>.source`.
pub const CONCEPTNET_SOURCE: &str = "dataset = ConceptNet 5.7\nlicense = CC BY-SA 4.0\nurl = https://conceptnet.io/\n";

/// Relations ConceptNet defines as symmetric; they are wired in both directions.
const SYMMETRIC: [&str; 4] = ["/r/RelatedTo", "/r/Synonym", "/r/Antonym", "/r/DistinctFrom"];

#[derive(Clone, Debug)]
pub struct ConceptNetOptions {
    pub lang: String,
    pub min_weight: f32,
    pub max_nodes: usize,
    /// Relations to drop even though the compiler supports them (e.g. to rebuild the graph
    /// without `AtLocation` for comparison).
    pub excluded_relations: Vec<Relation>,
}

impl Default for ConceptNetOptions {
    fn default() -> Self {
        Self { lang: "en".to_string(), min_weight: 1.5, max_nodes: 250_000, excluded_relations: Vec::new() }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConceptNetStats {
    pub lines_read: usize,
    pub assertions_kept: usize,
    pub nodes: usize,
    pub edges: usize,
    pub inhibitory_edges: usize,
    pub dropped_by_node_cap: usize,
}

/// One kept assertion, borrowing from the reused line buffer.
#[derive(Clone, Debug, PartialEq)]
pub struct Assertion<'a> {
    pub relation: &'a str,
    pub kind: Relation,
    pub start_term: &'a str,
    pub end_term: &'a str,
    pub weight: f32,
    pub inhibitory: bool,
    pub surface_text: Option<String>,
    /// The raw `meta_json` column (dataset, license, contributors).
    pub meta_json: &'a str,
    /// WordNet sense tags of the start and end concepts (`n/wn/animal`), when present.
    pub start_sense: Option<&'a str>,
    pub end_sense: Option<&'a str>,
}

/// Returns the bare term of `/c/{lang}/{term}[/pos[/...]]`, or `None` for other languages.
pub fn concept_term<'a>(uri: &'a str, lang: &str) -> Option<&'a str> {
    let rest = uri.strip_prefix("/c/")?.strip_prefix(lang)?.strip_prefix('/')?;
    let term = rest.split('/').next()?;
    (!term.is_empty()).then_some(term)
}

/// The WordNet sense tag of a concept URI (`/c/en/cat/n/wn/animal` → `n/wn/animal`), if any.
pub fn wordnet_sense<'a>(uri: &'a str, lang: &str) -> Option<&'a str> {
    let rest = uri.strip_prefix("/c/")?.strip_prefix(lang)?.strip_prefix('/')?;
    let (_, sense) = rest.split_once('/')?;
    sense.contains("/wn/").then_some(sense)
}

/// Normalizes a ConceptNet term (`bank_card`) into a lowercase phrase (`bank card`).
pub fn normalize_phrase(term: &str) -> String {
    term.split('_').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Extracts the numeric `"weight"` field from a ConceptNet `meta_json` column.
pub fn json_number(json: &str, key: &str) -> Option<f32> {
    let after = &json[json.find(&format!("\"{key}\""))? + key.len() + 2..];
    let val = after.trim_start().strip_prefix(':')?.trim_start();
    let end = val.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'))).unwrap_or(val.len());
    val[..end].parse().ok()
}

/// Extracts and unescapes a string field (e.g. `"surfaceText"`) from `meta_json`.
fn json_string(json: &str, key: &str) -> Option<String> {
    let after = &json[json.find(&format!("\"{key}\""))? + key.len() + 2..];
    let body = after.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let (mut out, mut chars) = (String::new(), body.chars());
    while let Some(ch) = chars.next() {
        match ch {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' | 'r' | 't' => out.push(' '),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    out.push(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32).unwrap_or('?'));
                }
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

/// Parses one tab-separated assertion line and applies language, relation, and weight filters.
pub fn parse_assertion<'a>(line: &'a str, opts: &ConceptNetOptions) -> Option<Assertion<'a>> {
    let mut cols = line.trim_end_matches(['\n', '\r']).splitn(5, '\t');
    let (_edge_uri, relation) = (cols.next()?, cols.next()?);
    let (start_node, end_node, meta_json) = (cols.next()?, cols.next()?, cols.next()?);
    let &(_, kind, inhibitory) = RELATIONS.iter().find(|(r, _, _)| *r == relation)?;
    if opts.excluded_relations.contains(&kind) {
        return None;
    }
    let start_term = concept_term(start_node, &opts.lang)?;
    let end_term = concept_term(end_node, &opts.lang)?;
    let weight = json_number(meta_json, "weight").unwrap_or(1.0);
    if weight.is_nan() || weight < opts.min_weight || start_term == end_term {
        return None;
    }
    let surface_text = json_string(meta_json, "surfaceText")
        .map(|s| s.replace("[[", "").replace("]]", "").trim().to_string())
        .filter(|s| !s.is_empty());
    let (start_sense, end_sense) = (wordnet_sense(start_node, &opts.lang), wordnet_sense(end_node, &opts.lang));
    Some(Assertion { relation, kind, start_term, end_term, weight, inhibitory, surface_text, meta_json, start_sense, end_sense })
}

/// Maps an assertion weight to a Q15 synapse weight of `0.1 * weight` (saturating at weight 10).
/// Typical assertions (weight 1.5-4) prime neighbours below threshold instead of flooding Hot;
/// inhibitory relations (`/r/Antonym`, `/r/DistinctFrom`) produce the negated weight.
pub fn weight_q15(weight: f32, inhibitory: bool) -> i16 {
    let magnitude = (weight * 3_276.8).round().clamp(1.0, 32_767.0) as i16;
    if inhibitory { -magnitude } else { magnitude }
}

/// Opens `path` as a buffered line reader, transparently gunzipping `.gz` inputs.
pub fn open_reader(path: &Path) -> io::Result<Box<dyn BufRead>> {
    let file = File::open(path)?;
    let gz = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("gz"));
    let inner: Box<dyn Read> = if gz { Box::new(MultiGzDecoder::new(file)) } else { Box::new(file) };
    Ok(Box::new(BufReader::with_capacity(1 << 20, inner)))
}

/// Streams ConceptNet assertions from `input` (plain or gzipped TSV) into an immutable
/// `ReadOnlyBase` `.hdc` image at `out_hdc_path` plus its `<out>.lang` realization pack.
pub fn compile_conceptnet(
    input: &Path,
    out_hdc_path: &Path,
    opts: &ConceptNetOptions,
) -> io::Result<ConceptNetStats> {
    let mut reader = open_reader(input)?;
    let mut graph = ConceptGraph::new(opts.max_nodes);
    let mut stats = ConceptNetStats::default();
    let mut line_buf = String::with_capacity(1024);

    while reader.read_line(&mut line_buf)? > 0 {
        stats.lines_read += 1;
        if let Some(a) = parse_assertion(&line_buf, opts) {
            let symmetric = SYMMETRIC.contains(&a.relation);
            if graph.add_assertion(&a, &opts.lang, symmetric) {
                stats.assertions_kept += 1;
            } else {
                stats.dropped_by_node_cap += 1;
            }
        }
        line_buf.clear();
    }

    let (nodes, edges, inhibitory) = graph.write(out_hdc_path, &opts.lang)?;
    std::fs::write(format!("{}.source", out_hdc_path.display()), CONCEPTNET_SOURCE)?;
    stats.nodes = nodes;
    stats.edges = edges;
    stats.inhibitory_edges = inhibitory;
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_filters_and_maps_weights() {
        let opts = ConceptNetOptions::default();
        let line = "/a/[x]\t/r/Antonym\t/c/en/rich/a\t/c/en/poor/a\t{\"surfaceText\": \"[[rich]] is the opposite of [[poor]]\", \"weight\": 2.5}\n";
        let a = parse_assertion(line, &opts).expect("kept");
        assert_eq!((a.start_term, a.end_term, a.inhibitory), ("rich", "poor", true));
        assert_eq!(a.surface_text.as_deref(), Some("rich is the opposite of poor"));
        assert!(weight_q15(a.weight, a.inhibitory) < 0);
        assert!(parse_assertion(&line.replace("2.5", "0.5"), &opts).is_none());
        assert!(parse_assertion(&line.replace("/c/en/poor", "/c/fr/pauvre"), &opts).is_none());
        assert!(parse_assertion(&line.replace("/r/Antonym", "/r/HasContext"), &opts).is_none());
        assert_eq!(normalize_phrase("bank_card"), "bank card");
        assert_eq!(concept_term("/c/en/bank_card/n/wn/artifact", "en"), Some("bank_card"));
        assert_eq!(weight_q15(10.0, false), 32_767);
    }

    #[test]
    fn keeps_every_relation_to_the_same_target() {
        let dir = std::env::temp_dir().join(format!("peeso_cn_dedup_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let input = dir.join("a.csv");
        std::fs::write(
            &input,
            "/a/1\t/r/RelatedTo\t/c/en/hot\t/c/en/cold\t{\"dataset\": \"/d/verbosity\", \"license\": \"cc:by/4.0\", \"sources\": [{\"contributor\": \"/s/a\"}], \"weight\": 3.0}\n/a/2\t/r/Antonym\t/c/en/hot\t/c/en/cold\t{\"weight\": 1.6}\n/a/3\t/r/RelatedTo\t/c/en/hot/a/wn/all\t/c/en/cold\t{\"dataset\": \"/d/wordnet/3.1\", \"license\": \"cc:by-sa/4.0\", \"sources\": [{\"contributor\": \"/s/a\"}, {\"contributor\": \"/s/b\"}], \"weight\": 2.0}\n",
        )
        .unwrap();
        let out = dir.join("cn.hdc");
        compile_conceptnet(&input, &out, &ConceptNetOptions::default()).unwrap();
        let mmap = storage_mmap::HdcMmap::open(&out).unwrap();
        let hot = mmap.metas().iter().position(|m| m.concept_id == crate::hash_uri("/c/en/hot")).unwrap();
        let mut rels: Vec<(Relation, i16)> = mmap.edges_for_node(hot).iter().map(|e| (e.relation(), e.weight_q15)).collect();
        rels.sort();
        // One RelatedTo (the strongest of the two) and the Antonym: two facts, not one.
        assert_eq!(rels, vec![(Relation::RelatedTo, weight_q15(3.0, false)), (Relation::Antonym, weight_q15(1.6, true))]);
        // The merged RelatedTo keeps both assertions' provenance: contributors a and b, two
        // datasets, two licences.
        let info = std::fs::read(format!("{}.edgeinfo", out.display())).unwrap();
        assert_eq!(&info[..8], provenance::EDGEINFO_MAGIC);
        let at = 16 + 24 * mmap.edges_for_node(hot).iter().position(|e| e.relation() == Relation::RelatedTo).unwrap()
            + 24 * mmap.metas()[hot].edge_start as usize;
        assert_eq!(u16::from_le_bytes([info[at], info[at + 1]]), 2);
        assert_eq!(u32::from_le_bytes(info[at + 2..at + 6].try_into().unwrap()).count_ones(), 2);
        assert_eq!(u16::from_le_bytes([info[at + 6], info[at + 7]]).count_ones(), 2);
        let tables = std::fs::read_to_string(format!("{}.datasets", out.display())).unwrap();
        assert!(tables.contains("/d/wordnet/3.1") && tables.contains("cc:by-sa/4.0") && tables.contains("sense\t0\ta/wn/all"));
        assert_eq!(u64::from_le_bytes(info[at + 8..at + 16].try_into().unwrap()), 1, "hot's sense tag is kept");
        assert_eq!(wordnet_sense("/c/en/cat/n/wn/animal", "en"), Some("n/wn/animal"));
        assert_eq!(wordnet_sense("/c/en/cat/n", "en"), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
