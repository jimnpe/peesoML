//! The Watching phase: which SMART readings come before a drive failure, learned by counting
//! over a bounded slice of the Backblaze Drive Stats dataset, stored as facts labelled
//! "observed" with their counts and the dataset's credit, and tested on held-out whole drives.
//! Fixed counting rules only (no neural network, no gradient descent).

pub mod csv;
pub mod eval;
pub mod image;
pub mod learn;
pub mod run;
pub mod slice;
pub mod smart;

/// The readings kept, in record order: (SMART id, plain name).
pub const READINGS: [(u16, &str); 6] = [
    (5, "reallocated sectors"),
    (187, "reported uncorrectable errors"),
    (188, "command timeouts"),
    (197, "current pending sectors"),
    (198, "offline uncorrectable sectors"),
    (199, "interface CRC errors"),
];

/// Days before a failure that count as "before the failure".
pub const HORIZON: i32 = 30;

/// Days since 1970-01-01 of a `YYYY-MM-DD` date.
pub fn day_number(date: &str) -> Option<i32> {
    let mut p = date.trim().splitn(3, '-');
    let (y, m, d): (i32, i32, i32) = (p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// Which held-out part a drive belongs to, by a fixed hash of its serial number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Train,
    Dev,
    Test,
}

pub fn part(serial: &str) -> Part {
    let mut h = 0xCBF2_9CE4_8422_2325u64;
    for &b in format!("watch-split-v1:{serial}").as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01B3);
    }
    match h % 100 {
        0..60 => Part::Train,
        60..80 => Part::Dev,
        _ => Part::Test,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn day_numbers() {
        assert_eq!(super::day_number("1970-01-01"), Some(0));
        assert_eq!(super::day_number("2023-01-01"), Some(19_358));
        assert_eq!(super::day_number("2023-03-01").unwrap() - super::day_number("2023-02-28").unwrap(), 1);
    }
}
