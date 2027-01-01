//! Turns a written line into what the voice model should read.
use crate::numbers::{is_han, spell_out};
use std::collections::HashSet;

/// Marks a light pause chosen by the user inside a line.
pub const BREAK: char = '/';

const PAUSE_COMMA: f32 = 0.28;
const PAUSE_SENTENCE: f32 = 0.45;
/// Kokoro reads very short fragments badly, so shorter clauses stay with their neighbour.
const MIN_CLAUSE: usize = 5;

/// One chunk to synthesize, then the silence that follows it when another chunk comes after.
#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    pub text: String,
    pub pause: f32,
}

/// English words the model can pronounce.
#[derive(Default)]
pub struct Lexicon(HashSet<String>);

impl Lexicon {
    pub fn parse(source: &str) -> Self {
        Self(source.lines().filter_map(|l| l.split_once(' ')).map(|(w, _)| w.to_lowercase()).collect())
    }

    fn has(&self, word: &str) -> bool {
        self.0.contains(&word.to_lowercase().replace('’', "'"))
    }

    /// Rewrite a word the model does not know, or report it when letters are the only option.
    fn respell(&self, word: &str) -> Respelled {
        if self.has(word) || word.split('-').all(|p| !p.is_empty() && self.has(p)) {
            return Respelled::Known(word.into());
        }
        if word.len() > 1 && word.chars().all(|c| c.is_ascii_uppercase()) {
            return Respelled::Known(letters(word));
        }
        // iPhone, WiFi, YouTube: two known words written as one. Prefer the longest first half.
        let cuts: Vec<usize> = word.char_indices().map(|(i, _)| i).skip(1).collect();
        for camel_only in [true, false] {
            for &cut in cuts.iter().rev() {
                let (a, b) = word.split_at(cut);
                let camel = b.starts_with(|c: char| c.is_uppercase());
                let long_enough = a.len() > 2 && b.len() > 2;
                if (if camel_only { camel } else { long_enough }) && self.has(a) && self.has(b) {
                    return Respelled::Known(format!("{a} {b}"));
                }
            }
        }
        if word.len() <= 3 {
            return Respelled::Known(letters(word));
        }
        Respelled::Unknown(letters(word))
    }
}

enum Respelled {
    Known(String),
    Unknown(String),
}

fn letters(word: &str) -> String {
    word.chars().filter(char::is_ascii_alphabetic).map(String::from).collect::<Vec<_>>().join(" ")
}

fn is_word_char(c: char) -> bool {
    c.is_alphabetic() && !is_han(c) || matches!(c, '\'' | '’' | '-')
}

/// Words that will be spelled letter by letter because no pronunciation is known.
pub fn unknown_words(line: &str, lexicon: &Lexicon) -> Vec<String> {
    let mut unknown = vec![];
    for word in line.split(|c| !is_word_char(c)).map(trim_word).filter(|w| !w.is_empty()) {
        if matches!(lexicon.respell(word), Respelled::Unknown(_)) && !unknown.iter().any(|w| w == word) {
            unknown.push(word.to_string());
        }
    }
    unknown
}

fn trim_word(word: &str) -> &str {
    word.trim_matches(['\'', '’', '-'])
}

/// Split a line into chunks, each read in one breath group.
pub fn chunks(line: &str, lexicon: &Lexicon) -> Vec<Chunk> {
    let spoken = respell_words(&spell_out(line), lexicon);
    let chars: Vec<char> = spoken.chars().collect();
    let mut out: Vec<Chunk> = vec![];
    let mut current = String::new();
    for (i, &c) in chars.iter().enumerate() {
        // A break mark stays inside the chunk: the model itself makes that pause, and it is light.
        current.push(if c == BREAK { ',' } else { c });
        let next = chars.get(i + 1).copied();
        let pause = match c {
            '。' | '！' | '？' | '!' | '?' | '；' | '…' => PAUSE_SENTENCE,
            '.' | ';' if next.is_none_or(char::is_whitespace) => PAUSE_SENTENCE,
            '，' | '：' => PAUSE_COMMA,
            ',' | ':' if next.is_none_or(|n| n.is_whitespace() || is_han(n)) => PAUSE_COMMA,
            _ => continue,
        };
        // Keep runs such as ?! and closing quotes with their sentence.
        if next.is_some_and(|n| "。！？!?…”’\"』」）).".contains(n)) {
            continue;
        }
        if pause == PAUSE_COMMA && (weight(&current) < MIN_CLAUSE || clause_ahead(&chars[i + 1..]) < MIN_CLAUSE) {
            continue;
        }
        push_chunk(&mut out, &mut current, pause);
    }
    push_chunk(&mut out, &mut current, 0.0);
    out
}

