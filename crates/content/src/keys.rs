//! API keys (`peeso-cli serve --api`): each belongs to one account and opens its personal layer
//! and nobody else's. A key is 256 random bits, shown once and kept only as its SHA-256; the
//! short id names it in lists and in the audit trail. Making and revoking one is logged.

use std::io;

use serde::{Deserialize, Serialize};

use crate::accounts::{Store, err, now};
use crate::sha256;

/// How every key starts, so that a leaked one is recognised.
const PREFIX: &str = "peeso-";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiKey {
    pub id: String,
    pub account: String,
    pub sha256: String,
    pub created: String,
}

fn random_hex(bytes: usize) -> io::Result<String> {
    let mut b = vec![0u8; bytes];
    getrandom::fill(&mut b).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// Whether an account's name can also be the name of its folder.
fn is_folder(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

impl Store {
    /// A new key for `account`: the key, to be shown once, and its id.
    pub fn create_key(&mut self, account: &str) -> io::Result<(String, String)> {
        if self.account(account).is_none() {
            return Err(err(format!("no account {account}")));
        }
        if !is_folder(account) {
            return Err(err(format!("{account} can't have an API key: its name is also its folder's, so it may only have letters (a to z), digits, - and _")));
        }
        // On some disks "Alex" and "alex" are one folder.
        if self.accounts.iter().any(|a| a.name != account && a.name.eq_ignore_ascii_case(account)) {
            return Err(err(format!("{account} can't have an API key: another account's name differs only in capitals")));
        }
        let key = format!("{PREFIX}{}", random_hex(32)?);
        let id = random_hex(4)?;
        let _leave = maintenance::writing()?;
        let created = now();
        self.audit(&created, "api key created", account, &format!("key {id}"))?;
        self.keys.push(ApiKey { id: id.clone(), account: account.into(), sha256: sha256::hex(key.as_bytes()), created });
        self.save()?;
        Ok((key, id))
    }

    /// Takes a key away for good; returns whose it was.
    pub fn revoke_key(&mut self, id: &str) -> io::Result<String> {
        let at = self.keys.iter().position(|k| k.id == id).ok_or_else(|| err(format!("no API key {id}")))?;
        let _leave = maintenance::writing()?;
        let k = self.keys.remove(at);
        self.audit(&now(), "api key revoked", &k.account, &format!("key {id}"))?;
        self.save()?;
        Ok(k.account)
    }

    /// The key as stored, if it is one of ours and its account still exists.
    pub fn key(&self, key: &str) -> Option<&ApiKey> {
        let sha = sha256::hex(key.as_bytes());
        self.keys.iter().find(|k| k.sha256 == sha && self.account(&k.account).is_some() && is_folder(&k.account))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_shown_once_and_stops_when_revoked() {
        let dir = std::env::temp_dir().join(format!("peeso_keys_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("accounts.json");
        let mut s = Store::open(&path).unwrap();
        s.accept_setup(true, "clause").unwrap();
        for name in ["ann", "ben", "Ben", "../ann"] {
            s.create_account(name, true, None, false, "clause").unwrap();
        }
        let (key, id) = s.create_key("ann").unwrap();
        assert!(s.create_key("nobody").is_err() && s.create_key("ben").is_err() && s.create_key("../ann").is_err());
        let mut again = Store::open(&path).unwrap();
        assert_eq!(again.key(&key).unwrap().account, "ann");
        assert!(again.key("peeso-0").is_none() && again.key("").is_none());
        for file in [path.clone(), again.audit_path()] {
            let text = std::fs::read_to_string(file).unwrap();
            assert!(!text.contains(&key) && !text.contains(&key[PREFIX.len()..]) && text.contains(&id));
        }
        assert_eq!(again.revoke_key(&id).unwrap(), "ann");
        assert!(again.revoke_key(&id).is_err());
        assert!(Store::open(&path).unwrap().key(&key).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
