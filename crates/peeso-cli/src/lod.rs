use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use codec_lang::encode_concept_tokens;
use hdc_math::HyperVector10k;
use storage_mmap::{
    NodeMeta, RESTING_SALIENCE_Q16, ReadOnlyBase, SUPERBLOCK_FLAG_READ_ONLY_BASE, SynapseEdge,
    write_hdc_file_with_flags,
};

use crate::catalog::scan_lod_catalog;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LodCompileStats {
    pub datasets_loaded: usize,
    pub datasets_filtered: usize,
    pub nodes: usize,
    pub edges: usize,
}

/// Deterministic 64-bit FNV-1a URI hash used for bounded node deduplication and `concept_id`.
pub fn hash_uri(uri: &str) -> u64 {
    let mut hash = 0xCBF2_9CE4_8422_2325u64;
    for &b in uri.as_bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01B3);
    }
    hash.max(1)
}

struct BoundedGraph {
    max_nodes: usize,
    index: HashMap<u64, u32>,
    vectors: Vec<HyperVector10k>,
    concept_ids: Vec<u64>,
    adj: Vec<Vec<SynapseEdge>>,
    realizations: HashMap<u64, String>,
    bindings: Vec<String>,
}

impl BoundedGraph {
    fn new(max_nodes: usize) -> Self {
        Self {
            max_nodes,
            index: HashMap::new(),
            vectors: Vec::new(),
            concept_ids: Vec::new(),
            adj: Vec::new(),
            realizations: HashMap::new(),
            bindings: Vec::new(),
        }
    }

    fn intern_node(&mut self, key: &str, vec: HyperVector10k, display: &str) -> Option<u32> {
        let id_hash = hash_uri(key);
        if let Some(&idx) = self.index.get(&id_hash) {
            return Some(idx);
        }
        if self.vectors.len() >= self.max_nodes {
            return None;
        }
        let idx = u32::try_from(self.vectors.len()).ok()?;
        self.index.insert(id_hash, idx);
        self.vectors.push(vec);
        self.concept_ids.push(id_hash);
        self.adj.push(Vec::new());
        self.realizations.insert(id_hash, display.replace('"', "'"));
        Some(idx)
    }

    fn add_edge(&mut self, src: u32, dst: u32, weight_q15: i16) {
        self.adj[src as usize].push(SynapseEdge {
            target_idx: dst,
            weight_q15,
            delay_ticks: 1,
            plasticity_flags: 0,
        });
    }
}

fn predicate_weight_q15(pred: &str) -> Option<(i16, bool, bool)> {
    match pred {
        "rdf:type" | "a" | "http://www.w3.org/1999/02/22-rdf-syntax-ns#type" => Some((24_576, false, false)),
        "rdfs:subClassOf" | "http://www.w3.org/2000/01/rdf-schema#subClassOf" => Some((24_576, false, false)),
        "owl:sameAs" | "http://www.w3.org/2002/07/owl#sameAs" => Some((32_767, true, false)),
        "skos:broader" | "http://www.w3.org/2004/02/skos/core#broader" => Some((24_576, false, false)),
        "rdfs:label" | "http://www.w3.org/2000/01/rdf-schema#label" => Some((26_214, true, true)),
        "owl:disjointWith" | "owl:differentFrom"
        | "http://www.w3.org/2002/07/owl#disjointWith"
        | "http://www.w3.org/2002/07/owl#differentFrom" => Some((-24_576, false, false)),
        _ => None,
    }
}

enum RdfTerm {
    Uri(String),
    Literal(String),
}

fn parse_term<'a>(rest: &'a str, prefixes: &HashMap<String, String>) -> Option<(RdfTerm, &'a str)> {
    let s = rest.trim_start();
    if let Some(after_lt) = s.strip_prefix('<') {
        let end = after_lt.find('>')?;
        return Some((RdfTerm::Uri(after_lt[..end].to_string()), &after_lt[end + 1..]));
    }
    if let Some(after_q) = s.strip_prefix('"') {
        let (mut esc, mut end) = (false, None);
        for (i, ch) in after_q.char_indices() {
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                end = Some(i);
                break;
            }
        }
        let close = end?;
        let lit = after_q[..close].to_string();
        let mut tail = after_q[close + 1..].trim_start();
        if let Some(lang) = tail.strip_prefix('@') {
            tail = &lang[lang.find(char::is_whitespace).unwrap_or(lang.len())..];
        } else if let Some(dt) = tail.strip_prefix("^^") {
            tail = parse_term(dt, prefixes)?.1;
        }
        return Some((RdfTerm::Literal(lit), tail));
    }
    let end = s.find(|c: char| c.is_whitespace() || c == '.' || c == ';').unwrap_or(s.len());
    let tok = &s[..end];
    if tok.is_empty() || tok == "." || tok == ";" {
        return None;
    }
    let uri = if let Some((pfx, local)) = tok.split_once(':')
        && let Some(ns) = prefixes.get(pfx)
    {
        format!("{ns}{local}")
    } else {
        tok.to_string()
    };
    Some((RdfTerm::Uri(uri), &s[end..]))
}

