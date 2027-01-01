//! Turns text into the phonemes Kokoro reads.
//!
//! The library can do this too, but it silently drops words missing from its lexicon, and the
//! English lexicon lacks common inflected forms such as "questions" and "wanted".
use crate::Result;
use crate::numbers::is_han;
use std::collections::HashMap;
use std::path::Path;

/// Vowels after which American English softens a final t, as in "waiting".
const FLAPS: &str = "AIOWYiuæɑəɛɪɹʊʌ";
const DOUBLED: &str = "bcdgklmnprstvxz";

#[derive(Default)]
pub struct Lexicon {
    en: HashMap<Box<str>, Box<str>>,
    zh: HashMap<Box<str>, Box<str>>,
    longest_zh: usize,
}

enum Reading {
    Known(String),
    Spelled(String),
}

fn entries(source: &str) -> HashMap<Box<str>, Box<str>> {
    let mut map = HashMap::new();
    for (word, phones) in source.lines().filter_map(|l| l.split_once(' ')) {
        map.entry(word.into()).or_insert_with(|| phones.replace(' ', "").into());
    }
    map
}

impl Lexicon {
    pub fn load(model_dir: &Path) -> Result<Self> {
        let read = |name: &str| std::fs::read_to_string(model_dir.join(name));
        Ok(Self::parse(&read("lexicon-us-en.txt")?, &read("lexicon-zh.txt")?))
    }

    pub fn parse(en: &str, zh: &str) -> Self {
        let zh = entries(zh);
        let longest_zh = zh.keys().map(|w| w.chars().count()).max().unwrap_or(1);
        Self { en: entries(en), zh, longest_zh }
    }

