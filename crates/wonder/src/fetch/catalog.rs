//! Reads Project Gutenberg's offline CSV catalog (`pg_catalog.csv`).
//!
//! Columns: `Text#, Type, Issued, Title, Language, Authors, Subjects, LoCC, Bookshelves`.
//! The CSV carries no rights field, so public-domain status is joined in from the RDF
//! catalog (see `rights.rs`).

use std::collections::HashSet;
use std::io::{self, Read};

/// One catalog row we may read: an English text. Metadata only, never book text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogEntry {
    pub id: u32,
    pub title: String,
    /// Raw author field, e.g. `Darwin, Charles, 1809-1882`.
    pub authors: String,
    /// Date Gutenberg released the eBook (not the original publication date).
    pub issued: String,
    /// Library of Congress classes, e.g. `QH` or `PR; PS`.
    pub locc: String,
}

impl CatalogEntry {
    /// Classified, and in no Library of Congress "P" class (language and literature, which
    /// holds fiction, poetry and drama).
    pub fn is_nonfiction(&self) -> bool {
        let codes: Vec<&str> = self.locc.split(';').map(str::trim).filter(|c| !c.is_empty()).collect();
        !codes.is_empty() && codes.iter().all(|c| !c.starts_with('P'))
    }
}

/// Rights status string the RDF catalog uses for the books we are allowed to read.
pub const PUBLIC_DOMAIN_USA: &str = "Public domain in the USA.";

fn to_io(e: csv::Error) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e)
}

/// Parses the catalog and keeps rows with `Type == "Text"`, `Language == "en"` (English
/// only, no multilingual editions) and an id present in `public_domain_ids`.
/// Returned in ascending id order.
pub fn read_catalog<R: Read>(reader: R, public_domain_ids: &HashSet<u32>) -> io::Result<Vec<CatalogEntry>> {
    let mut csv = csv::ReaderBuilder::new().has_headers(true).flexible(true).from_reader(reader);
    let headers = csv.headers().map_err(to_io)?.clone();
    let col = |name: &str| {
        headers.iter().position(|h| h.trim() == name).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, format!("catalog is missing column {name}"))
        })
    };
    let (c_id, c_type, c_issued, c_title, c_lang, c_auth) =
        (col("Text#")?, col("Type")?, col("Issued")?, col("Title")?, col("Language")?, col("Authors")?);
    let c_locc = headers.iter().position(|h| h.trim() == "LoCC");

    let mut out = Vec::new();
    for record in csv.records() {
        let record = record.map_err(to_io)?;
        let field = |i: usize| record.get(i).unwrap_or("").trim();
        let Ok(id) = field(c_id).parse::<u32>() else { continue };
        if field(c_type) != "Text" || field(c_lang) != "en" || !public_domain_ids.contains(&id) {
            continue;
        }
        out.push(CatalogEntry {
            id,
            title: field(c_title).split_whitespace().collect::<Vec<_>>().join(" "),
            authors: field(c_auth).to_string(),
            issued: field(c_issued).to_string(),
            locc: c_locc.map_or("", field).to_string(),
        });
    }
    out.sort_by_key(|e| e.id);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_english_public_domain_texts_only() {
        let csv = "Text#,Type,Issued,Title,Language,Authors,Subjects,LoCC,Bookshelves\n\
                   2009,Text,1999-12-01,\"On the Origin of Species\nBy Means of Natural Selection\",en,\"Darwin, Charles, 1809-1882\",Evolution,QH,Science\n\
                   10,Sound,2000-01-01,Audio,en,Someone,,,\n\
                   11,Text,2000-01-01,Livre,fr,Quelqu'un,,,\n\
                   12,Text,2000-01-01,Mixed,\"en; fr\",Someone,,,\n\
                   13,Text,2000-01-01,Still In Copyright,en,Someone,,,\n";
        let pd: HashSet<u32> = [2009, 10, 11, 12].into_iter().collect();
        let entries = read_catalog(csv.as_bytes(), &pd).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, 2009);
        assert_eq!(entries[0].title, "On the Origin of Species By Means of Natural Selection");
        assert_eq!(entries[0].authors, "Darwin, Charles, 1809-1882");
        assert!(entries[0].is_nonfiction());
        let novel = CatalogEntry { locc: "PR; QH".into(), ..entries[0].clone() };
        assert!(!novel.is_nonfiction());
        assert!(!CatalogEntry { locc: String::new(), ..entries[0].clone() }.is_nonfiction());
    }
}
