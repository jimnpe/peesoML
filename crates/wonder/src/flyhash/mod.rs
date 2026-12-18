//! FlyHash (Dasgupta, Stevens and Navlakha, Science 2017), as an experiment behind a switch.
//!
//! A fixed, seeded, sparse binary projection expands an input into many more units; each
//! unit sums only a few inputs. Winner-take-all then keeps the `active` strongest units
//! (ties broken by a seeded per-unit rank). Similar inputs share many active units, so an
//! inverted index on active units ([`index::FlyIndex`]) gives short candidate lists.
//!
//! No training and no weights: the projection is random and never changes. It is stored
//! (with its config) so every run is reproducible.

pub mod bench_vectors;
pub mod bench_words;
pub mod check;
pub mod config;
pub mod index;
pub mod vectors;
pub mod words;

use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;

use hdc_math::HyperVector10k;

pub use config::FlyConfig;

const MAGIC: &[u8; 8] = b"FLYPROJ1";

fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The fixed random projection: `outputs` units, each summing `inputs` distinct inputs.
#[derive(Clone, Debug, PartialEq)]
pub struct Projection {
    pub cfg: FlyConfig,
    pub input_dim: usize,
    /// `outputs × inputs` input indices, unit by unit.
    taps: Vec<u32>,
    /// Seeded tie-break rank of each unit (lower wins).
    rank: Vec<u32>,
    /// Units in rank order, for filling ties on dense inputs.
    order: Vec<u32>,
    /// For sparse inputs: input → units that read it (CSR).
    fan_start: Vec<u32>,
    fan: Vec<u32>,
}

impl Projection {
    pub fn new(cfg: FlyConfig, input_dim: usize) -> Self {
        let outputs = cfg.outputs(input_dim);
        let per = cfg.inputs.min(input_dim).max(1);
        let mut state = cfg.seed;
        let mut taps = Vec::with_capacity(outputs * per);
        for _ in 0..outputs {
            let start = taps.len();
            while taps.len() - start < per {
                let t = (splitmix(&mut state) % input_dim as u64) as u32;
                if !taps[start..].contains(&t) {
                    taps.push(t);
                }
            }
        }
        let mut order: Vec<u32> = (0..outputs as u32).collect();
        for i in (1..outputs).rev() {
            order.swap(i, (splitmix(&mut state) % (i as u64 + 1)) as usize);
        }
        Self::from_parts(cfg, input_dim, taps, order)
    }

    fn from_parts(cfg: FlyConfig, input_dim: usize, taps: Vec<u32>, order: Vec<u32>) -> Self {
        let mut rank = vec![0u32; order.len()];
        for (r, &u) in order.iter().enumerate() {
            rank[u as usize] = r as u32;
        }
        let per = taps.len() / order.len().max(1);
        let mut fan_start = vec![0u32; input_dim + 1];
        for &t in &taps {
            fan_start[t as usize + 1] += 1;
        }
        for i in 0..input_dim {
            fan_start[i + 1] += fan_start[i];
        }
        let mut fill = fan_start.clone();
        let mut fan = vec![0u32; taps.len()];
        for (u, chunk) in taps.chunks(per.max(1)).enumerate() {
            for &t in chunk {
                fan[fill[t as usize] as usize] = u as u32;
                fill[t as usize] += 1;
            }
        }
        Self { cfg, input_dim, taps, rank, order, fan_start, fan }
    }

    pub fn outputs(&self) -> usize {
        self.order.len()
    }

    /// Units kept active by winner-take-all.
    pub fn active(&self) -> usize {
        self.cfg.active(self.outputs())
    }

    fn per(&self) -> usize {
        self.taps.len() / self.outputs().max(1)
    }

    /// FlyHash code of a sparse non-negative input (`(input index, count)` pairs): the sorted
    /// active units. Units with zero activity are never active.
    pub fn code_sparse(&self, input: &[(u32, u32)]) -> Vec<u32> {
        let mut acc: Vec<(u32, u32)> = Vec::new(); // (unit, activity)
        let mut slot = std::collections::HashMap::<u32, usize>::new();
        for &(i, c) in input {
            let (a, b) = (self.fan_start[i as usize] as usize, self.fan_start[i as usize + 1] as usize);
            for &u in &self.fan[a..b] {
                let at = *slot.entry(u).or_insert_with(|| {
                    acc.push((u, 0));
                    acc.len() - 1
                });
                acc[at].1 += c;
            }
        }
        let k = self.active().min(acc.len());
        if k < acc.len() {
            let key = |&(u, v): &(u32, u32)| (std::cmp::Reverse(v), self.rank[u as usize]);
            acc.select_nth_unstable_by_key(k, key);
            acc.truncate(k);
        }
        let mut out: Vec<u32> = acc.into_iter().map(|(u, _)| u).collect();
        out.sort_unstable();
        out
    }

