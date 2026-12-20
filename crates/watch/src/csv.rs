//! Backblaze daily CSV rows, read as one stream of files: every file starts with a header
//! line, and columns are found by name (the schema changes between quarters).

use crate::READINGS;

pub struct Row<'a> {
    pub date: &'a str,
    pub serial: &'a str,
    pub model: &'a str,
    pub failure: bool,
    /// Raw values of [`READINGS`]; `None` when the drive doesn't report it.
    pub readings: [Option<u32>; 6],
}

#[derive(Default)]
pub struct Reader {
    /// Column of date, serial, model, failure, then each reading's raw value.
    cols: Option<[usize; 10]>,
}

impl Reader {
    /// Parses one line: a header updates the columns and gives `None`, as does a bad row.
    pub fn line<'a>(&mut self, line: &'a str) -> Option<Row<'a>> {
        let line = line.trim_end_matches(['\r', '\n']).trim_start_matches('\u{feff}');
        if line.starts_with("date,") {
            let names: Vec<&str> = line.split(',').collect();
            let at = |n: &str| names.iter().position(|c| *c == n);
            let mut cols = [usize::MAX; 10];
            for (i, n) in ["date", "serial_number", "model", "failure"].iter().enumerate() {
                cols[i] = at(n).unwrap_or(usize::MAX);
            }
            for (i, (id, _)) in READINGS.iter().enumerate() {
                cols[4 + i] = at(&format!("smart_{id}_raw")).unwrap_or(usize::MAX);
            }
            self.cols = Some(cols);
            return None;
        }
        let cols = self.cols?;
        let f: Vec<&str> = line.split(',').collect();
        let get = |i: usize| f.get(cols[i]).copied();
        let mut readings = [None; 6];
        for (i, r) in readings.iter_mut().enumerate() {
            // Raw values can be large counters; clamp into u32.
            *r = get(4 + i).filter(|v| !v.is_empty()).and_then(|v| v.parse::<f64>().ok()).map(|v| v.clamp(0.0, f64::from(u32::MAX)) as u32);
        }
        Some(Row { date: get(0)?, serial: get(1)?, model: get(2)?.trim(), failure: get(3)? == "1", readings })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn header_then_rows() {
        let mut r = super::Reader::default();
        assert!(r.line("date,serial_number,model,capacity_bytes,failure,smart_5_raw,smart_197_raw").is_none());
        let row = r.line("2023-01-02,ZA1,ST12000NM0008,1,1,8,").unwrap();
        assert_eq!((row.serial, row.model, row.failure), ("ZA1", "ST12000NM0008", true));
        assert_eq!(row.readings[0], Some(8));
        assert_eq!(row.readings[3], None);
        assert_eq!(row.readings[1], None);
    }
}
