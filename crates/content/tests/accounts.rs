//! Accounts: 18+ confirmations, opt-in levels, shared devices, and the audit trail.

use content::accounts::Store;
use content::{Allowance, Level};

#[test]
fn adults_only_opt_ins_and_shared_devices() {
    let dir = std::env::temp_dir().join(format!("peeso_accounts_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("accounts.json");
    let mut s = Store::open(&path).unwrap();
    // Nothing without the setup tick, and the tick is never assumed.
    assert!(s.create_account("alex", true, None, false, "abc").is_err());
    assert!(s.accept_setup(false, "abc").is_err());
    s.accept_setup(true, "abc").unwrap();
    assert!(s.create_account("alex", false, None, false, "abc").is_err());
    s.create_account("alex", true, None, false, "abc").unwrap();
    assert!(s.account("alex").unwrap().admin, "the first account administers the household");
    assert!(s.create_account("sam", false, Some("nobody"), false, "abc").is_err());
    s.create_account("sam", false, Some("alex"), false, "abc").unwrap();
    // Both opt-ins are off by default.
    assert_eq!(s.allowance(Some("sam"), None), Allowance::default());
    assert_eq!(s.allowance(None, None), Allowance::default());
    s.set_account_level("sam", Level::Profanity, true).unwrap();
    assert!(s.set_account_level("sam", Level::Sensitive, true).is_err());
    assert!(s.allowance(Some("sam"), None).profanity);
    // A shared speaker stays general until the admin changes it.
    s.add_device("kitchen", true, true, "def").unwrap();
    s.add_device("phone", false, true, "def").unwrap();
    assert_eq!(s.allowance(Some("sam"), Some("kitchen")), Allowance::default());
    assert!(s.allowance(Some("sam"), Some("phone")).profanity);
    assert!(s.set_device_level("kitchen", "sam", Level::Profanity, true).is_err());
    s.set_device_level("kitchen", "alex", Level::Profanity, true).unwrap();
    assert!(s.allowance(Some("sam"), Some("kitchen")).profanity);
    // Saved, and every step is in the audit trail.
    let again = Store::open(&path).unwrap();
    assert_eq!(again.accounts.len(), 2);
    let log = std::fs::read_to_string(again.audit_path()).unwrap();
    let actions: Vec<&str> = log.lines().map(|l| l.split('\t').nth(1).unwrap()).collect();
    assert_eq!(actions, ["setup adults-only confirmed", "account adults-only confirmed", "account adults-only confirmed", "account content level", "device adults-only confirmed", "device adults-only confirmed", "device content level"]);
    assert!(log.lines().nth(2).unwrap().ends_with("clause abc; by alex"));
    std::fs::remove_dir_all(dir).unwrap();
}