fn emit_triple(graph: &mut BoundedGraph, subj: &str, pred: &str, obj: RdfTerm) {
    let Some((weight_q15, bidir, is_label)) = predicate_weight_q15(pred) else { return };
    let Some(s_idx) = graph.intern_node(subj, HyperVector10k::from_label(subj), subj) else { return };
    match obj {
        RdfTerm::Uri(o_uri) => {
            if let Some(o_idx) = graph.intern_node(&o_uri, HyperVector10k::from_label(&o_uri), &o_uri) {
                graph.add_edge(s_idx, o_idx, weight_q15);
                if bidir {
                    graph.add_edge(o_idx, s_idx, weight_q15);
                }
            }
        }
        RdfTerm::Literal(lit) if is_label => {
            let words: Vec<String> = lit
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .filter(|w| !w.is_empty())
                .map(|w| w.to_ascii_lowercase())
                .collect();
            if !words.is_empty() {
                let word_refs: Vec<&str> = words.iter().map(String::as_str).collect();
                let label_key = format!("urn:peeso:label:{}", words.join("_"));
                let label_vec = encode_concept_tokens(&word_refs);
                let desc = format!("{lit} ({subj})");
                graph.realizations.insert(graph.concept_ids[s_idx as usize], desc.replace('"', "'"));
                graph.bindings.extend(words);
                if let Some(l_idx) = graph.intern_node(&label_key, label_vec, &desc) {
                    graph.add_edge(s_idx, l_idx, weight_q15);
                    graph.add_edge(l_idx, s_idx, weight_q15);
                }
            }
        }
        RdfTerm::Literal(_) => {}
    }
}

fn stream_rdf_file(path: &Path, graph: &mut BoundedGraph) -> io::Result<()> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut line_buf = String::with_capacity(512);
    let mut prefixes = HashMap::new();
    let (mut current_subj, mut in_tq): (Option<String>, bool) = (None, false);

    while reader.read_line(&mut line_buf)? > 0 {
        let line = line_buf.trim();
        let tq = line.matches("\"\"\"").count();
        if in_tq || tq % 2 == 1 {
            if in_tq && tq % 2 == 1 {
                in_tq = false;
                if line.ends_with('.') { current_subj = None; }
            } else if !in_tq {
                in_tq = true;
            }
            line_buf.clear();
            continue;
        }
        if !line.is_empty() && !line.starts_with('#') {
            if let Some(rest) = line.strip_prefix("@prefix").or_else(|| line.strip_prefix("PREFIX")) {
                let mut parts = rest.split_whitespace();
                if let (Some(p), Some(u)) = (parts.next(), parts.next()) {
                    prefixes.insert(
                        p.trim_end_matches(':').to_string(),
                        u.trim_matches(|c| c == '<' || c == '>' || c == '.').to_string(),
                    );
                }
            } else if let Some(ref subj) = current_subj {
                if let Some((RdfTerm::Uri(pred), tail)) = parse_term(line, &prefixes)
                    && let Some((obj, _)) = parse_term(tail, &prefixes)
                {
                    emit_triple(graph, subj, &pred, obj);
                }
                if line.ends_with('.') { current_subj = None; }
            } else if let Some((RdfTerm::Uri(subj), tail1)) = parse_term(line, &prefixes) {
                if let Some((RdfTerm::Uri(pred), tail2)) = parse_term(tail1, &prefixes)
                    && let Some((obj, _)) = parse_term(tail2, &prefixes)
                {
                    emit_triple(graph, &subj, &pred, obj);
                }
                current_subj = if line.ends_with(';') { Some(subj) } else { None };
            }
        }
        line_buf.clear();
    }
    Ok(())
}

/// Compiles filtered Linked Open Data dumps into an immutable 4 KB-aligned `.hdc` image.
pub fn compile_lod(
    catalog_path: &Path,
    rdf_dir: &Path,
    out_hdc_path: &Path,
    max_nodes: usize,
) -> io::Result<LodCompileStats> {
    let scan = scan_lod_catalog(catalog_path, rdf_dir)?;
    let mut graph = BoundedGraph::new(max_nodes);
    for path in &scan.files {
        stream_rdf_file(path, &mut graph)?;
    }

    let mut metas = Vec::with_capacity(graph.vectors.len());
    let mut flat_edges = Vec::new();
    for (idx, adj_list) in graph.adj.iter().enumerate() {
        let edge_start = flat_edges.len() as u32;
        let edge_len = u16::try_from(adj_list.len()).unwrap_or(u16::MAX);
        flat_edges.extend_from_slice(&adj_list[..edge_len as usize]);
        metas.push(NodeMeta {
            concept_id: graph.concept_ids[idx],
            edge_start,
            edge_len,
            flags: ReadOnlyBase as u16,
            base_potential: 0.10,
            base_salience_q16: RESTING_SALIENCE_Q16,
            plasticity_flags: 0,
            tag: 0,
            last_spike_tick: 0,
        });
    }

    write_hdc_file_with_flags(
        out_hdc_path, SUPERBLOCK_FLAG_READ_ONLY_BASE, &graph.vectors, &metas, &flat_edges,
    )?;

    let lang_path = PathBuf::from(format!("{}.lang", out_hdc_path.display()));
    let mut lang_out = BufWriter::new(File::create(lang_path)?);
    writeln!(lang_out, "lang = \"en\"")?;
    graph.bindings.sort();
    graph.bindings.dedup();
    for tok in &graph.bindings {
        writeln!(lang_out, "bind \"{tok}\" -> \"{tok}\"")?;
    }
    let mut realizations: Vec<(u64, String)> = graph.realizations.into_iter().collect();
    realizations.sort_by_key(|(id, _)| *id);
    for (cid, snippet) in realizations {
        writeln!(lang_out, "realize {cid} [text] => \"{snippet}\"")?;
    }
    lang_out.flush()?;

    // `<out>.source`: which dumps went in. The catalog has no licence field, so none is claimed.
    let mut names: Vec<String> = scan.files.iter().filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).collect();
    names.sort();
    std::fs::write(
        format!("{}.source", out_hdc_path.display()),
        format!("dataset = Linked Open Data ({})\nlicense = unknown\n", names.join(", ")),
    )?;

    Ok(LodCompileStats {
        datasets_loaded: scan.files.len(),
        datasets_filtered: scan.filtered,
        nodes: graph.vectors.len(),
        edges: flat_edges.len(),
    })
}
