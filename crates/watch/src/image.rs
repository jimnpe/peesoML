//! Writes the kept facts as a removable `watch.hdc` (one `Causes` edge per condition to
//! "drive failure within 30 days", labelled "observed" with its counts in `.edgecredits`),
//! `<image>.facts` (the same facts, machine-readable, with the alarm threshold, for
//! `peeso-cli watch drives`) and the full counts table as `watch.observed.tsv`.

use fs_err::{self as fs, File};
use std::io::{self, BufWriter, Write};
use std::path::Path;

use hdc_math::HyperVector10k;
use storage_mmap::{NodeMeta, RESTING_SALIENCE_Q16, ReadOnlyBase, Relation, SUPERBLOCK_FLAG_READ_ONLY_BASE, SynapseEdge, write_hdc_file_with_flags};

use crate::learn::{Learned, POOLED, name};
use crate::{HORIZON, READINGS};

pub const TARGET: &str = "drive failure within 30 days";

fn node_id(name: &str) -> u64 {
    let mut h = 0xCBF2_9CE4_8422_2325u64;
    for &b in format!("watch:{name}").as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01B3);
    }
    h.max(1)
}

/// One set of facts and the alarm threshold chosen for it on dev drives.
pub struct FactSet<'a> {
    pub learned: &'a Learned,
    pub threshold: f64,
}

/// `dataset` names the slice, e.g. "Backblaze Drive Stats 2023 Q1-Q4 (4 models, train drives)".
pub fn write(sets: &[FactSet], models: &[String], dataset: &str, out: &Path) -> io::Result<usize> {
    let p = |s: &str| format!("{}{s}", out.display());
    let mut names: Vec<String> = vec![TARGET.to_string()];
    let (mut metas, mut edges, mut vectors) = (Vec::new(), Vec::new(), Vec::new());
    let mut credits = BufWriter::new(File::create(p(".edgecredits"))?);
    let mut facts = BufWriter::new(File::create(p(".facts"))?);
    writeln!(facts, "# dataset\t{dataset}")?;
    writeln!(facts, "# model\treadings\trange\tdrive-days\tpositive days\tdrives\tfailed drives\trate\tlift\tthreshold")?;
    let meta = |id: u64, start: u32, len: u16| NodeMeta { concept_id: id, edge_start: start, edge_len: len, flags: ReadOnlyBase as u16, base_potential: 0.10, base_salience_q16: RESTING_SALIENCE_Q16, plasticity_flags: 0, tag: 0, last_spike_tick: 0 };
    // Node 0 is the target, with no outgoing edges.
    metas.push(meta(node_id(TARGET), 0, 0));
    vectors.push(HyperVector10k::from_label(&format!("watch:{TARGET}")));
    for set in sets {
        let l = set.learned;
        for (c, &rate) in &l.kept {
            let n = &l.counts[c];
            let cname = name(c, models);
            metas.push(meta(node_id(&cname), edges.len() as u32, 1));
            vectors.push(HyperVector10k::from_label(&format!("watch:{cname}")));
            // Weight: the observed rate in weight units (0.30 → 3.0), at least 0.1.
            let w = (rate * 10.0).clamp(0.1, 9.9);
            edges.push(SynapseEdge { target_idx: 0, weight_q15: (w * 3_276.8).round() as i16, delay_ticks: 1, plasticity_flags: 0 }.with_relation(Relation::Causes));
            writeln!(credits, "observed: {} of {} drive-days ({:.1}%) were within {HORIZON} days of a failure, on {} of {} drives; {:.1}x the base rate; train drives only", n.pos_days, n.days, 100.0 * rate, n.pos_drives, n.drives, l.lift(c))?;
            let model = if c.model == POOLED { "*".to_string() } else { models[c.model as usize].clone() };
            let ids: Vec<String> = READINGS.iter().enumerate().filter(|(i, _)| c.readings & (1 << i) != 0).map(|(_, (id, _))| id.to_string()).collect();
            writeln!(facts, "{model}\t{}\t{}\t{}\t{}\t{}\t{}\t{rate:.5}\t{:.2}\t{:.5}", ids.join(","), c.bin, n.days, n.pos_days, n.drives, n.pos_drives, l.lift(c), set.threshold)?;
            names.push(cname);
        }
    }
    credits.flush()?;
    facts.flush()?;
    write_hdc_file_with_flags(out, SUPERBLOCK_FLAG_READ_ONLY_BASE, &vectors, &metas, &edges)?;
    let mut nf = BufWriter::new(File::create(p(".names"))?);
    for (m, n) in metas.iter().zip(&names) {
        writeln!(nf, "{}\t{n}", m.concept_id)?;
    }
    nf.flush()?;
    fs::write(p(".source"), format!("dataset = {dataset}\nlicense = Backblaze Drive Stats terms: cite Backblaze as the source; the data itself may not be sold\nnote = facts are observed counts (how it knows: observed), not causes read or tested\n"))?;
    let mut t = BufWriter::new(File::create(out.with_extension("observed.tsv"))?);
    writeln!(t, "# condition\tdrive-days\tdays within {HORIZON} d of failure\trate\tdrives\tfailed drives\tlift\tkept")?;
    for set in sets {
        let l = set.learned;
        for (c, n) in &l.counts {
            writeln!(t, "{}\t{}\t{}\t{:.5}\t{}\t{}\t{:.2}\t{}", name(c, models), n.days, n.pos_days, n.rate(), n.drives, n.pos_drives, l.lift(c), l.kept.contains_key(c))?;
        }
    }
    t.flush()?;
    Ok(names.len() - 1)
}
