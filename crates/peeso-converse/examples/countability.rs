//! Reads the Wiktionary dump into countability.tsv: countability DUMP OUT
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let d = peeso_converse::countability::extract(std::path::Path::new(&a[1])).unwrap();
    std::fs::write(&a[2], peeso_converse::countability::to_tsv(&d)).unwrap();
    println!("{} words", d.len());
}
