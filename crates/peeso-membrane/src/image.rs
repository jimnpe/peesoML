//! One source's solar graph, written as a removable read-only `.hdc` image with its sidecars.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::Path;

use codec_lang::encode_phrase_with_ngrams;
use storage_mmap::{NodeMeta, RESTING_SALIENCE_Q16, ReadOnlyBase, Relation, SUPERBLOCK_FLAG_READ_ONLY_BASE, SynapseEdge, write_hdc_file_with_flags};
use wikidata::{concept_id, normalize};

/// 2.0 in ConceptNet units, as every Wikidata fact has.
const WEIGHT_Q15: i16 = 6_554;

/// A number with its unit and the statement or page it was read from.
#[derive(Clone, Debug, PartialEq)]
pub struct Number {
    pub node: usize,
    pub measure: String,
    pub value: f64,
    pub unit: String,
    pub credit: String,
}

#[derive(Default)]
pub struct Graph {
    /// Full URI of each node (or `alias:<name>`).
    pub keys: Vec<String>,
    pub labels: Vec<String>,
    at: HashMap<String, usize>,
    /// (from, to, exact relation) → (the image's relation, credits).
    pub edges: BTreeMap<(usize, usize, String), (Relation, Vec<String>)>,
    pub numbers: Vec<Number>,
    /// IDs in other catalogues: node, catalogue, ID. Kept out of everything the matcher reads.
    pub key: Vec<(usize, &'static str, String)>,
}

/// What a source says about itself (`<image>.source`).
pub struct Source<'a> {
    pub dataset: &'a str,
    pub license: &'a str,
    pub url: &'a str,
    pub fetched: &'a str,
    pub note: &'a str,
}

/// An edge leaving a node: target, exact relation, the image's relation, credits.
type Out<'a> = (usize, &'a str, Relation, &'a Vec<String>);

fn clean(s: &str) -> String {
    s.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

impl Graph {
    pub fn node(&mut self, key: &str, label: &str) -> usize {
        if let Some(&i) = self.at.get(key) {
            return i;
        }
        self.at.insert(key.to_string(), self.keys.len());
        self.keys.push(key.to_string());
        self.labels.push(clean(label));
        self.keys.len() - 1
    }

    pub fn find(&self, key: &str) -> Option<usize> {
        self.at.get(key).copied()
    }

    pub fn edge(&mut self, from: usize, to: usize, exact: &str, rel: Relation, credit: String) {
        if from != to {
            let slot = self.edges.entry((from, to, exact.to_string())).or_insert_with(|| (rel, Vec::new()));
            if !slot.1.contains(&credit) {
                slot.1.push(credit);
            }
        }
    }

    /// Another name of `item`, as a node of its own that is a synonym both ways.
    pub fn alias(&mut self, item: usize, alias: &str, credit: String) {
        let name = normalize(alias);
        if name.is_empty() || name == normalize(&self.labels[item]) {
            return;
        }
        let node = self.node(&format!("alias:{name}"), alias);
        self.edge(item, node, "Synonym", Relation::Synonym, credit.clone());
        self.edge(node, item, "Synonym", Relation::Synonym, credit);
    }

    /// Edges per exact relation, for the report.
    pub fn counts(&self) -> BTreeMap<&str, usize> {
        let mut n = BTreeMap::new();
        for (_, _, r) in self.edges.keys() {
            *n.entry(r.as_str()).or_default() += 1;
        }
        n
    }

    /// Writes `out` and `.names`, `.relations`, `.edgecredits` (one line per edge, in edge
    /// order), `.numbers`, `.key` and `.source`.
    pub fn write(&self, out: &Path, source: &Source) -> io::Result<()> {
        let side = |ext: &str| File::create(format!("{}.{ext}", out.display())).map(BufWriter::new);
        let mut adj: Vec<Vec<Out>> = vec![Vec::new(); self.keys.len()];
        for ((from, to, exact), (rel, credits)) in &self.edges {
            adj[*from].push((*to, exact, *rel, credits));
        }
        let (mut credits, mut relations, mut names) = (side("edgecredits")?, side("relations")?, side("names")?);
        let (mut metas, mut edges) = (Vec::new(), Vec::new());
        for (i, list) in adj.iter().enumerate() {
            let edge_start = u32::try_from(edges.len()).map_err(io::Error::other)?;
            let edge_len = u16::try_from(list.len()).map_err(|_| io::Error::other(format!("{} has too many edges", self.labels[i])))?;
            for (to, exact, rel, c) in list {
                edges.push(SynapseEdge { target_idx: *to as u32, weight_q15: WEIGHT_Q15, delay_ticks: 1, plasticity_flags: 0 }.with_relation(*rel));
                writeln!(credits, "{}", c.join("; "))?;
                writeln!(relations, "{exact}")?;
            }
            let id = concept_id(&self.keys[i]);
            writeln!(names, "{id}\t{}\t{}", normalize(&self.labels[i]), self.labels[i])?;
            metas.push(NodeMeta {
                concept_id: id,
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
        let vectors: Vec<_> = self.labels.iter().map(|l| encode_phrase_with_ngrams(&normalize(l))).collect();
        write_hdc_file_with_flags(out, SUPERBLOCK_FLAG_READ_ONLY_BASE, &vectors, &metas, &edges)?;
        let mut numbers = side("numbers")?;
        for n in &self.numbers {
            writeln!(numbers, "{}\t{}\t{}\t{}\t{}", metas[n.node].concept_id, n.measure, n.value, n.unit, n.credit)?;
        }
        let mut key = side("key")?;
        for (node, catalogue, id) in &self.key {
            writeln!(key, "{}\t{catalogue}\t{}", metas[*node].concept_id, clean(id))?;
        }
        for w in [&mut credits, &mut relations, &mut names, &mut numbers, &mut key] {
            w.flush()?;
        }
        let Source { dataset, license, url, fetched, note } = source;
        fs::write(format!("{}.source", out.display()), format!("dataset = {dataset}\nlicense = {license}\nurl = {url}\nfetched = {fetched}\nnote = {note}\n"))
    }
}
