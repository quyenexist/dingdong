//! Lists words from a word list that would be spelled letter by letter.
//! Usage: gaps <model_dir> <words.txt>
use dingdong_core::lexicon::Lexicon;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let lexicon = Lexicon::load(args[1].as_ref()).unwrap();
    let words = std::fs::read_to_string(&args[2]).unwrap();
    let missing: Vec<&str> = words.lines().filter(|w| !lexicon.unknown_words(w).is_empty()).collect();
    println!("{} of {}: {}", missing.len(), words.lines().count(), missing.join(" "));
}
