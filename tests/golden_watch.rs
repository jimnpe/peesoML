//! The Watching phase on synthetic drives: failing drives show pending sectors (SMART 197) in
//! their last 20 days, everyone has random reallocated sectors (SMART 5). Counting on train
//! drives must find the SMART 197 fact, label it "observed" with its counts, and beat both
//! baselines on held-out drives.

use std::fmt::Write as _;
use std::io::Cursor;

use watch::eval::{self, Rule};
use watch::learn::{self, Labels};
use watch::{Part, slice};

fn csv() -> String {
    let mut s = String::new();
    let mut seed = 12_345u64;
    let mut rnd = |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    let drives: Vec<(String, &str, Option<u64>)> = (0..600).map(|i| (format!("SN{i:04}"), if i % 2 == 0 { "M1" } else { "M2" }, (rnd(8) == 0).then(|| 30 + rnd(80)))).collect();
    for day in 0..150u64 {
        let date = format!("2023-{:02}-{:02}", 1 + day / 28, 1 + day % 28);
        writeln!(s, "date,serial_number,model,capacity_bytes,failure,smart_5_raw,smart_197_raw").unwrap();
        for (serial, model, fail) in &drives {
            if fail.is_some_and(|f| day > f) {
                continue;
            }
            let pending = if fail.is_some_and(|f| f - day < 20) { 5 } else if rnd(500) == 0 { 1 } else { 0 };
            let realloc = if rnd(20) == 0 { rnd(40) } else { 0 };
            writeln!(s, "{date},{serial},{model},1,{},{realloc},{pending}", u8::from(*fail == Some(day))).unwrap();
        }
    }
    s
}

#[test]
fn pending_sectors_are_learned_and_beat_both_baselines() {
    let dir = std::env::temp_dir().join("peesoml_golden_watch");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let base = dir.join("slice");
    let st = slice::write(Cursor::new(csv()), &["M1".into(), "M2".into()], &base).unwrap();
    assert_eq!(st.drives, 600);
    let (_, models) = slice::drives(&base).unwrap();
    let labels = Labels::open(&base).unwrap();
    let spec = learn::Spec { train_models: vec![true; models.len()], pooled: false, merge: true };
    let l = learn::learn(&base, &labels, spec).unwrap();
    let kept: Vec<String> = l.kept.keys().map(|c| learn::name(c, &models)).collect();
    assert!(kept.iter().any(|k| k == "m1: current pending sectors (smart 197) 2-9"), "{kept:?}");
    assert!(!kept.iter().any(|k| k.contains("smart 5")), "noise must not be kept: {kept:?}");

    let image = dir.join("watch.hdc");
    let report = watch::run::run(&base, &image, "synthetic drives").unwrap();
    let credits = std::fs::read_to_string(dir.join("watch.hdc.edgecredits")).unwrap();
    assert!(credits.lines().all(|c| c.starts_with("observed: ")), "{credits}");
    assert!(std::fs::read_to_string(dir.join("watch.hdc.source")).unwrap().contains("dataset = synthetic drives"));
    assert!(report.contains("## Held-out results") && report.contains("## Leave one model out"));
    let facts = std::fs::read_to_string(dir.join("watch.hdc.facts")).unwrap();
    assert!(facts.lines().any(|l| l.starts_with("M1\t197\t2\t")), "{facts}");

    let dev = |r: &slice::Rec| labels.parts[r.drive as usize] == Part::Dev;
    let test_drives = |r: &slice::Rec| labels.parts[r.drive as usize] == Part::Test;
    let (learned, _) = eval::choose(&base, &labels, &l, dev, &eval::learned_candidates(&l)).unwrap();
    let (test, drives) = eval::score(&base, &labels, &l, test_drives, &[Rule::Never, Rule::Realloc(1), learned]).unwrap();
    assert_eq!(drives[0].flagged, 0);
    assert!(drives[2].precision().unwrap() > 0.8, "{drives:?}");
    // Pending sectors show up 20 days before each failure, so the first flag is ~19 days early.
    assert!((15.0..=20.0).contains(&drives[2].median_warning().unwrap()), "{drives:?}");
    assert_eq!(test[0].recall(), 0.0);
    assert!(test[2].f1() > 0.8 && test[2].f1() > test[1].f1() + 0.5, "{test:?}");
    let _ = std::fs::remove_dir_all(&dir);
}
