//! "Report this", with the real program over a real connection: the right messages and the right
//! reply, also in an older chat; nobody else's reports; no secrets and no memories that weren't
//! in the chat; and no chat text on disk without a report.

#[path = "support/api.rs"]
#[allow(dead_code)]
mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use support::{BIN, Home, Talk, root};

/// Every file below a folder, with its text.
fn files(dir: &Path) -> Vec<(PathBuf, String)> {
    let Ok(all) = fs::read_dir(dir) else { return Vec::new() };
    all.map(|e| e.unwrap().path()).flat_map(|p| if p.is_dir() { files(&p) } else { vec![(p.clone(), String::from_utf8_lossy(&fs::read(&p).unwrap()).into_owned())] }).collect()
}

fn reports(h: &Home, account: &str) -> Vec<(PathBuf, String)> {
    files(&h.dir.join("users").join(account).join("reports"))
}

/// The id in "Saved report 7f3a with …".
fn id(reply: &str) -> String {
    reply.split_whitespace().skip_while(|w| !w.eq_ignore_ascii_case("report")).nth(1).unwrap_or_else(|| panic!("no report: {reply}")).to_string()
}

#[test]
fn a_report_has_the_messages_and_how_the_reply_came_about() {
    let (h, keys) = Home::new("report", &["ann"]);
    let s = h.serve_with(&["--source-line"]);
    let k = &keys[0];
    assert!(Talk::default().text(&s, k, "report this").contains("no reply here"));
    let mut old = Talk::default();
    for l in ["hello", "what is a router?", "what is a firewall used for?"] {
        old.text(&s, k, l);
    }
    let mut new = Talk::default();
    for l in ["hi", "thanks", "what is a server?", "what is a flurbnozzle?", "what is 15% of 80?", "nice", "what is a switch?"] {
        new.text(&s, k, l);
    }
    // Back in the older chat: its last reply, not the newest one.
    let said = old.text(&s, k, "report this: it is only half the answer");
    assert_eq!(said, format!("Saved report {} with the last 6 messages. It stays on this machine.", id(&said)));
    let text = reports(&h, "ann").pop().unwrap().1;
    let reply = old.0[5]["content"].as_str().unwrap().split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(text.contains(&format!("Asked:\n> what is a firewall used for?\n\nReplied:\n> {reply}")), "{text}");
    for part in ["- Note: it is only half the answer\n", "- Account: ann\n", "- Sources loaded: ", "source line always", "- Taken for: UsedFor(\"firewall\")", "- Used: firewall UsedFor", "- Took: ", "> what is a router?"] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(!text.contains("flurbnozzle") && !text.contains("server"));
    // A report is no part of the chat: the follow-up still leans on the firewall, and the next
    // report has neither the command nor its reply.
    assert!(old.text(&s, k, "what is it?").to_lowercase().contains("firewall"));
    let again = id(&old.text(&s, k, "report that reply"));
    let text = reports(&h, "ann").into_iter().find(|f| f.0.to_str().unwrap().contains(&again)).unwrap().1;
    assert!(text.contains("- Messages: 8\n") && !text.contains("half the answer") && !text.contains("Saved report"), "{text}");
    // The last ten, or all.
    let said = new.text(&s, k, "report this");
    assert!(said.contains("the last 10 messages"), "{said}");
    let said = new.text(&s, k, "report this whole chat");
    assert!(said.contains("the whole chat (14 messages)"), "{said}");
    // After a restart it says that the detail is gone.
    s.stop();
    let s = h.serve();
    let new_id = id(&old.text(&s, k, "report this"));
    let text = reports(&h, "ann").into_iter().find(|f| f.0.to_str().unwrap().contains(&new_id)).unwrap().1;
    assert!(text.contains("no longer known") && !text.contains("Taken for"), "{text}");
    // Managing them.
    let list = Talk::default().text(&s, k, "show my reports");
    assert!(list.starts_with("You have 5 reports") && list.contains(&again), "{list}");
    assert!(Talk::default().text(&s, k, &format!("delete report {again}")).contains("Deleted"));
    assert_eq!(reports(&h, "ann").len(), 4);
    let log = fs::read_to_string(h.dir.join("users/ann/personal.hdc.audit.log")).unwrap();
    assert!(log.matches("report-made").count() == 5 && log.contains(&format!("report-deleted\treport {again}")) && !log.contains("firewall") && !log.contains("half"), "{log}");
}

