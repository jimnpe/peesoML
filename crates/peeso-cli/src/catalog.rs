use std::fs::File;
use std::io::{self, BufReader, Error, ErrorKind, Read};
use std::path::{Path, PathBuf};

#[derive(Default)]
struct CatalogFrame {
    id: Option<String>,
    domain: Option<String>,
    file: Option<String>,
}

pub struct CatalogScan {
    pub files: Vec<PathBuf>,
    pub filtered: usize,
}

fn read_json_string<R: Read>(bytes: &mut std::io::Bytes<R>) -> io::Result<String> {
    let mut out = String::new();
    while let Some(b) = bytes.next() {
        let ch = b? as char;
        if ch == '\\' {
            if let Some(esc) = bytes.next() {
                let c = esc? as char;
                out.push(match c {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    other => other,
                });
            }
        } else if ch == '"' {
            return Ok(out);
        } else {
            out.push(ch);
        }
    }
    Err(Error::new(ErrorKind::UnexpectedEof, "unterminated JSON string"))
}

fn resolve_rdf_file(rdf_dir: &Path, id: Option<&str>, file: Option<&str>) -> Option<PathBuf> {
    if let Some(f) = file {
        let p = rdf_dir.join(f);
        if p.exists() {
            return Some(p);
        }
    }
    if let Some(id_str) = id {
        for ext in ["nt", "ttl"] {
            let p = rdf_dir.join(format!("{id_str}.{ext}"));
            if p.exists() {
                return Some(p);
            }
        }
    }
    None
}

/// Streams `lod-data.json` via `BufReader` and excludes `"domain": "user-generated"`.
pub fn scan_lod_catalog(catalog_path: &Path, rdf_dir: &Path) -> io::Result<CatalogScan> {
    let mut bytes = BufReader::new(File::open(catalog_path)?).bytes();
    let mut stack: Vec<CatalogFrame> = Vec::new();
    let mut last_key: Option<String> = None;
    let mut expecting_val = false;
    let mut files = Vec::new();
    let mut filtered = 0usize;

    while let Some(b) = bytes.next() {
        let ch = b? as char;
        match ch {
            '"' => {
                let s = read_json_string(&mut bytes)?;
                if expecting_val {
                    if let (Some(frame), Some(key)) = (stack.last_mut(), last_key.take()) {
                        match key.as_str() {
                            "id" | "_id" => frame.id = Some(s),
                            "domain" => frame.domain = Some(s),
                            "file" | "dump" | "filename" | "path" => frame.file = Some(s),
                            _ => {}
                        }
                    }
                    expecting_val = false;
                } else {
                    last_key = Some(s);
                }
            }
            ':' => expecting_val = true,
            '{' => {
                stack.push(CatalogFrame {
                    id: if expecting_val { last_key.take() } else { None },
                    domain: None,
                    file: None,
                });
                expecting_val = false;
            }
            '}' => {
                expecting_val = false;
                last_key = None;
                if let Some(frame) = stack.pop()
                    && (frame.domain.is_some() || frame.file.is_some())
                {
                    if frame
                        .domain
                        .as_deref()
                        .is_some_and(|d| d.eq_ignore_ascii_case("user-generated"))
                    {
                        filtered += 1;
                    } else if let Some(path) =
                        resolve_rdf_file(rdf_dir, frame.id.as_deref(), frame.file.as_deref())
                    {
                        files.push(path);
                    }
                }
            }
            ',' => {
                expecting_val = false;
                last_key = None;
            }
            _ => {}
        }
    }
    Ok(CatalogScan { files, filtered })
}