fn push_chunk(out: &mut Vec<Chunk>, current: &mut String, pause: f32) {
    let text = current.trim().trim_start_matches([',', ' ']).to_string();
    current.clear();
    if text.chars().any(char::is_alphabetic) {
        out.push(Chunk { text, pause });
    }
}

/// Length in Han characters, where an English word counts as two.
fn weight(text: &str) -> usize {
    let han = text.chars().filter(|&c| is_han(c)).count();
    han + 2 * text.split(|c| !is_word_char(c)).filter(|w| !trim_word(w).is_empty()).count()
}

fn clause_ahead(rest: &[char]) -> usize {
    let clause: String = rest.iter().take_while(|c| !"，。！？；：,!?;:.".contains(**c)).collect();
    weight(&clause)
}

/// Respell unknown words and put spaces around English inside Chinese. Without the spaces the
/// model blends the two and ruins the Chinese characters next to the English word.
fn respell_words(text: &str, lexicon: &Lexicon) -> String {
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    for c in text.chars().chain(['\0']) {
        if is_word_char(c) {
            word.push(c);
            continue;
        }
        if !trim_word(&word).is_empty() {
            if out.ends_with(is_han) {
                out.push(' ');
            }
            match lexicon.respell(trim_word(&word)) {
                Respelled::Known(w) | Respelled::Unknown(w) => out.push_str(&w),
            }
            if is_han(c) {
                out.push(' ');
            }
        } else if !word.is_empty() {
            out.push(' ');
        }
        word.clear();
        if c != '\0' {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lexicon() -> Lexicon {
        Lexicon::parse("project x\ni x\nphone x\nyou x\ntube x\nthanks x\nfor x\nhaving x\nme x\nlatte x\na x\nplease x\nhi x\ni've x")
    }

    fn texts(line: &str) -> Vec<String> {
        chunks(line, &lexicon()).into_iter().map(|c| c.text).collect()
    }

    #[test]
    fn long_chinese_sentence_stays_whole() {
        let line = "我昨天在咖啡馆遇到了一个很久没见的大学同学。";
        assert_eq!(texts(line), [line]);
    }

    #[test]
    fn splits_sentences_and_long_clauses_only() {
        assert_eq!(texts("你好，欢迎来到我们的节目。今天很冷！"), ["你好，欢迎来到我们的节目。", "今天很冷！"]);
        let parts = chunks("因为昨天睡得太晚，所以今天起不来。", &lexicon());
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].pause, PAUSE_COMMA);
        assert_eq!(texts("真的吗？！我不信。"), ["真的吗？！", "我不信。"]);
        assert_eq!(texts("Thanks for having me! Hi."), ["Thanks for having me!", "Hi."]);
    }

    #[test]
    fn break_marks_become_light_commas() {
        assert_eq!(texts("我昨天/在咖啡馆"), ["我昨天,在咖啡馆"]);
    }

    #[test]
    fn english_inside_chinese_gets_spaces() {
        assert_eq!(texts("这个project很好"), ["这个 project 很好"]);
    }

    #[test]
    fn unknown_words_are_respelled_not_dropped() {
        assert_eq!(texts("买iPhone和USB"), ["买 i Phone 和 U S B"]);
        assert_eq!(texts("YouTube"), ["You Tube"]);
        assert_eq!(unknown_words("I've 见 Quyen，USB", &lexicon()), ["Quyen"]);
        assert_eq!(texts("Quyen"), ["Q u y e n"]);
    }

    #[test]
    fn punctuation_alone_makes_no_chunk() {
        assert!(chunks("……。", &lexicon()).is_empty());
    }
}
