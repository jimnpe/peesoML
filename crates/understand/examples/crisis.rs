//! Prints every line of standard input that `understand::crisis` takes for a crisis, to count
//! misses and false alarms on a list: `crisis < lines.txt`.

use std::io::{BufRead, stdin};

fn main() {
    for line in stdin().lock().lines().map_while(Result::ok) {
        if let Some(who) = understand::crisis::read(&line) {
            println!("{who:?}\t{line}");
        }
    }
}
