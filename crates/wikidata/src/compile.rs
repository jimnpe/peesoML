//! Compiles the cached query answers into `wikidata.hdc` with no network: one node per item
//! (its English label, else its `mul` label, as the name), one per English or `mul` alias, and typed edges with the item ID
//! and statement ID of every fact in `<image>.edgecredits`.
//!
//! Sidecars: `<image>.names` (id, exact name, label as Wikidata writes it), `<image>.source` (dataset Wikidata, licence
//! CC0 1.0, dates fetched) and `<image>.edgecredits` (one line per edge, in edge order).

use std::collections::{BTreeMap, HashMap, HashSet};
use fs_err::{self as fs, File};
use std::io::{self, BufWriter, Write};
use std::path::Path;

use codec_lang::encode_phrase_with_ngrams;
use storage_mmap::{NodeMeta, RESTING_SALIENCE_Q16, ReadOnlyBase, Relation, SUPERBLOCK_FLAG_READ_ONLY_BASE, SynapseEdge, write_hdc_file_with_flags};

use crate::sparql::{LABELS_DIR, SITELINKS_DIR, STATEMENTS_DIR, rows};
use crate::{Root, concept_id, mapping, normalize};

/// Stored weight of every Wikidata fact (ConceptNet units): the weight a single curated
/// assertion has in ConceptNet (WordNet facts are 2.0). Wikidata gives no weight of its own.
pub const WEIGHT: f32 = 2.0;
const Q15_PER_WEIGHT: f32 = 3_276.8;

#[derive(Debug, Default)]
pub struct CompileStats {
    pub items: usize,
    pub nodes: usize,
    pub edges: usize,
    pub per_relation: BTreeMap<&'static str, usize>,
    pub aliases: usize,
    pub excluded_items: usize,
    pub statements_without_label: usize,
    pub name_collisions: usize,
    pub sitelinks: usize,
    pub fetched: (String, String),
}

fn read_dir_tsv(dir: &Path) -> io::Result<Vec<Vec<String>>> {
    let mut files: Vec<_> = match fs::read_dir(dir) {
        Ok(r) => r.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "tsv")).collect(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    files.sort();
    let mut out = Vec::new();
    for f in files {
        out.extend(rows(&fs::read_to_string(f)?));
    }
    Ok(out)
}

#[derive(Default)]
struct Builder {
    keys: Vec<String>,
    names: Vec<String>,
    /// The label as Wikidata writes it ("HAMMER"), for the answers' case hint.
    labels: Vec<String>,
    at: HashMap<String, usize>,
    /// (from, to, relation) → credits.
    edges: BTreeMap<(usize, usize, u8), Vec<String>>,
}

impl Builder {
    fn node(&mut self, key: &str, label: &str) -> usize {
        let name = normalize(label);
        if let Some(&i) = self.at.get(key) {
            return i;
        }
        self.at.insert(key.to_string(), self.keys.len());
        self.keys.push(key.to_string());
        self.names.push(name);
        self.labels.push(label.split_whitespace().collect::<Vec<_>>().join(" "));
        self.keys.len() - 1
    }

    fn edge(&mut self, from: usize, to: usize, r: Relation, credit: String) {
        if from != to {
            let c = self.edges.entry((from, to, r.id())).or_default();
            if !c.contains(&credit) {
                c.push(credit);
            }
        }
    }
}

/// Reads `cache` and writes `out` and its sidecars.
pub fn compile(cache: &Path, roots: &[Root], out: &Path) -> io::Result<CompileStats> {
    compile_with_list(cache, roots, out, None)
}