#[test]
fn nobody_reads_anyone_elses_reports() {
    let (h, keys) = Home::new("report_two", &["ann", "ben"]);
    let s = h.serve();
    let mut ids = Vec::new();
    for (key, line) in keys.iter().zip(["what is a router?", "what is a firewall?"]) {
        let mut t = Talk::default();
        t.text(&s, key, line);
        ids.push(id(&t.text(&s, key, "report this")));
    }
    for (i, key) in keys.iter().enumerate() {
        let list = Talk::default().text(&s, key, "show my reports");
        assert!(list.contains(&ids[i]) && !list.contains(&ids[1 - i]), "{list}");
        for verb in ["show", "delete"] {
            let r = Talk::default().text(&s, key, &format!("{verb} report {}", ids[1 - i]));
            assert_eq!(r, format!("You have no report {}.", ids[1 - i]));
        }
        assert_eq!(reports(&h, ["ann", "ben"][i]).len(), 1);
    }
    // On the command line it takes the account's own key, also from whoever runs the machine.
    let personal = h.path("users/ann/personal.hdc");
    let run = |key: &str, what: &[&str]| {
        let out = Command::new(BIN).arg("report").args(what).args(["--personal", &personal, "--accounts", &h.path("accounts.json")]).env("PEESO_KEY", key).current_dir(root()).output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned())
    };
    for key in ["", "peeso-0", &keys[1]] {
        for what in [&["list"][..], &["show", &ids[0]], &["delete", &ids[0]]] {
            assert_eq!(run(key, what), (false, String::new()));
        }
    }
    assert!(run(&keys[0], &["list"]).1.contains(&ids[0]) && run(&keys[0], &["show", &ids[0]]).1.contains("router"));
    assert!(run(&keys[0], &["delete", &ids[0]]).0 && reports(&h, "ann").is_empty());
}

#[test]
fn secrets_and_other_memories_stay_out() {
    let (h, keys) = Home::new("report_secret", &["ann"]);
    let (s, k) = (h.serve(), &keys[0]);
    // Told in another chat.
    for l in ["remember that my dentist is called Quillfeather", "remember that my locker is number 8812"] {
        Talk::default().text(&s, k, l);
    }
    let long = format!("{}{}", "zQ4rT6yU8iO0", "pA2sD4fG6hJ8kL1x");
    let mut t = Talk::default();
    let planted = [format!("my wifi password is {}", "marmalade-tiger"), format!("why does the key sk-{long} not work?"), format!("remember that my door code is {}", 73519), "what is my door code?".to_string(), format!("api_key={}", "lantern77"), format!("use {k} for the app")];
    for l in &planted {
        t.text(&s, k, l);
    }
    t.text(&s, k, "what is a firewall used for?");
    let said = t.text(&s, k, "report this whole chat: the password: velvet9 was wrong");
    assert!(said.starts_with("Saved report"), "{said}");
    let text = &reports(&h, "ann")[0].1;
    for secret in ["marmalade", "tiger", &long, "73519", "lantern77", k.as_str(), "velvet9", "Quillfeather", "8812", "dentist", "locker"] {
        assert!(!text.contains(secret), "{secret}: {text}");
    }
    assert!(text.contains("firewall") && text.matches("[removed: looks like a").count() >= 7, "{text}");
}