    /// Phonemes for a chunk of text whose numbers are already spelled out.
    pub fn phonemes(&self, text: &str) -> String {
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::new();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if is_han(c) {
                let run: Vec<char> = chars[i..].iter().copied().take_while(|c| is_han(*c)).collect();
                // Without this space the model ruins the characters next to an English word.
                if out.ends_with(char::is_alphabetic) {
                    out.push(' ');
                }
                self.read_han(&run, &mut out);
                i += run.len();
            } else if is_word_char(c) {
                let end = i + chars[i..].iter().take_while(|c| is_word_char(**c)).count();
                let word: String = chars[i..end].iter().collect();
                if !out.is_empty() && !out.ends_with([' ', '(', '“', '"']) {
                    out.push(' ');
                }
                if let Some(word) = trim_word(&word) {
                    let next: String =
                        chars[end..].iter().skip_while(|c| **c == ' ').take_while(|c| is_word_char(**c)).collect();
                    out.push_str(&self.read_in_sentence(word, &next));
                }
                i = end;
            } else {
                match c {
                    '，' | '、' | '：' | ',' | ':' | '/' => push_mark(&mut out, ","),
                    '。' | '.' => push_mark(&mut out, "."),
                    '！' | '!' => push_mark(&mut out, "!"),
                    '？' | '?' => push_mark(&mut out, "?"),
                    '；' | ';' => push_mark(&mut out, ";"),
                    '…' => push_mark(&mut out, "…"),
                    '—' | '–' => push_mark(&mut out, "—"),
                    _ if c.is_whitespace() && !out.is_empty() && !out.ends_with(' ') => out.push(' '),
                    _ => {}
                }
                i += 1;
            }
        }
        out.trim_end().to_string()
    }

    /// Words that will be spelled letter by letter because no pronunciation is known.
    pub fn unknown_words(&self, line: &str) -> Vec<String> {
        let mut unknown: Vec<String> = vec![];
        for word in line.split(|c| !is_word_char(c)).filter_map(trim_word) {
            if matches!(self.read_word(word), Reading::Spelled(_)) && !unknown.iter().any(|w| w == word) {
                unknown.push(word.into());
            }
        }
        unknown
    }

    /// Longest match first, the same way the lexicon was designed to be used.
    fn read_han(&self, run: &[char], out: &mut String) {
        let mut i = 0;
        while i < run.len() {
            let hit = (1..=self.longest_zh.min(run.len() - i)).rev().find_map(|len| {
                let word: String = run[i..i + len].iter().collect();
                self.zh.get(word.as_str()).map(|p| (len, p))
            });
            if let Some((_, phones)) = hit {
                out.push_str(phones);
            }
            i += hit.map_or(1, |(len, _)| len);
        }
    }

    /// Small words change with their neighbour: "the apple" and "the book".
    fn read_in_sentence(&self, word: &str, next: &str) -> String {
        let next = trim_word(next).map(|w| self.read_word(w).into_string()).unwrap_or_default();
        let before_vowel = next.trim_start_matches(['ˈ', 'ˌ']).starts_with(|c| "AIOWYaeiouæɑɐɔəɛɜɪʊʌᵻ".contains(c));
        match word.to_lowercase().as_str() {
            "a" if !next.is_empty() => "ɐ".into(),
            "an" if !next.is_empty() => "ɐn".into(),
            "the" if !before_vowel => "ðə".into(),
            "to" if !next.is_empty() => if before_vowel { "tʊ" } else { "tə" }.into(),
            _ => self.read_word(word).into_string(),
        }
    }

    fn read_word(&self, word: &str) -> Reading {
        let lower = word.to_lowercase().replace('’', "'");
        if let Some(phones) = self.known(&lower) {
            return Reading::Known(phones);
        }
        if lower.contains('-') {
            let parts: Vec<Reading> = word.split('-').filter_map(trim_word).map(|p| self.read_word(p)).collect();
            let spelled = parts.iter().any(|p| matches!(p, Reading::Spelled(_)));
            let joined = parts.into_iter().map(Reading::into_string).collect::<Vec<_>>().join(" ");
            return if spelled { Reading::Spelled(joined) } else { Reading::Known(joined) };
        }
        let letters = self.letters(&lower);
        if word.len() <= 3 || word.chars().all(|c| c.is_ascii_uppercase()) {
            return Reading::Known(letters);
        }
        match self.two_words(word) {
            Some(phones) => Reading::Known(phones),
            None => Reading::Spelled(letters),
        }
    }

    /// iPhone, YouTube, coworking: two known words written as one. Prefers the longest first half.
    fn two_words(&self, word: &str) -> Option<String> {
        let cuts: Vec<usize> = word.char_indices().skip(1).map(|(i, _)| i).collect();
        [true, false].into_iter().find_map(|camel_only| {
            cuts.iter().rev().find_map(|&cut| {
                let (a, b) = word.split_at(cut);
                let allowed = if camel_only { b.starts_with(char::is_uppercase) } else { a.len() > 2 && b.len() > 2 };
                let pair = (self.known(&a.to_lowercase())?, self.known(&b.to_lowercase())?);
                allowed.then(|| format!("{} {}", pair.0, pair.1))
            })
        })
    }

    fn letters(&self, word: &str) -> String {
        let names = word.chars().filter_map(|c| self.en.get(c.to_string().as_str()));
        names.map(|n| &**n).collect::<Vec<_>>().join(" ")
    }

    fn known(&self, word: &str) -> Option<String> {
        let get = |w: &str| self.en.get(w).map(|p| p.to_string());
        get(word).or_else(|| self.plural(word)).or_else(|| self.past(word)).or_else(|| self.gerund(word))
    }

    /// A base word of at least two letters, optionally with the y or e that the ending replaced.
    fn base(&self, stem: &str, restore: &[&str]) -> Option<String> {
        if stem.len() < 2 || !stem.is_ascii() {
            return None;
        }
        let bytes = stem.as_bytes();
        let last = bytes[stem.len() - 1];
        let undoubled = bytes[stem.len() - 2] == last && DOUBLED.contains(last as char);
        let mut options: Vec<String> = restore.iter().map(|r| format!("{stem}{r}")).collect();
        if undoubled && !restore.contains(&"y") {
            options.push(stem[..stem.len() - 1].into());
        }
        options.iter().find_map(|w| self.en.get(w.as_str())).map(|p| p.to_string())
    }

    fn plural(&self, word: &str) -> Option<String> {
        let mut base = None;
        if let Some(stem) = word.strip_suffix("'s").or_else(|| word.strip_suffix("s'")) {
            base = self.known(stem);
        } else if !word.ends_with("ss") {
            base = word.strip_suffix("ies").and_then(|s| self.base(s, &["y"]));
            base = base.or_else(|| word.strip_suffix('s').and_then(|s| self.en.get(s)).map(|p| p.to_string()));
            base = base.or_else(|| word.strip_suffix("es").and_then(|s| self.en.get(s)).map(|p| p.to_string()));
        }
        let base = base?;
        let ending = match base.chars().last()? {
            'p' | 't' | 'k' | 'f' | 'θ' => "s",
            's' | 'z' | 'ʃ' | 'ʒ' | 'ʧ' | 'ʤ' => "ᵻz",
            _ => "z",
        };
        Some(base + ending)
    }

    fn past(&self, word: &str) -> Option<String> {
        let stem = word.strip_suffix("ed")?;
        let base = stem.strip_suffix('i').and_then(|s| self.base(s, &["y"])).or_else(|| self.base(stem, &["", "e"]))?;
        Some(match base.chars().last()? {
            'p' | 'k' | 'f' | 'θ' | 'ʃ' | 's' | 'ʧ' => base + "t",
            'd' => base + "ᵻd",
            't' => soften_t(&base) + "ᵻd",
            _ => base + "d",
        })
    }

    fn gerund(&self, word: &str) -> Option<String> {
        let base = self.base(word.strip_suffix("ing")?, &["", "e"])?;
        Some(soften_t(&base) + "ɪŋ")
    }
}

