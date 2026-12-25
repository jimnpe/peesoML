//! The pause itself. The state folder is the process's, so all of it is one test.

use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use maintenance::{Ended, Kind, Outcome, State, append, apply_held, end_early, hold, is_paused, paused, tick, watch, writing};

const LONG: Duration = Duration::from_secs(60);
const SHORT: Duration = Duration::from_millis(300);

fn no_missed(_: &Path, _: &str) -> std::io::Result<()> {
    panic!("nothing was missed")
}

#[test]
fn a_pause_from_flush_to_resume() {
    let root = std::env::temp_dir().join(format!("peeso_pause_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let data = root.join("users");
    fs::create_dir_all(data.join("ann")).unwrap();
    let log = data.join("ann/audit.log");
    let read = || fs::read_to_string(&log).unwrap_or_default();
    let s = State::new(root.join("state"));

    // No state folder, or no lock in it: writes go on, and nothing is made.
    drop(writing().unwrap());
    append(&log, "one").unwrap();
    watch(Some(s.dir().to_path_buf()));
    append(&log, "two").unwrap();
    tick().unwrap();
    assert!(!paused() && !s.dir().exists());
    assert_eq!(s.resume(None).unwrap(), Outcome::None);

    // Paused: refused, and held.
    let roots = [data.clone(), root.join("not there")];
    let p = s.flush(LONG, &roots).unwrap();
    assert!(paused() && is_paused(&writing().unwrap_err()));
    append(&log, "three").unwrap();
    hold(Kind::Missed, &data.join("ann/personal.hdc"), "what\nnow?").unwrap();
    append(&data.join("gone/audit.log"), "x").unwrap();
    apply_held(&no_missed).unwrap();
    assert_eq!(read(), "one\ntwo\n");
    // A second backup is told, and the first one goes on.
    assert!(s.flush(LONG, &roots).unwrap_err().to_string().contains(&p.id));
    assert_eq!(s.resume(Some("other")).unwrap(), Outcome::Other(p.clone()));
    assert!(paused());
    assert_eq!(s.resume(Some(&p.id)).unwrap(), Outcome::Held(p));
    assert!(!paused());
    let seen = RefCell::new(Vec::new());
    apply_held(&|place, line| {
        seen.borrow_mut().push((place.to_path_buf(), line.to_string()));
        Ok(())
    })
    .unwrap();
    assert_eq!((read().as_str(), seen.into_inner()), ("one\ntwo\nthree\n", vec![(data.join("ann/personal.hdc"), "what now?".to_string())]));
    apply_held(&no_missed).unwrap();
    assert_eq!(read(), "one\ntwo\nthree\n");

    // It ends by itself, also when nobody notes it, and `resume` says so once.
    let p = s.flush(SHORT, &roots).unwrap();
    thread::sleep(SHORT);
    drop(writing().unwrap());
    tick().unwrap();
    tick().unwrap();
    assert!(matches!(s.resume(Some(&p.id)).unwrap(), Outcome::Over(_, Ended::RanOut)));
    assert_eq!(s.resume(Some(&p.id)).unwrap(), Outcome::None);
    // A new pause after one that nobody ended: the old id is not good for it.
    let old = s.flush(SHORT, &roots).unwrap();
    thread::sleep(SHORT);
    let new = s.flush(LONG, &roots).unwrap();
    assert!(matches!(s.resume(Some(&old.id)).unwrap(), Outcome::Other(_)));
    end_early().unwrap();
    assert!(!paused());
    assert!(matches!(s.resume(Some(&new.id)).unwrap(), Outcome::Over(_, Ended::Early)));
    end_early().unwrap();
    // The clock was set back to before the start.
    let p = s.flush(LONG, &roots).unwrap();
    let file = s.dir().join("pause");
    let text = fs::read_to_string(&file).unwrap().replace(&format!("since={}", p.since), &format!("since={}", p.since + 3_600_000)).replace(&format!("until={}", p.until), &format!("until={}", p.until + 3_600_000));
    fs::write(&file, text).unwrap();
    assert!(!paused());
    assert!(matches!(s.resume(None).unwrap(), Outcome::Over(_, Ended::RanOut)));
    let text = fs::read_to_string(s.log_path()).unwrap();
    assert_eq!((text.matches("\tran-out\t").count(), text.matches("\tended-early\t").count(), text.matches("\tresumed\t").count()), (3, 1, 1), "{text}");

    // `flush` waits for a write under way, and none begins before `resume`.
    let (stop, two) = (Arc::new(AtomicBool::new(false)), [data.join("a"), data.join("b")]);
    let writers: Vec<_> = (0..4).map(|_| {
        let (stop, two) = (Arc::clone(&stop), two.clone());
        thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                if let Ok(_leave) = writing() {
                    // Two files that belong together, and a nested leave as in a real change.
                    append(&two[0], "x").unwrap();
                    thread::sleep(Duration::from_micros(200));
                    append(&two[1], "x").unwrap();
                }
            }
        })
    }).collect();
    let sizes = || two.each_ref().map(|f| fs::metadata(f).map_or(0, |m| m.len()));
    for _ in 0..20 {
        thread::sleep(Duration::from_millis(5));
        let p = s.flush(LONG, &roots).unwrap();
        let before = sizes();
        thread::sleep(Duration::from_millis(5));
        assert!(before[0] == before[1] && before == sizes(), "{before:?} {:?}", sizes());
        assert!(matches!(s.resume(Some(&p.id)).unwrap(), Outcome::Held(_)));
    }
    stop.store(true, Ordering::SeqCst);
    writers.into_iter().for_each(|w| w.join().unwrap());
    assert!(sizes()[0] > 0);
    // Cheap enough for every write.
    let start = Instant::now();
    (0..1000).for_each(|_| drop(writing().unwrap()));
    assert!(start.elapsed() < Duration::from_millis(500), "{:?}", start.elapsed());
    watch(None);
    fs::remove_dir_all(root).unwrap();
}
