//! `watch drives` against a stand-in smartctl: it shows each command, says "check this drive"
//! for a matching reading at or above the threshold, "looks normal" otherwise, falls back to
//! pooled facts for an unknown model, and never says a drive will fail.

use std::os::unix::fs::PermissionsExt;

use watch::smart::{Facts, check};

const FACTS: &str = "# dataset\tBackblaze Drive Stats 2023 Q1-Q4 (4 models, train drives)
# model\treadings\trange\tdrive-days\tpositive days\tdrives\tfailed drives\trate\tlift\tthreshold
ST4000DM000\t197,198\t4\t1643\t907\t124\t106\t0.55200\t200.50\t0.09400
ST4000DM000\t5\t2\t26321\t566\t153\t48\t0.02200\t7.80\t0.09400
*\t197,198\t4\t5000\t2000\t300\t250\t0.40000\t150.00\t0.20000
";

fn attr(id: u32, raw: u64) -> String {
    format!(r#"{{"id":{id},"name":"a{id}","value":100,"worst":100,"thresh":0,"raw":{{"value":{raw},"string":"{raw}"}}}}"#)
}

fn disk(name: &str, model: &str, attrs: &[(u32, u64)]) -> String {
    let table: Vec<String> = attrs.iter().map(|&(i, v)| attr(i, v)).collect();
    format!(r#"{{"smartctl":{{"exit_status":0}},"device":{{"name":"/dev/{name}","type":"sat","protocol":"ATA"}},"model_name":"{model}","ata_smart_attributes":{{"revision":10,"table":[{}]}}}}"#, table.join(","))
}

#[test]
fn drives_are_checked_against_the_facts() {
    let dir = std::env::temp_dir().join("peesoml_golden_watch_drives");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("watch.hdc.facts"), FACTS).unwrap();
    for (n, json) in [
        ("sda", disk("sda", "ST4000DM000-1F2168", &[(5, 8), (197, 120), (198, 120), (9, 30_000)])),
        ("sdb", disk("sdb", "ST4000DM000-1F2168", &[(5, 3), (197, 0), (198, 0)])),
        ("sdc", disk("sdc", "WDC WD40EFRX-68N32N0", &[(5, 0), (197, 400), (198, 400)])),
        ("nvme0", r#"{"smartctl":{"exit_status":0},"device":{"name":"/dev/nvme0","type":"nvme","protocol":"NVMe"},"model_name":"Some NVMe SSD","nvme_smart_health_information_log":{"percentage_used":3}}"#.to_string()),
    ] {
        std::fs::write(dir.join(format!("{n}.json")), json).unwrap();
    }
    let scan = r#"{"devices":[{"name":"/dev/sda","type":"sat"},{"name":"/dev/sdb","type":"sat"},{"name":"/dev/sdc","type":"sat"},{"name":"/dev/nvme0","type":"nvme"}]}"#;
    std::fs::write(dir.join("scan.json"), scan).unwrap();
    let fake = dir.join("smartctl");
    std::fs::write(&fake, format!("#!/bin/sh\nfor a in \"$@\"; do last=$a; done\ncase \"$1\" in --scan) cat {d}/scan.json;; *) cat {d}/$(basename \"$last\").json;; esac\n", d = dir.display())).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();

    let facts = Facts::open(&dir.join("watch.hdc")).unwrap();
    let lines = check(fake.to_str().unwrap(), None, &facts).unwrap();
    assert_eq!(lines.len(), 4, "{lines:?}");
    assert_eq!(lines[0], "sda (ST4000DM000-1F2168): check this drive. current pending sectors (smart 197) and offline uncorrectable sectors (smart 198) 100+. In Backblaze Drive Stats 2023 Q1-Q4, 55% of drive-days like this came within 30 days of a failure (907 of 1643 drive-days, 124 drives).");
    // A matching fact below the threshold (2-9 reallocated sectors, 2.2%) is not an alarm.
    assert!(lines[1].starts_with("sdb (ST4000DM000-1F2168): looks normal."), "{}", lines[1]);
    assert!(lines[2].contains("check this drive") && lines[2].contains("for other drive models (this model is not in the data)"), "{}", lines[2]);
    assert!(lines[3].starts_with("nvme0 (Some NVMe SSD): no data for this kind of drive"), "{}", lines[3]);
    assert!(lines.iter().all(|l| !l.contains("will fail")));

    // Without pooled facts an unknown model gets "no data for this drive model".
    std::fs::write(dir.join("watch.hdc.facts"), FACTS.lines().filter(|l| !l.starts_with('*')).collect::<Vec<_>>().join("\n")).unwrap();
    let facts = Facts::open(&dir.join("watch.hdc")).unwrap();
    let lines = check(fake.to_str().unwrap(), Some("/dev/sdc"), &facts).unwrap();
    assert_eq!(lines, vec!["sdc (WDC WD40EFRX-68N32N0): no data for this drive model.".to_string()]);
    let _ = std::fs::remove_dir_all(&dir);
}
