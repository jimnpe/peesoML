//! Prints dates of holidays for `scripts/holiday_check.py`: lines of `country<TAB>name` on
//! stdin, then `country<TAB>name<TAB>date` for every year given (from, to).
use std::io::BufRead;
use understand::{calendar::Date, holiday};

fn main() {
    let years: Vec<i32> = std::env::args().skip(1).filter_map(|a| a.parse().ok()).collect();
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Some((home, name)) = line.split_once('\t') else { continue };
        for y in years[0]..=years[1] {
            let now = Date::new(y, 1, 1).expect("a year");
            let date = holiday::find(&format!("{name} {y}"), now, Some(home)).map_or("-".into(), |h| h.date.to_string());
            println!("{home}\t{name}\t{date}");
        }
    }
}
