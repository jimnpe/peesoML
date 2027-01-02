//! What small talk each line on stdin is, for looking at whole lists of lines.
fn main() {
    for line in std::io::stdin().lines().map_while(Result::ok) {
        println!("{:?}\t{line}", understand::talk::read(&line));
    }
}
