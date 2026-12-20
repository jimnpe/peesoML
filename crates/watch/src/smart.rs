//! `peeso-cli watch drives`: checks this machine's disks against the observed facts.
//! It runs `smartctl --scan -j` and `smartctl -j -a <device>` (read-only: smartctl only reads
//! SMART data here), shows each command, and says "check this drive" when a reading matches a
//! fact at or above its alarm threshold, otherwise that the drive looks normal. It never
//! says a drive will fail.

use std::io;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

use crate::learn::{BINS, bin, readings_name};
use crate::{HORIZON, READINGS};

/// One fact from `<image>.facts`.
#[derive(Clone, Debug)]
pub struct Fact {
    /// Backblaze model name, or `*` for pooled facts that serve unknown models.
    pub model: String,
    pub readings: Vec<u16>,
    pub bin: u8,
    pub days: u64,
    pub pos_days: u64,
    pub drives: u64,
    pub rate: f64,
    pub threshold: f64,
}

pub struct Facts {
    pub dataset: String,
    pub facts: Vec<Fact>,
}

impl Facts {
    pub fn open(image: &Path) -> io::Result<Self> {
        let text = std::fs::read_to_string(format!("{}.facts", image.display()))?;
        let mut dataset = "Backblaze Drive Stats".to_string();
        let mut facts = Vec::new();
        for line in text.lines() {
            let c: Vec<&str> = line.split('\t').collect();
            if let Some(d) = line.strip_prefix("# dataset\t") {
                dataset = d.split(" (").next().unwrap_or(d).to_string();
                continue;
            }
            if line.starts_with('#') || c.len() < 10 {
                continue;
            }
            let num = |i: usize| c[i].parse::<f64>().unwrap_or(0.0);
            facts.push(Fact {
                model: c[0].to_string(),
                readings: c[1].split(',').filter_map(|x| x.parse().ok()).collect(),
                bin: c[2].parse().unwrap_or(0),
                days: num(3) as u64,
                pos_days: num(4) as u64,
                drives: num(5) as u64,
                rate: num(7),
                threshold: num(9),
            });
        }
        Ok(Self { dataset, facts })
    }

    /// Do facts exist for this exact drive model (a smartctl model such as
    /// "ST4000DM000-1F2168" matches "ST4000DM000")?
    fn model_facts(&self, device_model: &str) -> Option<&str> {
        let dm = device_model.to_uppercase();
        self.facts.iter().map(|f| f.model.as_str()).filter(|m| *m != "*").find(|m| m.split_whitespace().last().is_some_and(|last| dm.contains(&last.to_uppercase())))
    }
}

/// A disk as smartctl reports it.
pub struct Disk {
    pub name: String,
    pub model: String,
    /// Raw values of [`READINGS`] when the drive reports them (ATA drives only).
    pub readings: [Option<u32>; 6],
    pub ata: bool,
}

pub fn parse(json: &Value) -> Disk {
    let name = json["device"]["name"].as_str().unwrap_or("?").trim_start_matches("/dev/").to_string();
    let model = json["model_name"].as_str().or_else(|| json["model_family"].as_str()).unwrap_or("unknown model").trim().to_string();
    let table = json["ata_smart_attributes"]["table"].as_array();
    let mut readings = [None; 6];
    for a in table.into_iter().flatten() {
        if let Some(i) = READINGS.iter().position(|(id, _)| Some(u64::from(*id)) == a["id"].as_u64()) {
            readings[i] = a["raw"]["value"].as_u64().map(|v| v.min(u64::from(u32::MAX)) as u32);
        }
    }
    Disk { name, model, readings, ata: table.is_some() }
}

/// The verdict line for one disk.
pub fn verdict(d: &Disk, facts: &Facts) -> String {
    let head = format!("{} ({})", d.name, d.model);
    if !d.ata {
        return format!("{head}: no data for this kind of drive (no ATA SMART attributes; the facts come from ATA hard drives).");
    }
    let (pool, note) = match facts.model_facts(&d.model) {
        Some(m) => (m.to_string(), String::new()),
        None if facts.facts.iter().any(|f| f.model == "*") => ("*".to_string(), " for other drive models (this model is not in the data)".to_string()),
        None => return format!("{head}: no data for this drive model."),
    };
    let value = |f: &Fact| f.readings.iter().filter_map(|id| READINGS.iter().position(|(r, _)| r == id)).filter_map(|i| d.readings[i]).max();
    let hit = facts.facts.iter().filter(|f| f.model == pool && value(f).is_some_and(|v| bin(v) == f.bin)).max_by(|a, b| a.rate.total_cmp(&b.rate));
    match hit {
        Some(f) if f.rate >= f.threshold => {
            let mask = READINGS.iter().enumerate().filter(|(_, (id, _))| f.readings.contains(id)).fold(0u8, |m, (i, _)| m | (1 << i));
            format!(
                "{head}: check this drive. {} {}. In {}{note}, {:.0}% of drive-days like this came within {HORIZON} days of a failure ({} of {} drive-days, {} drives).",
                readings_name(mask), BINS[f.bin as usize], facts.dataset, 100.0 * f.rate, f.pos_days, f.days, f.drives
            )
        }
        _ => format!("{head}: looks normal. None of its readings matches a pattern seen before failures in {}{note}.", facts.dataset),
    }
}

/// Runs smartctl with `args`, printing the command first; returns its JSON (smartctl's exit
/// status is a bit mask that is often non-zero for healthy drives, so it is not an error).
pub fn smartctl(bin: &str, args: &[&str]) -> io::Result<Value> {
    println!("ran: {bin} {}", args.join(" "));
    let out = Command::new(bin).args(args).output().map_err(|e| io::Error::new(e.kind(), format!("{bin}: {e} (install smartmontools)")))?;
    serde_json::from_slice(&out.stdout).map_err(|e| io::Error::other(format!("{bin} gave no JSON: {e}")))
}

/// Every disk `smartctl --scan` finds (or just `device`), checked against the facts.
pub fn check(bin: &str, device: Option<&str>, facts: &Facts) -> io::Result<Vec<String>> {
    let devices: Vec<(String, Option<String>)> = match device {
        Some(d) => vec![(d.to_string(), None)],
        None => smartctl(bin, &["--scan", "-j"])?["devices"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|d| Some((d["name"].as_str()?.to_string(), d["type"].as_str().map(str::to_string))))
            .collect(),
    };
    let mut lines = Vec::new();
    if devices.is_empty() {
        lines.push("No disks found (smartctl --scan listed none; it may need root).".to_string());
    }
    for (dev, kind) in devices {
        let mut args = vec!["-j", "-a"];
        if let Some(k) = &kind {
            args.extend(["-d", k.as_str()]);
        }
        args.push(&dev);
        let json = smartctl(bin, &args)?;
        if let Some(msg) = json["smartctl"]["messages"].as_array().and_then(|m| m.iter().find(|x| x["severity"] == "error")) {
            lines.push(format!("{}: smartctl could not read it ({})", dev.trim_start_matches("/dev/"), msg["string"].as_str().unwrap_or("error")));
            continue;
        }
        lines.push(verdict(&parse(&json), facts));
    }
    Ok(lines)
}
