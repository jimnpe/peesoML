//! A bounded slice of the dataset in a compact file: `<slice>.rows` (fixed 36-byte records:
//! drive u32, day i32, model u16, failure u8, present-bits u8, 6 readings u32) and
//! `<slice>.drives` (index, serial, model). Derived data, kept outside the repo.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use crate::{csv, day_number};

const RECORD: usize = 36;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rec {
    pub drive: u32,
    pub day: i32,
    pub model: u16,
    pub failure: bool,
    pub readings: [Option<u32>; 6],
}

impl Rec {
    fn bytes(&self) -> [u8; RECORD] {
        let mut b = [0u8; RECORD];
        b[0..4].copy_from_slice(&self.drive.to_le_bytes());
        b[4..8].copy_from_slice(&self.day.to_le_bytes());
        b[8..10].copy_from_slice(&self.model.to_le_bytes());
        b[10] = u8::from(self.failure);
        for (i, r) in self.readings.iter().enumerate() {
            b[11] |= u8::from(r.is_some()) << i;
            b[12 + 4 * i..16 + 4 * i].copy_from_slice(&r.unwrap_or(0).to_le_bytes());
        }
        b
    }

    fn from_bytes(b: &[u8; RECORD]) -> Self {
        let u32_at = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().expect("4 bytes"));
        let mut readings = [None; 6];
        for (i, r) in readings.iter_mut().enumerate() {
            *r = (b[11] & (1 << i) != 0).then(|| u32_at(12 + 4 * i));
        }
        Self { drive: u32_at(0), day: u32_at(4) as i32, model: u16::from_le_bytes([b[8], b[9]]), failure: b[10] != 0, readings }
    }
}

fn side(base: &Path, ext: &str) -> PathBuf {
    PathBuf::from(format!("{}.{ext}", base.display()))
}

pub struct SliceStats {
    pub rows: u64,
    pub skipped: u64,
    pub drives: usize,
    pub failures: u64,
}

/// Keeps the rows of `models` (exact model names) from a CSV stream.
pub fn write(input: impl BufRead, models: &[String], out: &Path) -> io::Result<SliceStats> {
    let mut reader = csv::Reader::default();
    let mut drives: HashMap<String, (u32, u16)> = HashMap::new();
    let mut order: Vec<(String, u16)> = Vec::new();
    let mut rows = BufWriter::new(File::create(side(out, "rows"))?);
    let mut st = SliceStats { rows: 0, skipped: 0, drives: 0, failures: 0 };
    for line in input.lines() {
        let line = line?;
        let Some(row) = reader.line(&line) else { continue };
        let Some(model) = models.iter().position(|m| m == row.model) else { continue };
        let Some(day) = day_number(row.date) else {
            st.skipped += 1;
            continue;
        };
        let next = drives.len() as u32;
        let (drive, _) = *drives.entry(row.serial.to_string()).or_insert_with(|| {
            order.push((row.serial.to_string(), model as u16));
            (next, model as u16)
        });
        rows.write_all(&Rec { drive, day, model: model as u16, failure: row.failure, readings: row.readings }.bytes())?;
        st.rows += 1;
        st.failures += u64::from(row.failure);
    }
    rows.flush()?;
    let mut d = BufWriter::new(File::create(side(out, "drives"))?);
    for (i, (serial, model)) in order.iter().enumerate() {
        writeln!(d, "{i}\t{serial}\t{}", models[*model as usize])?;
    }
    d.flush()?;
    std::fs::write(side(out, "models"), models.join("\n") + "\n")?;
    st.drives = order.len();
    Ok(st)
}

/// The slice's drives (serial, model index) and model names.
pub fn drives(base: &Path) -> io::Result<(Vec<String>, Vec<String>)> {
    let models: Vec<String> = std::fs::read_to_string(side(base, "models"))?.lines().map(str::to_string).collect();
    let serials = std::fs::read_to_string(side(base, "drives"))?.lines().filter_map(|l| l.split('\t').nth(1).map(str::to_string)).collect();
    Ok((serials, models))
}

/// Calls `f` for every record, in file order.
pub fn each(base: &Path, mut f: impl FnMut(&Rec)) -> io::Result<()> {
    let mut r = BufReader::with_capacity(1 << 20, File::open(side(base, "rows"))?);
    let mut b = [0u8; RECORD];
    loop {
        match r.read_exact(&mut b) {
            Ok(()) => f(&Rec::from_bytes(&b)),
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn record_round_trip() {
        let r = super::Rec { drive: 7, day: 19_400, model: 2, failure: true, readings: [Some(3), None, Some(0), None, None, Some(u32::MAX)] };
        assert_eq!(super::Rec::from_bytes(&r.bytes()), r);
    }
}
