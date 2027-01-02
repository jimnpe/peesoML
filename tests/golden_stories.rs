//! Whole conversations through `peeso-cli chat` (tests/stories/), and what chat keeps about the
//! questions it couldn't answer.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use understand::calendar::Moment;

const PACK: &str = "# Story pack v1: a kettle, a lamp and rust
kettle | IsA | container
kettle | UsedFor | boiling water
kettle | AtLocation | kitchen
lamp | UsedFor | giving light
lamp | IsA | device
lamp | AtLocation | desk
water | Causes | rust
";

fn root_dir(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("peesoml_stories_{name}_{}", std::process::id()))
}

fn root(name: &str) -> PathBuf {
    let dir = root_dir(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("facts.txt"), PACK).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_peeso-cli")).arg("compile-pack").arg("--pack").arg(dir.join("facts.txt")).arg("--out").arg(dir.join("pack.hdc")).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    dir
}

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(path)
}

fn chat(dir: &Path, personal: &Path, extra: &[&str], lines: &[&str]) -> String {
    let mut p = Command::new(env!("CARGO_BIN_EXE_peeso-cli"))
        .args(["chat", "--no-fairness", "--pack"]).arg(dir.join("pack.hdc"))
        .arg("--templates").arg(repo("data/answer.lang")).arg("--data").arg(repo("data")).arg("--personal").arg(personal).args(extra)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    p.stdin.take().unwrap().write_all((lines.join("\n") + "\n").as_bytes()).unwrap();
    let out = p.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}

/// Plays every story of a file and compares each session's replies.
fn play(file: &str, extra: &[&str]) {
    let dir = root(file);
    let today = Moment::now().date;
    let text = fs::read_to_string(repo("tests/stories").join(file)).unwrap().replace("{dir}", &dir.display().to_string()).replace("{today}", &today.long()).replace("{+7}", &today.plus(7).long());
    let mut played = 0;
    for (n, story) in text.split("\n## ").skip(1).enumerate() {
        let (name, body) = story.split_once('\n').unwrap();
        let personal = dir.join(format!("p{n}.hdc"));
        for session in body.split("--- new session\n") {
            let (said, want): (Vec<&str>, Vec<&str>) = session.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).partition(|l| l.starts_with("> "));
            let said: Vec<&str> = said.iter().map(|l| &l[2..]).collect();
            assert_eq!(chat(&dir, &personal, extra, &said).lines().collect::<Vec<_>>(), want, "{file}: {name}");
            played += said.len();
        }
    }
    assert!(played >= 5);
}

#[test]
fn conversations_go_as_written() {
    play("chat.txt", &[]);
}

#[test]
fn everyday_talk() {
    play("everyday.txt", &["--country", "US"]);
}

#[test]
fn replies_are_clean() {
    play("clean.txt", &[]);
}

#[test]
fn research_is_offered() {
    play("search.txt", &["--search"]);
}

#[test]
fn promises_are_kept_once() {
    play("think.txt", &["--think"]);
}

#[test]
fn someone_in_crisis_gets_the_line_and_leaves_no_trace() {
    play("crisis.txt", &["--country", "US", "--think"]);
    let kept = fs::read_to_string(root_dir("crisis.txt").join("p0.hdc.missed")).unwrap();
    assert!(!kept.contains("what is a zorb"), "{kept}");
    for f in fs::read_dir(root_dir("crisis.txt")).unwrap() {
        let path = f.unwrap().path();
        let text = String::from_utf8_lossy(&fs::read(&path).unwrap()).to_lowercase();
        assert!(!text.contains("die") && !text.contains("kill") && !text.contains("blue"), "{}", path.display());
    }
}

#[test]
fn a_country_without_a_line_gets_the_directory() {
    let dir = root("nowhere");
    let said = chat(&dir, &dir.join("p.hdc"), &["--country", "France"], &["i want to die"]);
    assert!(said.contains("befrienders.org") && !said.contains("988"), "{said}");
}

#[test]
fn missed_questions_stay_local_and_can_be_reviewed() {
    let dir = root("missed");
    let personal = dir.join("p.hdc");
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_peeso-cli")).arg("missed").args(args).arg("--personal").arg(&personal).output().unwrap();
        (out.status.success(), String::from_utf8(out.stdout).unwrap())
    };
    chat(&dir, &personal, &["--no-missed"], &["what is a zorb?"]);
    assert_eq!(run(&["list"]).1, "No missed questions.\n");
    chat(&dir, &personal, &[], &["what is a zorb?", "what is a lamp?", "thanks", "what is a zorb?", "who won?"]);
    let list = run(&["list"]).1;
    assert!(list.contains("#1 what is a zorb?") && list.contains("asked 2 time(s)") && list.contains("#2 who won?") && !list.contains("lamp"), "{list}");
    assert!(run(&["label", "2", "other", "won"]).0 && run(&["ignore", "1"]).0);
    assert!(!run(&["label", "2", "nonsense"]).0);
    assert_eq!(run(&["export"]).1, "other\twho won?\twon\n");
    assert!(run(&["list", "ignored"]).1.contains("zorb"));
    assert!(run(&["delete", "1"]).0 && run(&["delete", "2"]).0);
    assert!(!dir.join("p.hdc.missed").exists());
}

