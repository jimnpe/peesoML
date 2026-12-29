//! `peeso-cli compile-pack --pack packs/it-basics --out it-basics.hdc`: a hand-written fact
//! pack (`facts.txt`, one `subject | Relation | object` per line) into its own removable image
//! with `.names`, `.source` (the pack's name from its first comment line) and `.edgecredits`
//! (file and line of each fact), and `.roles` (the pack's "# roles:" line, which says what the
//! facts are good for, else "definition"). Answers search it with `chat --pack <image>`.

use std::collections::{BTreeMap, HashMap};
use fs_err::{self as fs, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use codec_lang::encode_phrase_with_ngrams;
use answer::roles::Roles;
use storage_mmap::{NodeMeta, RESTING_SALIENCE_Q16, ReadOnlyBase, Relation, SUPERBLOCK_FLAG_READ_ONLY_BASE, SynapseEdge, write_hdc_file_with_flags};

pub const USAGE: &str = "  peeso-cli compile-pack --pack packs/it-basics --out it-basics.hdc   (then chat --pack it-basics.hdc)";

/// A pack fact weighs as much as one curated fact (a WordNet or Wikidata fact).
const WEIGHT: f32 = 2.0;

/// Node ids of a pack: FNV-1a of `pack:<name>`, never 0.
fn node_id(name: &str) -> u64 {
    let mut h = 0xCBF2_9CE4_8422_2325u64;
    for &b in format!("pack:{name}").as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01B3);
    }
    h.max(1)
}

fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Facts of a pack file: (subject, relation, object, line number). Bad lines are errors.
pub fn parse(text: &str) -> io::Result<Vec<(String, Relation, String, usize)>> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = l.split('|').map(str::trim).collect();
        let [s, r, o] = parts.as_slice() else { return Err(io::Error::other(format!("line {}: want `subject | Relation | object`", i + 1))) };
        let rel = Relation::from_name(r).filter(|r| *r != Relation::Untyped).ok_or_else(|| io::Error::other(format!("line {}: unknown relation {r}", i + 1)))?;
        out.push((norm(s), rel, norm(o), i + 1));
    }
    Ok(out)
}

pub fn run(args: &[String]) -> io::Result<()> {
    let get = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).map(PathBuf::from);
    let (Some(pack), Some(out)) = (get("--pack"), get("--out")) else { return Err(io::Error::other(format!("usage:\n{USAGE}"))) };
    let file = if pack.is_dir() { pack.join("facts.txt") } else { pack.clone() };
    let text = fs::read_to_string(&file)?;
    let name = text.lines().next().and_then(|l| l.strip_prefix('#')).map(|l| l.split(':').next().unwrap_or(l).trim().to_string()).unwrap_or_else(|| "fact pack".into());
    let n = compile(&text, &name, &file, &out)?;
    println!("{n} facts from {} (\"{name}\") -> {}", file.display(), out.display());
    Ok(())
}

/// Writes the image and its sidecars; returns the number of facts.
pub fn compile(text: &str, name: &str, file: &Path, out: &Path) -> io::Result<usize> {
    let facts = parse(text)?;
    // "# roles: meta phrase" says what the facts are good for; a pack without it defines.
    let roles = text.lines().find_map(|l| l.strip_prefix("# roles:")).map(str::trim);
    if let Some(r) = roles.filter(|r| Roles::parse(r).is_none()) {
        return Err(io::Error::other(format!("unknown roles: {r} (definition, description, detail or meta phrase)")));
    }
    // Written always, so that the pack keeps its roles however it is loaded.
    fs::write(format!("{}.roles", out.display()), format!("{}\n", roles.unwrap_or("definition")))?;
    let (mut ids, mut names): (HashMap<String, usize>, Vec<String>) = (HashMap::new(), Vec::new());
    let mut edges: BTreeMap<(usize, usize, u8), Vec<String>> = BTreeMap::new();
    for (s, r, o, line) in &facts {
        let mut node = |n: &str| *ids.entry(n.to_string()).or_insert_with(|| {
            names.push(n.to_string());
            names.len() - 1
        });
        let (a, b) = (node(s), node(o));
        edges.entry((a, b, r.id())).or_default().push(format!("{} line {line}", file.display()));
    }
    let mut adj: Vec<Vec<(usize, u8, &Vec<String>)>> = vec![Vec::new(); names.len()];
    for ((a, b, r), c) in &edges {
        adj[*a].push((*b, *r, c));
    }
    let (mut metas, mut flat) = (Vec::new(), Vec::new());
    let mut credits = BufWriter::new(File::create(format!("{}.edgecredits", out.display()))?);
    for (i, list) in adj.iter().enumerate() {
        let edge_start = flat.len() as u32;
        for (b, r, c) in list {
            flat.push(SynapseEdge { target_idx: *b as u32, weight_q15: (WEIGHT * 3_276.8).round() as i16, delay_ticks: 1, plasticity_flags: 0 }.with_relation(Relation::from_id(*r)));
            writeln!(credits, "{}", c.join("; "))?;
        }
        metas.push(NodeMeta { concept_id: node_id(&names[i]), edge_start, edge_len: list.len() as u16, flags: ReadOnlyBase as u16, base_potential: 0.10, base_salience_q16: RESTING_SALIENCE_Q16, plasticity_flags: 0, tag: 0, last_spike_tick: 0 });
    }
    credits.flush()?;
    let vectors: Vec<_> = names.iter().map(|n| encode_phrase_with_ngrams(n)).collect();
    write_hdc_file_with_flags(out, SUPERBLOCK_FLAG_READ_ONLY_BASE, &vectors, &metas, &flat)?;
    let mut nf = BufWriter::new(File::create(format!("{}.names", out.display()))?);
    for (m, n) in metas.iter().zip(&names) {
        writeln!(nf, "{}\t{n}", m.concept_id)?;
    }
    nf.flush()?;
    fs::write(format!("{}.source", out.display()), format!("dataset = {name}\nlicense = AGPL-3.0 (part of peesoML)\nnote = hand-written pack; each fact's file and line is in .edgecredits\n"))?;
    Ok(facts.len())
}
