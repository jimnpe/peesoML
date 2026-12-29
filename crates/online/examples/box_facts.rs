//! What the box of each saved Wikipedia page gives: `cargo run --example box_facts -- a.html …`.

fn main() {
    for path in std::env::args().skip(1) {
        let html = fs_err::read(&path).unwrap_or_default();
        for f in online::infobox::facts(&String::from_utf8_lossy(&html)) {
            println!("{path}\t{:?}\t{}\t{}", f.prop, f.value, f.label.unwrap_or_default());
        }
    }
}
