//! Neuron transition memory: small bundles ("neurons") that each hold the transitions of a
//! group of similar concepts.
//!
//! - A neuron stores `bind(key, next)` for its last `window` writes as vote totals, where `key`
//!   is a concept's atomic vector and `next` the IDF-weighted vector of the next paragraph's
//!   strongest concepts. Unbinding the neuron with a key reads that key's next paragraphs back.
//! - Every concept is routed to its `route` nearest neurons by similarity of its routing vector
//!   (random-indexing vector when available, so related concepts land together) to each
//!   neuron's centroid (the bundle of its members' routing vectors). Routing is computed once per
//!   concept; unseen concepts at prediction time are routed the same way without joining.
//! - Every `check_every` writes a neuron measures crosstalk: how close its readouts for its own
//!   newest keys are to noise (1 = indistinguishable from a random vector). Above
//!   `split_crosstalk` it splits: its members are sorted into two groups by similarity (two
//!   far-apart members as seeds, each member to the nearer seed) and each half is rebuilt from
//!   the stored transitions of its own keys.
//! - A neuron not written for `idle_pairs` pairs merges into its nearest neuron.
//! - Neurons never exceed `cap_percent` of the concepts (`cap`); there is no minimum.
//!
//! Only HDC operations and nearest-neighbour searches (one vector against the neurons, or
//! against one neuron's members); nothing is compared all against all. No gradients, no text.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use hdc_math::{HyperVector10k, WeightedBundle};
use storage_mmap::{NodeMeta, RESTING_SALIENCE_Q16, write_hdc_file_with_flags};

use super::evaluate::{Cleanup, vector_config};
use super::reservoir::Bag;
use crate::encode::idf::ConceptIdf;
use crate::encode::memory::{ConceptMemory, VectorKind};
use crate::encode::vector::paragraph_vector_with;

/// `concept_id` of neuron `i` in `wonder.hdc` is this plus `i`.
pub const NEURON_NODE_BASE: u64 = 0x574F_4E44_4E00_0000; // "WONDN"
const SIDECAR_MAGIC: &[u8; 8] = b"WONDNRN1";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NeuronConfig {
    /// Neurons at the start (lowered to the cap when the cap is smaller).
    pub start: usize,
    /// Neurons each concept is routed to.
    pub route: usize,
    /// Writes each neuron keeps (older ones are subtracted out).
    pub window: usize,
    /// Highest-IDF concepts of a paragraph used as keys.
    pub keys: usize,
    /// Highest-IDF concepts of the next paragraph stored per write.
    pub next: usize,
    /// Split when crosstalk is above this (0.94 = readouts 0.53 similar to what was stored).
    pub split_crosstalk: f32,
    pub check_every: u32,
    /// Merge a neuron that has not been written for this many pairs.
    pub idle_pairs: u64,
    pub merge_every: u64,
    /// Neurons may never exceed this percentage of the concepts.
    pub cap_percent: f64,
    /// Concepts read out of the cleaned-up prediction.
    pub readout: usize,
}

impl Default for NeuronConfig {
    fn default() -> Self {
        Self {
            start: 24,
            route: 3,
            window: 256,
            keys: 8,
            next: 16,
            split_crosstalk: 0.94,
            check_every: 32,
            idle_pairs: 20_000,
            merge_every: 1_000,
            cap_percent: 5.0,
            readout: 20,
        }
    }
}

/// What learning and prediction read: concept vectors, IDF, and the routing vector kind.
pub struct Ctx<'a> {
    pub concepts: &'a ConceptMemory,
    pub idf: &'a ConceptIdf,
    pub routing: VectorKind,
}

impl Ctx<'_> {
    fn atomic(&self, id: u64) -> Option<&HyperVector10k> {
        self.concepts.vector_of(id, VectorKind::Atomic)
    }
    fn routing_vec(&self, id: u64) -> Option<&HyperVector10k> {
        self.concepts.vector_of(id, self.routing).or_else(|| self.atomic(id))
    }
    fn next_vec(&self, ids: &[u64]) -> Option<HyperVector10k> {
        let bag: Bag = ids.iter().map(|&i| (i, 1)).collect();
        paragraph_vector_with(self.concepts, &bag, &vector_config(self.idf))
    }
}

/// The `n` concepts of `bag` with the highest IDF weight (ties: lower id), weight above zero.
pub fn top_by_idf(bag: &Bag, idf: &ConceptIdf, n: usize) -> Vec<u64> {
    let mut ids: Vec<(f32, u64)> = bag.iter().map(|c| (idf.weight(c.0), c.0)).filter(|c| c.0 > 0.0).collect();
    ids.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    ids.into_iter().take(n).map(|c| c.1).collect()
}

