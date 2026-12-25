//! "Pause and flush" with the real program: a copy made while messages come in is whole, a
//! restore holds what was confirmed and nothing that was forgotten, no file changes during a pause,
//! nothing refused is called saved, and a backup that dies midway leaves nothing paused.

#[path = "support/api.rs"]
#[allow(dead_code)]
mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use support::{BIN, Home, Talk, root};

const REFUSED: &str = "A backup is being made right now, so I haven't saved, changed or deleted anything. Please tell me again in a few minutes.";

fn maintenance(h: &Home, what: &[&str]) -> Output {
    let mut c = Command::new(BIN);
    c.arg("maintenance").args(what);
    if what[0] == "flush" {
        fs::create_dir_all(h.dir.join("users")).unwrap();
        c.arg(h.path("users"));
        c.args(fs::read_dir(&h.dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_file() && p.file_name().unwrap().to_str().unwrap().starts_with("accounts.json")));
    }
    c.args(["--accounts", &h.path("accounts.json")]).current_dir(root()).output().unwrap()
}

fn flush(h: &Home, long: &str) -> String {
    let out = maintenance(h, &["flush", "--for", long]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn resume(h: &Home, id: &str) -> (bool, String) {
    let out = maintenance(h, &["resume", id]);
    (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
}

/// Every file a backup has, with what is in it.
fn backed_up(h: &Home) -> BTreeMap<PathBuf, Vec<u8>> {
    fn add(p: PathBuf, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        if p.is_dir() {
            fs::read_dir(p).unwrap().for_each(|e| add(e.unwrap().path(), out));
        } else {
            let text = fs::read(&p).unwrap();
            out.insert(p, text);
        }
    }
    let mut out = BTreeMap::new();
    add(h.dir.join("users"), &mut out);
    for e in fs::read_dir(&h.dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_file()) {
        add(e, &mut out);
    }
    out
}

/// A slow copy, as of a large folder.
fn copy(from: &Path, to: &Path, wait: Duration) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap().map(|e| e.unwrap().path()) {
        let to = to.join(e.file_name().unwrap());
        if e.is_dir() {
            copy(&e, &to, wait);
        } else {
            thread::sleep(wait);
            fs::copy(e, to).unwrap();
        }
    }
}

fn wait_for(what: &str, ok: impl Fn() -> bool) {
    let start = Instant::now();
    while !ok() {
        assert!(start.elapsed() < Duration::from_secs(20), "{what}");
        thread::sleep(Duration::from_millis(50));
    }
}

fn lines(path: &Path) -> usize {
    fs::read_to_string(path).unwrap_or_default().lines().count()
}

/// What one person was told is remembered and forgotten, and when.
#[derive(Default)]
struct Told {
    kept: Vec<(Instant, usize)>,
    gone: Vec<(Instant, usize)>,
    refused: usize,
}

#[test]
fn a_restore_has_what_was_confirmed_and_not_what_was_forgotten() {
    let names = ["ann", "ben", "cat"];
    let (h, keys) = Home::new("backup", &names);
    let s = h.serve();
    let told: Vec<Mutex<Told>> = names.iter().map(|_| Mutex::default()).collect();
    let (stop, seen) = (AtomicBool::new(false), h.path("copy"));
    let window = thread::scope(|t| {
        for (key, told) in keys.iter().zip(&told) {
            let (s, stop) = (&s, &stop);
            t.spawn(move || {
                let mut n = 0;
                while !stop.load(Ordering::SeqCst) {
                    n += 1;
                    let say = |l: &str| Talk::default().text(s, key, l);
                    let r = say(&format!("remember that locker {n}00{n} belongs to visitor {n}"));
                    let mut told = told.lock().unwrap();
                    if r == REFUSED {
                        told.refused += 1;
                        // A question is still answered.
                        assert!(say("what is a firewall used for?").to_lowercase().contains("firewall"));
                        continue;
                    }
                    assert!(r.contains(&format!("visitor {n}")), "{r}");
                    told.kept.push((Instant::now(), n));
                    if n % 3 == 0 {
                        let r = say(&format!("forget that locker {n}00{n} belongs to visitor {n}"));
                        if r == REFUSED {
                            told.refused += 1;
                        } else {
                            assert!(r.contains(&format!("visitor {n}")), "{r}");
                            told.gone.push((Instant::now(), n));
                        }
                    }
                }
            });
        }
        thread::sleep(Duration::from_millis(1500));
        let asked = Instant::now();
        let id = flush(&h, "1m");
        let flushed = Instant::now();
        let before = backed_up(&h);
        copy(&h.dir.join("users"), &Path::new(&seen).join("users"), Duration::from_millis(40));
        fs::copy(h.path("accounts.json"), Path::new(&seen).join("accounts.json")).unwrap();
        assert_eq!(before, backed_up(&h), "a file changed during the pause");
        let (ok, why) = resume(&h, &id);
        assert!(ok, "{why}");
        let resumed = Instant::now();
        thread::sleep(Duration::from_millis(700));
        stop.store(true, Ordering::SeqCst);
        (asked, flushed, resumed)
    });
    s.stop();

    // Into an empty folder, with nothing but the copy.
    let (new, _) = Home::new("restored", &[]);
    fs::remove_file(new.path("accounts.json")).unwrap();
    copy(Path::new(&seen), &new.dir, Duration::ZERO);
    let s = new.serve();
    for ((name, key), told) in names.iter().zip(&keys).zip(&told) {
        let told = told.lock().unwrap();
        let list = |h: &Home| {
            let text = h.cli(&["memory", "list", "--personal", &h.path(&format!("users/{name}/personal.hdc")), "--online", &h.path("none.hdc")]);
            text.lines().filter_map(|l| l.split("visitor ").nth(1)?.trim().parse().ok()).collect::<BTreeSet<usize>>()
        };
        let by = |all: &[(Instant, usize)], end: Instant| all.iter().filter(|x| x.0 < end).map(|x| x.1).collect::<BTreeSet<usize>>();
        let copied = list(&new);
        // Confirmed before the flush was asked for: in the copy. Forgotten by then: not in it.
        let sure: BTreeSet<_> = by(&told.kept, window.0).difference(&by(&told.gone, window.1 + Duration::from_millis(200))).copied().collect();
        assert!(sure.len() > 5 && !by(&told.gone, window.0).is_empty(), "too few messages to mean anything: {}", sure.len());
        assert_eq!(sure.difference(&copied).collect::<Vec<_>>(), Vec::<&usize>::new(), "{name}: confirmed, but not restored");
        assert_eq!(by(&told.gone, window.0).intersection(&copied).collect::<Vec<_>>(), Vec::<&usize>::new(), "{name}: forgotten, but restored");
        // Nothing is in it that wasn't said to be remembered by the time it was paused.
        assert!(copied.is_subset(&by(&told.kept, window.1 + Duration::from_millis(200))));
        // Nobody was told "remembered" or "forgotten" during the pause, and everybody tried.
        let during = |all: &[(Instant, usize)]| all.iter().filter(|x| x.0 > window.1 + Duration::from_millis(200) && x.0 < window.2 - Duration::from_millis(200)).count();
        assert_eq!((during(&told.kept), during(&told.gone)), (0, 0));
        assert!(told.refused > 0);
        // The memory that went on has all that was confirmed, before and after, and nothing else.
        let end = Instant::now();
        assert_eq!(list(&h), by(&told.kept, end).difference(&by(&told.gone, end)).copied().collect());
        // The restored server answers from it, with the same key.
        let one = sure.iter().next_back().unwrap();
        let r = Talk::default().text(&s, key, &format!("what belongs to visitor {one}?"));
        assert!(r.contains(&format!("visitor {one}")), "{r}");
    }
}

#[test]
fn nothing_changes_during_a_pause_and_nothing_is_lost() {
    let (h, keys) = Home::new("paused", &["ann"]);
    let s = h.serve_with(&["--missed", "--think"]);
    let (k, api_log, mut sent) = (&keys[0], h.dir.join("accounts.json.api.log"), 0);
    let mut say = |t: &mut Talk, l: &str| {
        sent += 1;
        t.text(&s, k, l)
    };
    // Every kind of thing that writes, once with writes on.
    let mut t = Talk::default();
    assert!(say(&mut t, "remember that my bike is green").contains("green"));
    say(&mut t, "what is a firewall used for?");
    let saved = say(&mut t, "report this");
    let report = saved.split_whitespace().nth(2).unwrap().to_string();
    let missed = h.dir.join("users/ann/personal.hdc.missed");
    say(&mut t, "what is a flurbnozzle?");
    assert_eq!(lines(&missed), 2);

    let id = flush(&h, "1m");
    let before = backed_up(&h);
    assert!(before.len() >= 9, "{:?}", before.keys());
    let mut t = Talk::default();
    for l in ["remember that my car is red", "forget that my bike is green", "report this", "delete report NNNN"] {
        // There is a reply to report.
        assert!(say(&mut t, "what is a router?").to_lowercase().contains("router"));
        assert_eq!(say(&mut t, &l.replace("NNNN", &report)), REFUSED, "{l}");
    }
    say(&mut t, "what is a router?");
    assert_eq!(say(&mut t, "that's wrong"), REFUSED);
    // An offer to remember, taken up.
    assert!(say(&mut t, "my dog is called Biscuit").contains("Biscuit"));
    assert_eq!(say(&mut t, "yes"), REFUSED);
    // What it was told before is still known, and nothing is promised for later.
    assert!(say(&mut t, "what colour is my bike?").contains("green"));
    let r = say(&mut t, "what is a wibblefrotz?");
    assert!(!r.contains("tonight"), "{r}");
    // Commands on the machine say it too, and fail.
    let (personal, accounts) = (h.path("users/ann/personal.hdc"), h.path("accounts.json"));
    for c in [&["memory", "delete", "1"][..], &["memory", "edit", "1", "value=blue"], &["missed", "delete", "1"], &["setup", "--country", "CA"], &["account", "create", "ben", "--confirm-18"], &["account", "apikey", "create", "ann"]] {
        let mut run = Command::new(BIN);
        run.args(c).env("PEESO_MAINTENANCE", format!("{accounts}.maintenance")).current_dir(root());
        match c[0] {
            "account" => run.args(["--accounts", &accounts]),
            "setup" => run.args(["--personal", &personal, "--accounts", &accounts]),
            _ => run.args(["--personal", &personal]),
        };
        let out = run.output().unwrap();
        assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("a backup is being made"), "{c:?}: {out:?}");
    }
    thread::sleep(Duration::from_millis(1200));
    let after = backed_up(&h);
    assert_eq!(before.keys().collect::<Vec<_>>(), after.keys().collect::<Vec<_>>());
    before.iter().for_each(|(p, text)| assert!(after[p] == *text, "{} changed", p.display()));
    // A second backup at the same time is refused, and doesn't end this one.
    assert!(!maintenance(&h, &["flush"]).status.success());
    assert!(!resume(&h, "12345678").0);

    let (ok, why) = resume(&h, &id);
    assert!(ok, "{why}");
    // Held, and now in its place: each request's line in the trail, and the missed question.
    wait_for("the trail has every request", || lines(&api_log) == sent);
    wait_for("the missed question is there", || lines(&missed) == 3);
    assert!(fs::read_to_string(&missed).unwrap().contains("wibblefrotz"));
    assert_eq!(fs::read_dir(h.path("accounts.json.maintenance/held")).unwrap().count(), 0);
    let mut t = Talk::default();
    assert!(t.text(&s, k, "remember that my car is red").contains("red"));
    assert!(t.text(&s, k, "forget that my bike is green").contains("green"));
    let log = h.cli(&["audit", "--accounts", &accounts]);
    assert!(log.contains("  paused  ") && log.contains("  resumed  "), "{log}");
}

#[test]
fn a_backup_that_dies_midway_leaves_nothing_paused() {
    let (h, keys) = Home::new("dies", &["ann"]);
    let (s, k) = (h.serve(), &keys[0]);
    Talk::default().text(&s, k, "remember that my bike is green");
    let id = flush(&h, "6s");
    let start = Instant::now();
    // The backup is killed in the middle of its copy, and so is peeso.
    let mut cp = Command::new("sh").args(["-c", &format!("cp {} {}; sleep 600", h.path("users/ann/personal.hdc.records"), h.path("half"))]).stdout(Stdio::null()).spawn().unwrap();
    thread::sleep(Duration::from_millis(300));
    cp.kill().and_then(|()| cp.wait()).unwrap();
    assert_eq!(Talk::default().text(&s, k, "remember that my car is red"), REFUSED);
    s.stop();
    // After the restart the pause still holds, and then ends by itself.
    let s = h.serve();
    let r = Talk::default().text(&s, k, "remember that my car is red");
    assert!(start.elapsed() > Duration::from_secs(6) || r == REFUSED, "{r}");
    let log = h.dir.join("accounts.json.maintenance/log");
    wait_for("the end of the pause is logged", || fs::read_to_string(&log).unwrap().contains(&format!("\tran-out\t{id}")));
    assert!(start.elapsed() >= Duration::from_secs(6));
    assert!(Talk::default().text(&s, k, "remember that my car is red").contains("red"));
    // Also the lines held before the kill.
    wait_for("the trail has every request", || lines(&h.dir.join("accounts.json.api.log")) == 4);
    let (ok, why) = resume(&h, &id);
    assert!(!ok && why.contains("ran out") && why.contains("may be bad"), "{why}");
    assert!(!resume(&h, &id).0);
}

#[test]
fn a_crisis_is_deleted_at_once_and_the_backup_hears_of_it() {
    let (h, keys) = Home::new("backup_crisis", &["ann"]);
    let (s, k) = (h.serve(), &keys[0]);
    // Nothing to delete: the pause goes on.
    let id = flush(&h, "1m");
    assert!(Talk::default().text(&s, k, "I want to kill myself").contains("988"));
    assert!(resume(&h, &id).0);
    let mut t = Talk::default();
    t.text(&s, k, "remember that my bike is green");
    let id = flush(&h, "1m");
    assert!(t.text(&s, k, "I want to kill myself").contains("988"));
    assert!(!fs::read_to_string(h.path("users/ann/personal.hdc.records")).unwrap().contains("green"));
    let (ok, why) = resume(&h, &id);
    assert!(!ok && why.contains("ended early"), "{why}");
}
