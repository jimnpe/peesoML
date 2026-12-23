//! `peeso-cli train-guess`: trains the intent classifier (`understand::guess`) from
//! `class<TAB>line` files written by scripts/intent_data.py, and shows how it does on lines it
//! didn't learn from, for choosing the cut-offs.

use std::io;

use understand::guess::{Guess, Guesser, NONE, train};

pub const USAGE: &str = "  peeso-cli train-guess --train intents.tsv --out data/understand/intents.bin [--tune tune.tsv]";

/// 2^14 buckets: more gained nothing on the validation lines.
const BITS: u32 = 14;
const EPOCHS: usize = 15;
const SEED: u64 = 20261226;

fn load(path: &str) -> io::Result<Vec<(String, String)>> {
    let text = std::fs::read_to_string(path)?;
    Ok(text.lines().filter_map(|l| l.split_once('\t')).map(|(c, l)| (c.to_string(), l.to_string())).collect())
}

pub fn run(args: &[String]) -> io::Result<()> {
    let get = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1));
    let (Some(from), Some(out)) = (get("--train"), get("--out")) else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("usage:\n{USAGE}")));
    };
    let lines = load(from)?;
    let model = train(&lines, BITS, EPOCHS, SEED);
    std::fs::write(out, model.write())?;
    println!("{} lines, classes {} -> {out}", lines.len(), model.classes.join(", "));
    get("--tune").map_or(Ok(()), |path| report(&model, &load(path)?))
}

fn report(model: &Guesser, lines: &[(String, String)]) -> io::Result<()> {
    let guesses: Vec<(&str, Guess)> = lines.iter().map(|(class, line)| (class.as_str(), model.guess(line))).collect();
    println!("| cut | ours, right | ours, wrong class | ours | others taken for ours | of them out of scope | others |\n|---|---|---|---|---|---|---|");
    for cut in [0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9] {
        let ours = |c: &str| c != NONE && c != "oos";
        let fired = |g: &Guess| g.class != NONE && g.p >= cut;
        let count = |f: &dyn Fn(&str, &Guess) -> bool| guesses.iter().filter(|(c, g)| f(c, g)).count();
        println!(
            "| {cut} | {} | {} | {} | {} | {} | {} |",
            count(&|c, g| fired(g) && g.class == c),
            count(&|c, g| ours(c) && fired(g) && g.class != c),
            count(&|c, _| ours(c)),
            count(&|c, g| !ours(c) && fired(g)),
            count(&|c, g| c == "oos" && fired(g)),
            count(&|c, _| !ours(c)),
        );
    }
    Ok(())
}