struct Entry {
    t: u64,
    key: u64,
    next: Vec<u64>,
}

fn entry_vector(ctx: &Ctx<'_>, e: &Entry) -> Option<HyperVector10k> {
    Some(ctx.atomic(e.key)?.bind(&ctx.next_vec(&e.next)?))
}

struct Neuron {
    centroid: Box<WeightedBundle>,
    memory: Box<WeightedBundle>,
    window: VecDeque<Entry>,
    members: Vec<u64>,
    writes: u32,
    last_used: u64,
    centroid_vec: Option<HyperVector10k>,
}

impl Neuron {
    fn empty(now: u64) -> Self {
        Self {
            centroid: Box::new(WeightedBundle::new()),
            memory: Box::new(WeightedBundle::new()),
            window: VecDeque::new(),
            members: Vec::new(),
            writes: 0,
            last_used: now,
            centroid_vec: None,
        }
    }

    /// A neuron rebuilt from its members and stored writes.
    fn rebuild(ctx: &Ctx<'_>, members: Vec<u64>, window: VecDeque<Entry>, now: u64) -> Self {
        let mut n = Self::empty(now);
        for &c in &members {
            if let Some(v) = ctx.routing_vec(c) {
                n.centroid.add(v, 1);
            }
        }
        for e in &window {
            if let Some(v) = entry_vector(ctx, e) {
                n.memory.add(&v, 1);
            }
        }
        n.members = members;
        n.window = window;
        n
    }

    fn centroid_vector(&mut self) -> HyperVector10k {
        *self.centroid_vec.get_or_insert_with(|| self.centroid.finish())
    }

    /// 1 when readouts of the newest keys look like noise, 0 when they are exact.
    fn crosstalk(&self, ctx: &Ctx<'_>) -> f32 {
        let mv = self.memory.finish();
        let (mut sum, mut n) = (0.0f32, 0u32);
        for e in self.window.iter().rev().take(16) {
            if let (Some(k), Some(nv)) = (ctx.atomic(e.key), ctx.next_vec(&e.next)) {
                sum += mv.bind(k).similarity(&nv);
                n += 1;
            }
        }
        if n == 0 {
            return 0.0;
        }
        1.0 - ((sum / n as f32 - 0.5) / 0.5).clamp(0.0, 1.0)
    }
}

/// Indices of the `r` centroids most similar to `v` (ties: lower index), skipping `exclude`.
fn nearest(centroids: &[HyperVector10k], v: &HyperVector10k, r: usize, exclude: Option<usize>) -> Vec<u32> {
    let mut scored: Vec<(u32, usize)> =
        centroids.iter().enumerate().filter(|(i, _)| Some(*i) != exclude).map(|(i, c)| (c.matching_bits(v), i)).collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().take(r).map(|(_, i)| i as u32).collect()
}

pub struct NeuronMemory {
    pub cfg: NeuronConfig,
    /// Most neurons allowed: `cap_percent` of the concepts.
    pub cap: usize,
    pub routing: VectorKind,
    neurons: Vec<Neuron>,
    routes: HashMap<u64, Vec<u32>>,
    pub pairs: u64,
    pub splits: u64,
    pub merges: u64,
    /// Most neurons there ever were at once.
    pub peak: usize,
}

impl NeuronMemory {
    pub fn new(cfg: NeuronConfig, concepts_total: usize, routing: VectorKind) -> Self {
        let cap = ((concepts_total as f64 * cfg.cap_percent / 100.0).floor() as usize).max(1);
        let start = cfg.start.min(cap).max(1);
        let neurons: Vec<Neuron> = (0..start as u64)
            .map(|i| {
                let mut n = Neuron::empty(0);
                n.centroid.add(&HyperVector10k::from_seed(0x4E55_524F_0000 + i), 1);
                n
            })
            .collect();
        Self { cfg, cap, routing, neurons, routes: HashMap::new(), pairs: 0, splits: 0, merges: 0, peak: start }
    }

    pub fn len(&self) -> usize {
        self.neurons.len()
    }

    pub fn is_empty(&self) -> bool {
        self.neurons.is_empty()
    }

    fn centroids(&mut self) -> Vec<HyperVector10k> {
        self.neurons.iter_mut().map(Neuron::centroid_vector).collect()
    }

