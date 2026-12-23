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
        .arg("--templates").arg(repo("data/answer.lang")).arg("--personal").arg(personal).args(extra)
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
