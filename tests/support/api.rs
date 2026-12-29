//! The program as a server, and a chat app's side of a conversation with it.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;

use serde_json::{Value, json};

pub const BIN: &str = env!("CARGO_BIN_EXE_peeso-cli");

pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub struct Home {
    pub dir: PathBuf,
}

impl Home {
    /// A pack to answer from, and an account with a key for each name.
    pub fn new(test: &str, names: &[&str]) -> (Self, Vec<String>) {
        let dir = std::env::temp_dir().join(format!("peeso_api_{test}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let h = Self { dir };
        h.cli(&["compile-pack", "--pack", "packs/it-basics", "--out", &h.path("it.hdc")]);
        // As the container calls it: every flag at once.
        h.cli(&["setup", "--accept-adults-only", "--country", "US", "--personal", &h.path("chat.hdc"), "--accounts", &h.path("accounts.json"), "--terms", "data/terms"]);
        let keys = names.iter().map(|n| {
            h.cli(&["account", "create", n, "--confirm-18", "--accounts", &h.path("accounts.json")]);
            h.key(n)
        });
        let keys = keys.collect();
        (h, keys)
    }

    pub fn path(&self, name: &str) -> String {
        self.dir.join(name).display().to_string()
    }

    pub fn cli(&self, args: &[&str]) -> String {
        let out = Command::new(BIN).args(args).current_dir(root()).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    }

    pub fn key(&self, account: &str) -> String {
        self.cli(&["account", "apikey", "create", account, "--accounts", &self.path("accounts.json")]).lines().last().unwrap().to_string()
    }

    pub fn sources(&self) -> Vec<String> {
        ["--pack", &self.path("it.hdc"), "--seed", "data/common_sense_seed.toml", "--country", "US"].map(String::from).to_vec()
    }

    pub fn serve(&self) -> Server {
        self.serve_with(&[])
    }

    pub fn serve_with(&self, flags: &[&str]) -> Server {
        self.serve_env(&[], flags)
    }

    pub fn serve_env(&self, env: &[(&str, &str)], flags: &[&str]) -> Server {
        let mut child = Command::new(BIN)
            .envs(env.iter().copied())
            .args(["serve", "--api", "--listen", "127.0.0.1:0", "--users", &self.path("users"), "--accounts", &self.path("accounts.json")])
            .args(self.sources())
            .args(flags)
            .current_dir(root())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut err = BufReader::new(child.stderr.take().unwrap());
        let mut line = String::new();
        while !line.contains("http://") {
            line.clear();
            assert!(err.read_line(&mut line).unwrap() > 0, "the server did not start");
        }
        let address = line.split("http://").nth(1).unwrap().split('/').next().unwrap().to_string();
        let log = thread::spawn(move || {
            let mut rest = String::new();
            let _ = err.read_to_string(&mut rest);
            rest
        });
        Server { child, address, log: Some(log) }
    }

    /// What `chat` says to these lines, one reply each.
    pub fn chat(&self, lines: &[&str]) -> Vec<String> {
        let mut c = Command::new(BIN).args(["chat", "--echo", "--personal", &self.path("chat.hdc")]).args(self.sources()).current_dir(root()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        c.stdin.take().unwrap().write_all((lines.join("\n") + "\n").as_bytes()).unwrap();
        let out = String::from_utf8(c.wait_with_output().unwrap().stdout).unwrap();
        out.split("> ").skip(1).map(|r| r.split_once('\n').unwrap().1.trim().to_string()).collect()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

pub struct Server {
    child: Child,
    address: String,
    log: Option<thread::JoinHandle<String>>,
}

impl Server {
    pub fn send(&self, method: &str, path: &str, key: &str, body: &str) -> (u16, String) {
        let mut s = TcpStream::connect(&self.address).unwrap();
        write!(s, "{method} {path} HTTP/1.1\r\nHost: peeso\r\nAuthorization: Bearer {key}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        let (head, body) = out.split_once("\r\n\r\n").unwrap();
        (head.split(' ').nth(1).unwrap().parse().unwrap(), body.to_string())
    }

    pub fn ask(&self, key: &str, body: &Value) -> Value {
        let (status, text) = self.send("POST", "/v1/chat/completions", key, &body.to_string());
        assert_eq!(status, 200, "{text}");
        serde_json::from_str(&text).unwrap()
    }

    /// Stops it and returns what it logged on the screen.
    pub fn stop(mut self) -> String {
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.log.take().unwrap().join().unwrap()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A chat app's side of a conversation: it sends all of it with every message.
#[derive(Default)]
pub struct Talk(pub Vec<Value>);

impl Talk {
    pub fn say(&mut self, s: &Server, key: &str, line: &str) -> Value {
        self.0.push(json!({"role": "user", "content": line}));
        let v = s.ask(key, &json!({"model": "peeso", "messages": self.0}));
        self.0.push(v["choices"][0]["message"].clone());
        v
    }

    pub fn text(&mut self, s: &Server, key: &str, line: &str) -> String {
        self.say(s, key, line)["choices"][0]["message"]["content"].as_str().unwrap().to_string()
    }
}