/// As [`compile`], and when `facts` is given, also lists every fact there as
/// `from<TAB>relation<TAB>to<TAB>credit` (for spot checks; not read by anything).
pub fn compile_with_list(cache: &Path, roots: &[Root], out: &Path, facts: Option<&Path>) -> io::Result<CompileStats> {
    let mut st = CompileStats::default();
    let mut excluded: HashSet<String> = HashSet::new();
    for r in roots.iter().filter(|r| r.exclude) {
        let text = fs::read_to_string(cache.join(format!("members/{}.tsv", r.qid))).unwrap_or_default();
        excluded.extend(rows(&text).into_iter().filter_map(|row| row.into_iter().next()));
    }
    // Labels: English first, else `mul`.
    let mut label: HashMap<String, (String, bool)> = HashMap::new();
    let mut aliases: Vec<(String, String)> = Vec::new();
    for row in read_dir_tsv(&cache.join(LABELS_DIR))? {
        let [item, kind, text, lang] = <[String; 4]>::try_from(row).unwrap_or_default();
        match kind.as_str() {
            "label" => {
                let slot = label.entry(item).or_insert((text.clone(), lang == "en"));
                if lang == "en" && !slot.1 {
                    *slot = (text, true);
                }
            }
            "alias" => aliases.push((item, text)),
            _ => {}
        }
    }
    let statements = read_dir_tsv(&cache.join(STATEMENTS_DIR))?;
    // Items that are instances of an excluded class (video games …) are left out.
    let mut dropped: HashSet<String> = excluded.clone();
    for row in &statements {
        if row.len() >= 4 && row[1] == "P31" && excluded.contains(&row[3]) {
            dropped.insert(row[0].clone());
        }
    }
    st.excluded_items = label.keys().filter(|q| dropped.contains(*q)).count();
    label.retain(|q, _| !dropped.contains(q));
    st.items = label.len();
    let mut b = Builder::default();
    let mut by_name: HashMap<String, String> = HashMap::new();
    let mut items: Vec<(&String, &String)> = label.iter().map(|(q, (l, _))| (q, l)).collect();
    items.sort();
    for (q, l) in items {
        let name = normalize(l);
        if by_name.contains_key(&name) {
            st.name_collisions += 1;
        }
        by_name.entry(name.clone()).or_insert_with(|| q.clone());
        b.node(q, l);
    }
    // Value labels, English first, before any value node is named.
    let mut vlabels: HashMap<&str, (&str, bool)> = HashMap::new();
    for row in statements.iter().filter(|r| r.len() >= 6) {
        let slot = vlabels.entry(&row[3]).or_insert((&row[4], row[5] == "en"));
        if row[5] == "en" && !slot.1 {
            *slot = (&row[4], true);
        }
    }
    for row in &statements {
        let [item, prop, stmt, value, _, _] = <[String; 6]>::try_from(row.clone()).unwrap_or_default();
        let (Some(&from), Some((rel, forward))) = (b.at.get(&item), mapping(&prop)) else { continue };
        let vlabel = vlabels.get(value.as_str()).map_or("", |v| v.0);
        if dropped.contains(&value) || vlabel.is_empty() {
            st.statements_without_label += 1;
            continue;
        }
        let to = b.node(&value, vlabel);
        let credit = format!("{item} {prop} statement {stmt}");
        if forward { b.edge(from, to, rel, credit) } else { b.edge(to, from, rel, credit) }
    }
    for (q, alias) in aliases {
        let Some(&item) = b.at.get(&q) else { continue };
        let name = normalize(&alias);
        if name.is_empty() || name == b.names[item] {
            continue;
        }
        let key = by_name.get(&name).cloned().unwrap_or_else(|| format!("alias:{name}"));
        let node = b.node(&key, &alias);
        let credit = format!("{q} alias \"{alias}\"");
        b.edge(item, node, Relation::Synonym, credit.clone());
        b.edge(node, item, Relation::Synonym, credit);
        st.aliases += 1;
    }
    st.fetched = fetched_dates(cache);
    write(&b, out, &mut st)?;
    // English Wikipedia titles of the items (for search by title); missing in older caches.
    let mut links = BufWriter::new(File::create(format!("{}.sitelinks", out.display()))?);
    let mut titles: Vec<(String, String)> = read_dir_tsv(&cache.join(SITELINKS_DIR))?.into_iter().filter_map(|r| Some((r.first()?.clone(), r.get(1)?.clone()))).collect();
    titles.sort();
    titles.dedup_by(|a, b| a.0 == b.0);
    for (q, title) in titles.iter().filter(|(q, _)| b.at.contains_key(q) && !dropped.contains(q)) {
        writeln!(links, "{}\t{q}\t{}", concept_id(&format!("http://www.wikidata.org/entity/{q}")), title.replace(|c: char| c.is_control(), " "))?;
        st.sitelinks += 1;
    }
    links.flush()?;
    if let Some(path) = facts {
        let mut w = BufWriter::new(File::create(path)?);
        for ((from, to, r), credits) in &b.edges {
            writeln!(w, "{}\t{}\t{}\t{}", b.names[*from], Relation::from_id(*r).name(), b.names[*to], credits.join("; "))?;
        }
        w.flush()?;
    }
    Ok(st)
}

