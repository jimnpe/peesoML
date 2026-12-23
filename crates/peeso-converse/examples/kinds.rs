//! Prints how the grammar writes some names: kinds WORDNET_DIR COUNTABILITY SIMPLEWIKI word...
fn main() -> std::io::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let mut g = peeso_converse::grammar::Grammar::load(std::path::Path::new(&a[1]), Default::default(), Default::default())?;
    g.dict = peeso_converse::countability::load(std::path::Path::new(&a[2]))?;
    g.usage = peeso_converse::usage::count(std::path::Path::new(&a[3]))?;
    for w in &a[4..] {
        let w = w.replace('_', " ");
        let u = |x: &str| g.usage.get(x).copied().unwrap_or_default();
        println!("{w} {:?} pl {:?} {:?}: {} | mass {} plural {} | verbal {:?}", u(&w), u(&format!("{w}s")), g.dict.get(&w), g.with_article(&w), g.is_mass(&w), g.is_plural(&w), peeso_converse::countability::verbal(&g.dict, &w));
    }
    Ok(())
}