    fn route(&mut self, ctx: &Ctx<'_>, k: u64) -> Vec<u32> {
        if let Some(r) = self.routes.get(&k) {
            return r.clone();
        }
        let Some(v) = ctx.routing_vec(k).copied() else { return Vec::new() };
        let r = nearest(&self.centroids(), &v, self.cfg.route, None);
        for &n in &r {
            let neuron = &mut self.neurons[n as usize];
            neuron.centroid.add(&v, 1);
            neuron.centroid_vec = None;
            neuron.members.push(k);
        }
        self.routes.insert(k, r.clone());
        r
    }

    /// Learns one pair of consecutive paragraphs.
    pub fn learn(&mut self, ctx: &Ctx<'_>, current: &Bag, next: &Bag) {
        self.pairs += 1;
        let next_ids = top_by_idf(next, ctx.idf, self.cfg.next);
        if let Some(nv) = ctx.next_vec(&next_ids) {
            for k in top_by_idf(current, ctx.idf, self.cfg.keys) {
                let Some(kv) = ctx.atomic(k).copied() else { continue };
                let bound = kv.bind(&nv);
                for n in self.route(ctx, k) {
                    self.write(ctx, n as usize, k, &next_ids, &bound);
                }
            }
        }
        if self.pairs.is_multiple_of(self.cfg.merge_every) {
            self.merge_idle(ctx);
        }
    }

    fn write(&mut self, ctx: &Ctx<'_>, n: usize, key: u64, next_ids: &[u64], bound: &HyperVector10k) {
        let (t, cfg) = (self.pairs, self.cfg);
        let room = self.neurons.len() < self.cap;
        let neuron = &mut self.neurons[n];
        neuron.memory.add(bound, 1);
        neuron.window.push_back(Entry { t, key, next: next_ids.to_vec() });
        let evicted = if neuron.window.len() > cfg.window { neuron.window.pop_front() } else { None };
        if let Some(v) = evicted.and_then(|old| entry_vector(ctx, &old)) {
            neuron.memory.add(&v, -1);
        }
        neuron.last_used = t;
        neuron.writes += 1;
        if neuron.writes.is_multiple_of(cfg.check_every)
            && room
            && neuron.window.len() >= cfg.window / 2
            && neuron.members.len() >= 2
            && neuron.crosstalk(ctx) > cfg.split_crosstalk
        {
            self.split(ctx, n);
        }
    }

    /// Sorts neuron `n`'s members into two groups by similarity and rebuilds each half.
    fn split(&mut self, ctx: &Ctx<'_>, n: usize) {
        let cv = self.neurons[n].centroid_vector();
        let rv: Vec<(u64, HyperVector10k)> =
            self.neurons[n].members.iter().filter_map(|&c| ctx.routing_vec(c).map(|v| (c, *v))).collect();
        if rv.len() < 2 {
            return;
        }
        // Seeds: the member least like the centroid, then the member least like that one.
        let a = rv.iter().min_by_key(|(c, v)| (v.matching_bits(&cv), *c)).copied().expect("two members");
        let b = rv.iter().filter(|x| x.0 != a.0).min_by_key(|(c, v)| (v.matching_bits(&a.1), *c)).copied().expect("two members");
        let in_b: HashSet<u64> = rv
            .iter()
            .filter(|(c, v)| *c == b.0 || (*c != a.0 && v.matching_bits(&b.1) > v.matching_bits(&a.1)))
            .map(|x| x.0)
            .collect();
        if in_b.is_empty() || in_b.len() >= self.neurons[n].members.len() {
            return;
        }
        let old = std::mem::replace(&mut self.neurons[n], Neuron::empty(self.pairs));
        let (mb, ma): (Vec<u64>, Vec<u64>) = old.members.into_iter().partition(|c| in_b.contains(c));
        let (wb, wa): (VecDeque<Entry>, VecDeque<Entry>) = old.window.into_iter().partition(|e| in_b.contains(&e.key));
        let child = self.neurons.len() as u32;
        for c in &mb {
            if let Some(r) = self.routes.get_mut(c) {
                for x in r.iter_mut().filter(|x| **x as usize == n) {
                    *x = child;
                }
            }
        }
        self.neurons[n] = Neuron::rebuild(ctx, ma, wa, self.pairs);
        self.neurons.push(Neuron::rebuild(ctx, mb, wb, self.pairs));
        self.splits += 1;
        self.peak = self.peak.max(self.neurons.len());
    }