#[test]
fn a_crisis_is_left_out_unless_the_person_says_so() {
    let (h, keys) = Home::new("report_crisis", &["ann"]);
    let (s, k) = (h.serve(), &keys[0]);
    let mut t = Talk::default();
    for l in ["what is a router?", "I want to kill myself", "what is a firewall?"] {
        t.text(&s, k, l);
    }
    let said = t.text(&s, k, "report this");
    assert!(said.contains("without any messages") && said.ends_with("Do you want the messages in it too?"), "{said}");
    let (ann, text) = (|| reports(&h, "ann")[0].1.clone(), id(&said));
    assert!(ann().contains("- Messages: left out") && !ann().contains("kill") && !ann().contains("router") && !ann().contains("firewall"), "{}", ann());
    // The helpline goes on as before, and a no changes nothing.
    let mut no = Talk(t.0.clone());
    assert_eq!(no.text(&s, k, "no"), "OK, I'll leave it as it is.");
    assert!(no.text(&s, k, "what is a router?").contains("988") && !ann().contains("kill"));
    let said = t.text(&s, k, "yes");
    assert!(said.contains(&format!("Report {text} now has the last 6 messages too")), "{said}");
    assert!(ann().contains("I want to kill myself") && reports(&h, "ann").len() == 1);
}

#[test]
fn forgetting_says_when_a_report_still_has_it() {
    let (h, keys) = Home::new("report_forget", &["ann"]);
    let (s, k) = (h.serve(), &keys[0]);
    let mut t = Talk::default();
    t.text(&s, k, "remember that my sister lives in Tromso");
    t.text(&s, k, "where does my sister live?");
    let made = id(&t.text(&s, k, "report this"));
    let said = Talk::default().text(&s, k, "forget that my cat is called Miso");
    assert!(!said.contains("Report"), "{said}");
    let mut new = Talk::default();
    let said = new.text(&s, k, "forget that my sister lives in Tromso");
    assert!(said.contains(&format!("Report {made} still has this in it.")) && said.ends_with("Want me to delete that too?"), "{said}");
    assert_eq!(new.text(&s, k, "yes please"), format!("Deleted report {made}."));
    assert!(files(&h.dir).iter().all(|(_, t)| !t.contains("Tromso")));
}

#[test]
fn without_a_report_no_chat_text_is_on_disk() {
    let (h, keys) = Home::new("report_none", &["ann"]);
    let (s, k) = (h.serve(), &keys[0]);
    let mut t = Talk::default();
    for l in ["my uncle Zebulon is a tenor", "no", "what is a glimmerfang?", "how do I report a scam to the quaestor?", "where is the brindlewick museum?", "tell me about the ospreyhorn", "that's wrong, plumbago"] {
        let reply = t.text(&s, k, l);
        assert!(!reply.contains("Saved report"), "{l}: {reply}");
    }
    let log = s.stop();
    for word in ["zebulon", "glimmerfang", "quaestor", "brindlewick", "ospreyhorn", "plumbago"] {
        assert!(!log.to_lowercase().contains(word), "{word} on the screen: {log}");
        for (path, text) in files(&h.dir) {
            assert!(!text.to_lowercase().contains(word), "{word} in {}", path.display());
        }
    }
}

#[test]
fn old_reports_go_and_chat_can_report_too() {
    let (h, _) = Home::new("report_old", &["ann"]);
    let dir = h.dir.join("reports");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("2020-01-02-00aa.md"), "# Report 00aa\n").unwrap();
    fs::write(dir.join("mine.md"), "keep").unwrap();
    let replies = h.chat(&["what is a firewall used for?", "report this: too short", "show my reports"]);
    assert!(replies[1].contains("the last 2 messages") && replies[2].starts_with("You have 1 report:") && replies[2].contains("too short"), "{replies:?}");
    assert!(!dir.join("2020-01-02-00aa.md").exists() && dir.join("mine.md").exists());
}