pub(crate) fn fetched_dates(cache: &Path) -> (String, String) {
    let text = fs::read_to_string(cache.join("manifest.tsv")).unwrap_or_default();
    let mut dates: Vec<&str> = text.lines().filter_map(|l| l.split('\t').nth(1)).collect();
    dates.sort_unstable();
    (dates.first().unwrap_or(&"unknown").to_string(), dates.last().unwrap_or(&"unknown").to_string())
}

fn write(b: &Builder, out: &Path, st: &mut CompileStats) -> io::Result<()> {
    let mut adj: Vec<Vec<(usize, u8, &Vec<String>)>> = vec![Vec::new(); b.keys.len()];
    for ((from, to, r), credits) in &b.edges {
        adj[*from].push((*to, *r, credits));
    }
    let (mut metas, mut edges, mut credits) = (Vec::new(), Vec::new(), BufWriter::new(File::create(format!("{}.edgecredits", out.display()))?));
    let weight_q15 = (WEIGHT * Q15_PER_WEIGHT).round() as i16;
    for (i, list) in adj.iter().enumerate() {
        let edge_start = u32::try_from(edges.len()).map_err(|_| io::Error::other("too many edges"))?;
        for (to, r, c) in list.iter().take(u16::MAX as usize) {
            let rel = Relation::from_id(*r);
            edges.push(SynapseEdge { target_idx: *to as u32, weight_q15, delay_ticks: 1, plasticity_flags: 0 }.with_relation(rel));
            *st.per_relation.entry(rel.name()).or_default() += 1;
            writeln!(credits, "{}", c.join("; "))?;
        }
        metas.push(NodeMeta {
            concept_id: concept_id(&format!("http://www.wikidata.org/entity/{}", b.keys[i])),
            edge_start,
            edge_len: list.len().min(u16::MAX as usize) as u16,
            flags: ReadOnlyBase as u16,
            base_potential: 0.10,
            base_salience_q16: RESTING_SALIENCE_Q16,
            plasticity_flags: 0,
            tag: 0,
            last_spike_tick: 0,
        });
    }
    credits.flush()?;
    let vectors: Vec<_> = b.names.iter().map(|n| encode_phrase_with_ngrams(n)).collect();
    write_hdc_file_with_flags(out, SUPERBLOCK_FLAG_READ_ONLY_BASE, &vectors, &metas, &edges)?;
    let mut names = BufWriter::new(File::create(format!("{}.names", out.display()))?);
    for ((m, n), l) in metas.iter().zip(&b.names).zip(&b.labels) {
        let clean = |s: &str| s.replace(|c: char| c.is_control(), " ");
        writeln!(names, "{}\t{}\t{}", m.concept_id, clean(n), clean(l))?;
    }
    names.flush()?;
    fs::write(
        format!("{}.source", out.display()),
        format!(
            "dataset = Wikidata\nlicense = CC0 1.0\nurl = https://www.wikidata.org/\nfetched = {} to {}\nendpoint = {}\nnote = IT and computing subset; each fact's item and statement ID is in the .edgecredits sidecar\n",
            st.fetched.0, st.fetched.1, crate::fetch::ENDPOINT
        ),
    )?;
    st.nodes = metas.len();
    st.edges = edges.len();
    Ok(())
}