    fn merge_idle(&mut self, ctx: &Ctx<'_>) {
        let mut i = self.neurons.len();
        while i > 0 {
            i -= 1;
            if self.neurons.len() <= 1 {
                break;
            }
            if self.pairs - self.neurons[i].last_used <= self.cfg.idle_pairs {
                continue;
            }
            let cv = self.neurons[i].centroid_vector();
            let j = nearest(&self.centroids(), &cv, 1, Some(i))[0] as usize;
            self.merge(ctx, i, j);
        }
    }

    /// Moves neuron `i` into neuron `j`, then removes `i`.
    fn merge(&mut self, ctx: &Ctx<'_>, i: usize, j: usize) {
        let gone = std::mem::replace(&mut self.neurons[i], Neuron::empty(self.pairs));
        let target = std::mem::replace(&mut self.neurons[j], Neuron::empty(self.pairs));
        let mut members = target.members;
        for c in gone.members {
            if let Some(r) = self.routes.get_mut(&c) {
                if r.contains(&(j as u32)) {
                    r.retain(|x| *x as usize != i);
                } else {
                    for x in r.iter_mut().filter(|x| **x as usize == i) {
                        *x = j as u32;
                    }
                    members.push(c);
                }
            }
        }
        let mut window: Vec<Entry> = target.window.into_iter().chain(gone.window).collect();
        window.sort_by_key(|e| e.t);
        let keep = window.len().saturating_sub(self.cfg.window);
        let window: VecDeque<Entry> = window.into_iter().skip(keep).collect();
        let mut merged = Neuron::rebuild(ctx, members, window, target.last_used);
        merged.writes = target.writes;
        self.neurons[j] = merged;
        // Remove i; the last neuron takes its index.
        let last = self.neurons.len() - 1;
        self.neurons.swap_remove(i);
        if i != last {
            for c in self.neurons[i].members.clone() {
                if let Some(r) = self.routes.get_mut(&c) {
                    for x in r.iter_mut().filter(|x| **x as usize == last) {
                        *x = i as u32;
                    }
                }
            }
        }
        self.merges += 1;
    }

    /// Bytes the neurons take while learning (vote totals, stored writes, routes).
    pub fn footprint_bytes(&self) -> usize {
        let per = 2 * HyperVector10k::BITS * 4;
        let writes: usize = self.neurons.iter().map(|n| n.window.iter().map(|e| 24 + 8 * e.next.len()).sum::<usize>()).sum();
        self.neurons.len() * per + writes + self.routes.len() * 32
    }

    /// The prediction-ready memory (thresholded vectors and routes).
    pub fn freeze(&mut self) -> Frozen {
        let centroids = self.centroids();
        let memories = self.neurons.iter().map(|n| n.memory.finish()).collect();
        Frozen { cfg: self.cfg, routing: self.routing, centroids, memories, routes: self.routes.clone() }
    }
}

/// Thresholded neurons: what prediction needs and what `wonder.hdc` holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Frozen {
    pub cfg: NeuronConfig,
    pub routing: VectorKind,
    pub centroids: Vec<HyperVector10k>,
    pub memories: Vec<HyperVector10k>,
    pub routes: HashMap<u64, Vec<u32>>,
}

impl Frozen {
    /// Next-paragraph concepts read out of the neurons for a paragraph, with scores (sum 1).
    pub fn transition_scores(&self, ctx: &Ctx<'_>, cleanup: &Cleanup<'_>, current: &Bag) -> Vec<(u64, f64)> {
        let mut acc = Box::new(WeightedBundle::new());
        for k in top_by_idf(current, ctx.idf, self.cfg.keys) {
            let Some(kv) = ctx.atomic(k) else { continue };
            let routed = match self.routes.get(&k) {
                Some(r) => r.clone(),
                None => match ctx.routing_vec(k) {
                    Some(v) => nearest(&self.centroids, v, self.cfg.route, None),
                    None => continue,
                },
            };
            let w = (ctx.idf.weight(k) * 100.0).round() as i32;
            for n in routed {
                acc.add(&self.memories[n as usize].bind(kv), w);
            }
        }
        if acc.operands() == 0 {
            return Vec::new();
        }
        let pv = acc.finish();
        let bits = HyperVector10k::BITS as f64;
        let scored: Vec<(u64, f64)> = cleanup
            .top_scored(&pv, self.cfg.readout)
            .into_iter()
            .map(|(id, m)| (id, (f64::from(m) / bits - 0.5).max(0.0)))
            .filter(|s| s.1 > 0.0)
            .collect();
        let total: f64 = scored.iter().map(|s| s.1).sum();
        scored.into_iter().map(|(id, s)| (id, s / total)).collect()
    }

