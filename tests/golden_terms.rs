//! The adults-only clause must appear word for word wherever it is shown.
//! `data/terms/adults-only.txt` is the single source of the text.

use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn clause(rel: &str) -> String {
    let text = read(rel).trim().to_string();
    assert!(text.starts_with("Adults only."), "{rel} must start with \"Adults only.\"");
    text
}

#[test]
fn full_clause_is_in_terms_and_readme() {
    let full = clause("data/terms/adults-only.txt");
    assert!(full.contains("18 and over"));
    assert!(full.contains("does not verify ages"));
    for doc in ["TERMS.md", "README.md"] {
        assert!(read(doc).contains(&full), "{doc} must contain the adults-only clause word for word");
    }
}

#[test]
fn short_clause_is_in_terms() {
    let short = clause("data/terms/adults-only-short.txt");
    assert!(short.contains("18 and over"));
    assert!(read("TERMS.md").contains(&short), "TERMS.md must contain the short clause");
}