impl Reading {
    fn into_string(self) -> String {
        match self {
            Self::Known(s) | Self::Spelled(s) => s,
        }
    }
}

fn soften_t(phones: &str) -> String {
    match phones.strip_suffix('t') {
        Some(rest) if rest.ends_with(|c| FLAPS.contains(c)) => format!("{rest}ɾ"),
        _ => phones.into(),
    }
}

fn push_mark(out: &mut String, mark: &str) {
    let spaced = out.trim_end().len();
    out.truncate(spaced);
    if !out.is_empty() && !(mark == "," && out.ends_with(',')) {
        out.push_str(mark);
    }
}

pub fn is_word_char(c: char) -> bool {
    c.is_alphabetic() && !is_han(c) || matches!(c, '\'' | '’' | '-')
}

pub fn trim_word(word: &str) -> Option<&str> {
    Some(word.trim_matches(['\'', '’', '-'])).filter(|w| !w.is_empty())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn sample() -> Lexicon {
        let letters = "a A\ni ˈ I\nu U\ns ɛ s\nb b i\nq Q\ny W\ne i\nn ɛ n\n";
        let words = "question kwˈɛsʧᵊn\nwant wˈɑnt\nwait wˈAt\nstudy stˈʌdi\nstop stˈɑp\nmake mˈAk\nbox bˈɑks\nphone fˈOn\n\
            you ju\ntube tˈub\nthe ði\napple ˈæpᵊl\nproject pɹˈɑʤˌɛkt\ndon't dˈOnt\n";
        Lexicon::parse(&format!("{letters}{words}"), "这 ꭧɤ↘\n个 kɤ↘\n这个 ꭧɤ↘kɤ\n好 xau↓\n")
    }

    #[test]
    fn derives_inflected_forms() {
        let lexicon = sample();
        for (word, want) in [
            ("questions", "kwˈɛsʧᵊnz"),
            ("wanted", "wˈɑntᵻd"),
            ("waiting", "wˈAɾɪŋ"),
            ("studies", "stˈʌdiz"),
            ("studied", "stˈʌdid"),
            ("stopped", "stˈɑpt"),
            ("making", "mˈAkɪŋ"),
            ("boxes", "bˈɑksᵻz"),
            ("iPhone", "ˈI fˈOn"),
            ("YouTube", "ju tˈub"),
            ("Don’t", "dˈOnt"),
        ] {
            assert_eq!(lexicon.phonemes(word), want, "{word}");
        }
    }

    #[test]
    fn mixes_languages_with_spaces_and_marks() {
        let lexicon = sample();
        assert_eq!(lexicon.phonemes("这个project好，好。"), "ꭧɤ↘kɤ pɹˈɑʤˌɛkt xau↓,xau↓.");
        assert_eq!(lexicon.phonemes("the apple, the box"), "ði ˈæpᵊl, ðə bˈɑks");
    }

    #[test]
    fn unknown_words_are_spelled_and_reported() {
        let lexicon = sample();
        assert_eq!(lexicon.unknown_words("这个 Quyen，USB，questions"), ["Quyen"]);
        assert_eq!(lexicon.phonemes("USB"), "U ɛs bi");
    }
}
