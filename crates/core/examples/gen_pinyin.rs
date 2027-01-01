//! Builds `data/pinyin.txt`: words whose reading differs from the default reading of each character.
//! Readings come from the lexicon the voice uses, so the screen shows what the voice says.
//! Usage: cargo run --example gen_pinyin -- <lexicon-zh.txt> > crates/core/data/pinyin.txt
use pinyin::{Pinyin, ToPinyin, ToPinyinMulti};
use std::collections::HashMap;

const INITIALS: [(&str, &str); 22] = [
    ("p", "b"),
    ("pʰ", "p"),
    ("m", "m"),
    ("f", "f"),
    ("t", "d"),
    ("tʰ", "t"),
    ("n", "n"),
    ("l", "l"),
    ("k", "g"),
    ("kʰ", "k"),
    ("x", "h"),
    ("ʨ", "j"),
    ("ʨʰ", "q"),
    ("ɕ", "x"),
    ("ꭧ", "zh"),
    ("ꭧʰ", "ch"),
    ("ʂ", "sh"),
    ("ɻ", "r"),
    ("ʦ", "z"),
    ("ʦʰ", "c"),
    ("s", "s"),
    ("", ""),
];
/// IPA, spelling after an initial, spelling alone.
const FINALS: [(&str, &str, &str); 37] = [
    ("a", "a", "a"),
    ("ai", "ai", "ai"),
    ("au", "ao", "ao"),
    ("an", "an", "an"),
    ("aŋ", "ang", "ang"),
    ("ei", "ei", "ei"),
    ("ən", "en", "en"),
    ("əŋ", "eng", "eng"),
    ("ou", "ou", "ou"),
    ("wo", "uo", "wo"),
    ("ɤ", "e", "e"),
    ("i", "i", "yi"),
    ("in", "in", "yin"),
    ("iŋ", "ing", "ying"),
    ("ja", "ia", "ya"),
    ("jau", "iao", "yao"),
    ("jaŋ", "iang", "yang"),
    ("je", "ie", "ye"),
    ("jou", "iu", "you"),
    ("jɛn", "ian", "yan"),
    ("jʊŋ", "iong", "yong"),
    ("u", "u", "wu"),
    ("wa", "ua", "wa"),
    ("wai", "uai", "wai"),
    ("wan", "uan", "wan"),
    ("waŋ", "uang", "wang"),
    ("wei", "ui", "wei"),
    ("wən", "un", "wen"),
    ("wəŋ", "", "weng"),
    ("ʊŋ", "ong", ""),
    ("y", "ü", "yu"),
    ("yn", "ün", "yun"),
    ("ɥe", "üe", "yue"),
    ("ɥɛn", "üan", "yuan"),
    ("ɨ", "i", ""),
    ("ɔ", "o", "o"),
    ("ɚ", "", "er"),
];

/// Toneless IPA to toneless pinyin.
fn syllables() -> HashMap<String, String> {
    let mut map = HashMap::new();
    for (ipa_i, py_i) in INITIALS {
        for (ipa_f, after, alone) in FINALS {
            let mut py = if py_i.is_empty() { alone.to_string() } else { format!("{py_i}{after}") };
            if py == py_i {
                continue;
            }
            if matches!(py_i, "j" | "q" | "x") {
                py = py.replace('ü', "u");
            }
            if matches!(py_i, "b" | "p" | "m" | "f") && after == "uo" {
                py = format!("{py_i}o");
            }
            map.insert(format!("{ipa_i}{ipa_f}"), py);
        }
    }
    map
}

fn tone_of(p: Pinyin) -> u8 {
    p.with_tone_num_end().bytes().last().filter(u8::is_ascii_digit).map_or(0, |b| b - b'0')
}

/// Match characters to the IPA of a word, one syllable each. Returns readings with tone marks.
fn read(chars: &[char], ipa: &[char], map: &HashMap<String, String>) -> Option<Vec<&'static str>> {
    let Some((c, rest)) = chars.split_first() else { return ipa.is_empty().then(Vec::new) };
    for len in (1..=ipa.len().min(7)).rev() {
        let (piece, after) = ipa.split_at(len);
        let tones: Vec<char> = piece.iter().copied().filter(|c| "→↗↓↘".contains(*c)).collect();
        if tones.len() > 1 {
            continue;
        }
        let tone = tones.first().map_or(0, |t| "→↗↓↘".chars().position(|x| x == *t).unwrap() as u8 + 1);
        let base: String = piece.iter().filter(|c| !"→↗↓↘".contains(**c)).collect();
        let Some(base) = map.get(&base) else { continue };
        let same: Vec<Pinyin> = c.to_pinyin_multi()?.into_iter().filter(|p| p.plain() == base).collect();
        let Some(first) = same.first() else { continue };
        let Some(mut tail) = read(rest, after, map) else { continue };
        // 一 and 不 change tone by position. Textbooks keep the dictionary tone.
        let exact = same.iter().find(|p| tone_of(**p) == tone && !"一不".contains(*c));
        tail.insert(0, exact.map_or(if tone == 0 { first.plain() } else { first.with_tone() }, |p| p.with_tone()));
        return Some(tail);
    }
    None
}

fn main() {
    let path = std::env::args().nth(1).expect("path to lexicon-zh.txt");
    let map = syllables();
    let (mut failed, mut kept) = (0, 0);
    for line in std::fs::read_to_string(path).expect("lexicon").lines() {
        let Some((word, ipa)) = line.split_once(' ') else { continue };
        let chars: Vec<char> = word.chars().collect();
        let ipa: Vec<char> = ipa.chars().filter(|c| *c != ' ').collect();
        let default: Option<Vec<&str>> = chars.iter().map(|c| c.to_pinyin().map(|p| p.with_tone())).collect();
        match read(&chars, &ipa, &map) {
            Some(reading) if Some(&reading) != default.as_ref() => {
                kept += 1;
                println!("{word} {}", reading.join(" "));
            }
            Some(_) => {}
            None => {
                failed += 1;
                if chars.len() > 1 && failed < 3000 {
                    eprintln!("no match: {line}");
                }
            }
        }
    }
    eprintln!("{kept} kept, {failed} unmatched");
}