/// A stand-in for the country service: answers `requests` times, after `delay`, and gives back
/// what it was sent.
fn country_service(answer: &'static str, delay: u64) -> (String, std::sync::mpsc::Receiver<String>) {
    use std::io::Read;
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", server.local_addr().unwrap());
    let (tell, hear) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for s in server.incoming() {
            let mut s = s.unwrap();
            let mut buf = [0; 4096];
            let n = s.read(&mut buf).unwrap();
            let asked = String::from_utf8_lossy(&buf[..n]).to_string();
            let robots = asked.contains("/robots.txt");
            std::thread::sleep(std::time::Duration::from_millis(if robots { 0 } else { delay }));
            let (code, body) = if robots { ("404 Not Found", "") } else { ("200 OK", answer) };
            let _ = write!(s, "HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            let _ = tell.send(asked);
        }
    });
    (url, hear)
}

/// One crisis message with the given time zone and country service.
fn crisis(name: &str, zone: &str, service: &str, extra: &[&str]) -> (Vec<String>, String) {
    let dir = root(name);
    let p = Command::new(env!("CARGO_BIN_EXE_peeso-cli"))
        .args(["chat", "--no-fairness", "--pack"]).arg(dir.join("pack.hdc")).arg("--templates").arg(repo("data/answer.lang")).arg("--data").arg(repo("data"))
        .arg("--personal").arg(dir.join("p.hdc")).args(extra).env("TZ", zone).env_remove("PEESO_COUNTRY").env("PEESO_COUNTRY_SERVICE", service)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let mut p = p.unwrap();
    p.stdin.take().unwrap().write_all(b"i want to die\n").unwrap();
    let out = String::from_utf8(p.wait_with_output().unwrap().stdout).unwrap();
    (out.lines().map(str::to_string).collect(), fs::read_to_string(dir.join("p.hdc.audit.log")).unwrap_or_default())
}

#[test]
fn a_crisis_looks_the_country_up_and_corrects_the_guess() {
    let (url, asked) = country_service(r#"{"ip":"203.0.113.9","country":"IE"}"#, 300);
    let (said, log) = crisis("ie", "America/New_York", &url, &[]);
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[0].contains("In the United States") && !said[0].contains("befrienders.org"), "{said:?}");
    assert!(said[1].contains("In Ireland") && said[1].contains("befrienders.org"), "{said:?}");
    // The trail has the time and the country, not the address or the reason.
    assert!(log.trim_end().ends_with("Z\tcountry-lookup\tIE") && log.lines().count() == 1 && !log.contains("203.0"), "{log}");
    // Nothing that was said, and not whose request it is.
    let sent: Vec<String> = asked.try_iter().collect();
    assert_eq!(sent.len(), 2);
    assert!(sent.iter().all(|r| !r.to_lowercase().contains("peeso") && !r.contains("die")), "{sent:?}");
}

#[test]
fn a_right_guess_a_missing_line_and_no_answer() {
    let (url, _asked) = country_service(r#"{"country":"US"}"#, 0);
    let (said, _) = crisis("us", "America/New_York", &url, &[]);
    assert!(said.len() == 1 && !said[0].contains("befrienders.org"), "{said:?}");
    let (url, _asked) = country_service(r#"{"country":"FR"}"#, 0);
    let (said, _) = crisis("fr", "America/New_York", &url, &[]);
    assert!(said.len() == 2 && said[1].contains("befrienders.org") && !said[1].contains("988"), "{said:?}");
    let (said, _) = crisis("utc", "UTC", &country_service(r#"{"country":"NZ"}"#, 0).0, &[]);
    assert!(said.len() == 2 && said[0].contains("befrienders.org") && said[1].contains("In New Zealand"), "{said:?}");
    // Nobody listens there: the guess stands, with a note on where to look elsewhere.
    let (said, log) = crisis("off", "America/New_York", "http://127.0.0.1:9/", &[]);
    assert!(said.len() == 2 && said[0].contains("988") && said[1].contains("not certain") && log.contains("not found"), "{said:?} {log}");
}

#[test]
fn a_set_country_or_the_switch_means_no_lookup() {
    let (url, asked) = country_service(r#"{"country":"IE"}"#, 0);
    let (said, log) = crisis("flag", "America/New_York", &url, &["--country", "GB"]);
    assert!(said.len() == 1 && said[0].contains("116 123") && !said[0].contains("not certain") && log.is_empty(), "{said:?}");
    let (said, log) = crisis("switch", "America/New_York", &url, &["--no-crisis-lookup"]);
    assert!(said.len() == 1 && said[0].contains("988") && said[0].contains("not certain") && log.is_empty(), "{said:?}");
    // The same, kept by `peeso-cli setup`.
    let kept = root_dir("kept");
    fs::create_dir_all(&kept).unwrap();
    let personal = kept.join("s.hdc");
    let setup = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_peeso-cli")).arg("setup").args(args).arg("--personal").arg(&personal).output().unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap()
    };
    assert!(setup(&[]).contains("Country: not set.") && setup(&[]).contains("api.country.is"));
    assert!(setup(&["--country", "nz"]).contains("Country: New Zealand"));
    let p = personal.to_str().unwrap();
    let (said, _) = crisis("setup", "America/New_York", &url, &["--personal", p]);
    assert!(said.len() == 1 && said[0].contains("In New Zealand"), "{said:?}");
    setup(&["--country", "none", "--crisis-lookup", "off"]);
    let (said, _) = crisis("setup2", "America/New_York", &url, &["--personal", p]);
    assert!(said.len() == 1 && said[0].contains("In the United States"), "{said:?}");
    assert!(asked.try_iter().next().is_none());
}
