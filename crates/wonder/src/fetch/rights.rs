//! Extracts public-domain status from Gutenberg's offline RDF catalog (`rdf-files.tar.bz2`).
//!
//! The archive holds one `cache/epub/<id>/pg<id>.rdf` record per eBook; the rights status is
//! in `<dcterms:rights>`. We stream it once and keep only the matching ids in a small
//! text file, so the 100+ MB archive never has to be kept on disk.

use std::collections::HashSet;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;

use super::catalog::PUBLIC_DOMAIN_USA;

/// Largest single RDF record we read; anything bigger is skipped, which keeps memory flat.
const MAX_RDF_BYTES: u64 = 4 * 1024 * 1024;

/// Returns the text of the first `<dcterms:rights>` element, if any.
pub fn rdf_rights(xml: &str) -> Option<&str> {
    let open = "<dcterms:rights>";
    let start = xml.find(open)? + open.len();
    let end = xml[start..].find("</dcterms:rights>")? + start;
    Some(xml[start..end].trim())
}

fn id_from_path(path: &Path) -> Option<u32> {
    let name = path.file_name()?.to_str()?;
    name.strip_prefix("pg")?.strip_suffix(".rdf")?.parse().ok()
}

/// Streams an uncompressed tar of RDF records and returns the ids marked public domain in
/// the USA.
pub fn scan_rdf_tar<R: Read>(reader: R) -> io::Result<HashSet<u32>> {
    let mut archive = tar::Archive::new(reader);
    let mut ids = HashSet::new();
    let mut buf = String::new();
    for entry in archive.entries()? {
        let entry = entry?;
        let Some(id) = entry.path().ok().and_then(|p| id_from_path(&p)) else { continue };
        if entry.size() > MAX_RDF_BYTES {
            continue;
        }
        buf.clear();
        if entry.take(MAX_RDF_BYTES).read_to_string(&mut buf).is_err() {
            continue;
        }
        if rdf_rights(&buf) == Some(PUBLIC_DOMAIN_USA) {
            ids.insert(id);
        }
    }
    Ok(ids)
}

/// Streams a bzip2-compressed tar (`rdf-files.tar.bz2`).
pub fn scan_rdf_tar_bz2<R: Read>(reader: R) -> io::Result<HashSet<u32>> {
    scan_rdf_tar(bzip2::read::BzDecoder::new(reader))
}

/// Writes ids one per line, atomically (temp file + rename).
pub fn save_ids(path: &Path, ids: &HashSet<u32>) -> io::Result<()> {
    let mut sorted: Vec<u32> = ids.iter().copied().collect();
    sorted.sort_unstable();
    let tmp = path.with_extension("tmp");
    {
        let mut f = io::BufWriter::new(fs::File::create(&tmp)?);
        for id in sorted {
            writeln!(f, "{id}")?;
        }
        f.into_inner().map_err(io::IntoInnerError::into_error)?.sync_all()?;
    }
    fs::rename(tmp, path)
}

/// Loads ids written by [`save_ids`]; malformed lines are ignored.
pub fn load_ids(path: &Path) -> io::Result<HashSet<u32>> {
    let reader = BufReader::new(fs::File::open(path)?);
    let mut ids = HashSet::new();
    for line in reader.lines() {
        if let Ok(id) = line?.trim().parse() {
            ids.insert(id);
        }
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rdf(rights: &str) -> String {
        format!("<rdf:RDF><pgterms:ebook><dcterms:rights>{rights}</dcterms:rights></pgterms:ebook></rdf:RDF>")
    }

    #[test]
    fn scans_tar_and_keeps_public_domain_ids() {
        let mut builder = tar::Builder::new(Vec::new());
        for (id, rights) in [(1, PUBLIC_DOMAIN_USA), (2, "Copyrighted. Read the copyright notice."), (3, PUBLIC_DOMAIN_USA)] {
            let body = rdf(rights);
            let mut header = tar::Header::new_gnu();
            header.set_size(body.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, format!("cache/epub/{id}/pg{id}.rdf"), body.as_bytes())
                .unwrap();
        }
        let bytes = builder.into_inner().unwrap();
        let ids = scan_rdf_tar(bytes.as_slice()).unwrap();
        assert_eq!(ids, [1, 3].into_iter().collect());
    }
}