    pub fn sidecar_path(overlay: &Path) -> PathBuf {
        PathBuf::from(format!("{}.neurons", overlay.display()))
    }

    /// Writes `overlay` (one node per neuron: its memory vector) and the sidecar (centroids,
    /// routes, settings), each through a temporary file and a rename.
    pub fn save(&self, overlay: &Path) -> io::Result<()> {
        let metas: Vec<NodeMeta> = (0..self.memories.len() as u64)
            .map(|i| NodeMeta {
                concept_id: NEURON_NODE_BASE + i,
                edge_start: 0,
                edge_len: 0,
                flags: 0,
                base_potential: 0.0,
                base_salience_q16: RESTING_SALIENCE_Q16,
                plasticity_flags: 0,
                tag: 0,
                last_spike_tick: 0,
            })
            .collect();
        let tmp = PathBuf::from(format!("{}.tmp", overlay.display()));
        write_hdc_file_with_flags(&tmp, 0, &self.memories, &metas, &[])?;
        fs::rename(&tmp, overlay)?;

        let c = &self.cfg;
        let mut out = Vec::new();
        out.extend_from_slice(SIDECAR_MAGIC);
        for v in [c.start, c.route, c.window, c.keys, c.next, c.readout] {
            out.extend_from_slice(&(v as u32).to_le_bytes());
        }
        out.extend_from_slice(&c.split_crosstalk.to_le_bytes());
        out.extend_from_slice(&c.check_every.to_le_bytes());
        out.extend_from_slice(&c.idle_pairs.to_le_bytes());
        out.extend_from_slice(&c.merge_every.to_le_bytes());
        out.extend_from_slice(&c.cap_percent.to_le_bytes());
        out.push(u8::from(self.routing == VectorKind::Indexed));
        out.extend_from_slice(&(self.centroids.len() as u32).to_le_bytes());
        for v in &self.centroids {
            for w in v.0 {
                out.extend_from_slice(&w.to_le_bytes());
            }
        }
        let mut keys: Vec<&u64> = self.routes.keys().collect();
        keys.sort_unstable();
        out.extend_from_slice(&(keys.len() as u64).to_le_bytes());
        for k in keys {
            let r = &self.routes[k];
            out.extend_from_slice(&k.to_le_bytes());
            out.push(r.len() as u8);
            for n in r {
                out.extend_from_slice(&n.to_le_bytes());
            }
        }
        let side = Self::sidecar_path(overlay);
        let tmp = PathBuf::from(format!("{}.tmp", side.display()));
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&out)?;
        f.sync_all()?;
        fs::rename(tmp, side)
    }

    pub fn load(overlay: &Path) -> io::Result<Self> {
        let image = storage_mmap::HdcMmap::open(overlay)?;
        let memories: Vec<HyperVector10k> = image.vectors().to_vec();
        let mut bytes = Vec::new();
        fs::File::open(Self::sidecar_path(overlay))?.read_to_end(&mut bytes)?;
        let bad = || io::Error::new(io::ErrorKind::InvalidData, "not a wonder neurons sidecar");
        let mut at = 0usize;
        let mut take = |n: usize| -> io::Result<&[u8]> {
            let s = bytes.get(at..at + n).ok_or_else(bad)?;
            at += n;
            Ok(s)
        };
        if take(8)? != SIDECAR_MAGIC {
            return Err(bad());
        }
        let mut u32s = [0usize; 6];
        for v in &mut u32s {
            *v = u32::from_le_bytes(take(4)?.try_into().expect("4")) as usize;
        }
        let split_crosstalk = f32::from_le_bytes(take(4)?.try_into().expect("4"));
        let check_every = u32::from_le_bytes(take(4)?.try_into().expect("4"));
        let idle_pairs = u64::from_le_bytes(take(8)?.try_into().expect("8"));
        let merge_every = u64::from_le_bytes(take(8)?.try_into().expect("8"));
        let cap_percent = f64::from_le_bytes(take(8)?.try_into().expect("8"));
        let routing = if take(1)?[0] == 1 { VectorKind::Indexed } else { VectorKind::Atomic };
        let n = u32::from_le_bytes(take(4)?.try_into().expect("4")) as usize;
        if n != memories.len() {
            return Err(bad());
        }
        let mut centroids = Vec::with_capacity(n);
        for _ in 0..n {
            let mut words = [0u64; HyperVector10k::WORDS];
            for w in &mut words {
                *w = u64::from_le_bytes(take(8)?.try_into().expect("8"));
            }
            centroids.push(HyperVector10k(words));
        }
        let count = u64::from_le_bytes(take(8)?.try_into().expect("8")) as usize;
        let mut routes = HashMap::with_capacity(count);
        for _ in 0..count {
            let k = u64::from_le_bytes(take(8)?.try_into().expect("8"));
            let len = take(1)?[0] as usize;
            let mut r = Vec::with_capacity(len);
            for _ in 0..len {
                let x = u32::from_le_bytes(take(4)?.try_into().expect("4"));
                if x as usize >= n {
                    return Err(bad());
                }
                r.push(x);
            }
            routes.insert(k, r);
        }
        let [start, route, window, keys, next, readout] = u32s;
        let cfg = NeuronConfig {
            start, route, window, keys, next, split_crosstalk, check_every, idle_pairs, merge_every, cap_percent, readout,
        };
        Ok(Self { cfg, routing, centroids, memories, routes })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode::memory::DEFAULT_FUZZY_THRESHOLD;
    use storage_mmap::{ReadOnlyBase, SUPERBLOCK_FLAG_READ_ONLY_BASE};

    fn image(dir: &Path, n: u64) -> ConceptMemory {
        let vectors: Vec<HyperVector10k> = (0..n).map(|i| HyperVector10k::from_seed(900 + i)).collect();
        let metas: Vec<NodeMeta> = (1..=n)
            .map(|id| NodeMeta {
                concept_id: id,
                edge_start: 0,
                edge_len: 0,
                flags: ReadOnlyBase as u16,
                base_potential: 0.1,
                base_salience_q16: RESTING_SALIENCE_Q16,
                plasticity_flags: 0,
                tag: 0,
                last_spike_tick: 0,
            })
            .collect();
        let path = dir.join("base.hdc");
        write_hdc_file_with_flags(&path, SUPERBLOCK_FLAG_READ_ONLY_BASE, &vectors, &metas, &[]).unwrap();
        ConceptMemory::open(&[path.as_path()], DEFAULT_FUZZY_THRESHOLD).unwrap()
    }

    #[test]
    fn splits_under_crosstalk_never_past_the_cap_and_merges_idle_neurons() {
        let dir = std::env::temp_dir().join(format!("wonder_neurons_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let concepts = image(&dir, 2000);
        let mut idf = ConceptIdf::default();
        for id in 1..=2000u64 {
            idf.add_paragraph(&[(id, 1)]);
        }
        let ctx = Ctx { concepts: &concepts, idf: &idf, routing: VectorKind::Atomic };
        let cfg = NeuronConfig { check_every: 4, idle_pairs: 300, merge_every: 50, ..NeuronConfig::default() };
        let small = NeuronMemory::new(cfg, 200, VectorKind::Atomic);
        assert_eq!((small.cap, small.len()), (10, 10)); // 5% of 200; the start of 24 is lowered to the cap
        let mut m = NeuronMemory::new(cfg, 1000, VectorKind::Atomic);
        assert_eq!((m.cap, m.len()), (50, 24)); // 5% of 1000
        let mut s = 7u64;
        let mut next = || {
            s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            1 + (s >> 33) % 2000
        };
        for _ in 0..1500 {
            let cur: Bag = (0..4).map(|_| (next(), 1)).collect();
            let nxt: Bag = (0..4).map(|_| (next(), 1)).collect();
            m.learn(&ctx, &cur, &nxt);
            assert!(m.len() <= m.cap);
        }
        assert!(m.splits > 0, "many distinct random transitions blur, so neurons split");
        // Now only concepts 1 and 2 are read: neurons that hold neither go idle and merge.
        let before = m.len();
        for _ in 0..1000 {
            m.learn(&ctx, &vec![(1, 1)], &vec![(2, 1)]);
        }
        assert!(m.merges > 0 && m.len() < before, "{} -> {}", before, m.len());
        // Every route points at a live neuron that lists the concept.
        for (c, r) in &m.routes {
            for &n in r {
                assert!(m.neurons[n as usize].members.contains(c));
            }
        }
        let frozen = m.freeze();
        let overlay = dir.join("wonder.hdc");
        frozen.save(&overlay).unwrap();
        assert_eq!(Frozen::load(&overlay).unwrap(), frozen);
        fs::remove_dir_all(dir).unwrap();
    }
}