    /// FlyHash code of a dense binary hypervector (input dim 10,240): each unit counts its
    /// set input bits; the sorted active units.
    pub fn code_bits(&self, hv: &HyperVector10k) -> Vec<u32> {
        let per = self.per();
        let bit = |t: u32| ((hv.0[(t >> 6) as usize] >> (t & 63)) & 1) as u8;
        let values: Vec<u8> = self.taps.chunks(per).map(|c| c.iter().map(|&t| bit(t)).sum()).collect();
        let mut hist = vec![0usize; per + 1];
        for &v in &values {
            hist[v as usize] += 1;
        }
        let k = self.active();
        // Threshold t: every unit above t is active, ties at t fill the rest by rank.
        let (mut above, mut t) = (0usize, per);
        while t > 0 && above + hist[t] < k {
            above += hist[t];
            t -= 1;
        }
        if t == 0 {
            let mut out: Vec<u32> = (0..values.len() as u32).filter(|&u| values[u as usize] > 0).collect();
            out.sort_unstable();
            return out;
        }
        let mut ties = k - above;
        let mut out = Vec::with_capacity(k);
        for &u in &self.order {
            let v = values[u as usize] as usize;
            if v > t || (v == t && ties > 0) {
                ties -= usize::from(v == t);
                out.push(u);
            }
        }
        out.sort_unstable();
        out
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut f = io::BufWriter::new(fs::File::create(path)?);
        f.write_all(MAGIC)?;
        f.write_all(self.cfg.to_line().as_bytes())?;
        f.write_all(b"\n")?;
        for x in [self.input_dim as u64, self.outputs() as u64, self.per() as u64] {
            f.write_all(&x.to_le_bytes())?;
        }
        for x in self.taps.iter().chain(&self.order) {
            f.write_all(&x.to_le_bytes())?;
        }
        f.flush()
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        let mut bytes = Vec::new();
        fs::File::open(path)?.read_to_end(&mut bytes)?;
        let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {m}", path.display()));
        if bytes.len() < 8 || &bytes[..8] != MAGIC {
            return Err(bad("not a FlyHash projection"));
        }
        let nl = bytes[8..].iter().position(|&b| b == b'\n').ok_or_else(|| bad("no config line"))? + 8;
        let cfg = FlyConfig::from_line(std::str::from_utf8(&bytes[8..nl]).map_err(|_| bad("config"))?).map_err(|e| bad(&e))?;
        let mut at = nl + 1;
        let u64_at = |at: &mut usize| -> io::Result<u64> {
            let b = bytes.get(*at..*at + 8).ok_or_else(|| bad("truncated"))?;
            *at += 8;
            Ok(u64::from_le_bytes(b.try_into().unwrap()))
        };
        let (input_dim, outputs, per) = (u64_at(&mut at)? as usize, u64_at(&mut at)? as usize, u64_at(&mut at)? as usize);
        let words: Vec<u32> = bytes[at..].chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        if words.len() != outputs * per + outputs {
            return Err(bad("size does not match header"));
        }
        let (taps, order) = (words[..outputs * per].to_vec(), words[outputs * per..].to_vec());
        Ok(Self::from_parts(cfg, input_dim, taps, order))
    }

    /// Loads the stored projection when it matches `cfg` and `input_dim`, otherwise builds it
    /// from the seed and stores it.
    pub fn load_or_create(path: &Path, cfg: FlyConfig, input_dim: usize) -> io::Result<Self> {
        if let Ok(p) = Self::load(path)
            && p.cfg == cfg
            && p.input_dim == input_dim
        {
            return Ok(p);
        }
        let p = Self::new(cfg, input_dim);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        p.save(path)?;
        Ok(p)
    }
}

#[cfg(test)]
mod tests;
