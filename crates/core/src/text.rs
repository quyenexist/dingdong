//! Turns a written line into what the voice model should read.
use crate::lexicon::{is_word_char, trim_word};
use crate::numbers::{is_han, spell_out};

/// Marks a light pause chosen by the user inside a line.
pub const BREAK: char = '/';

/// A slash between two letters or digits, as in "and/or" and "1/2", is just a slash.
/// `BreakInput.tsx` draws marks by the same rule.
pub fn is_break(chars: &[char], at: usize) -> bool {
    let joins = |i: Option<usize>| i.and_then(|i| chars.get(i)).is_some_and(|c| c.is_alphanumeric() && !is_han(*c));
    chars.get(at) == Some(&BREAK) && !(joins(at.checked_sub(1)) && joins(Some(at + 1)))
}

/// Plain slashes are not read aloud, they only keep the words apart.
fn without_plain_slashes(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let keep = |i: usize| chars[i] != BREAK || is_break(&chars, i);
    (0..chars.len()).map(|i| if keep(i) { chars[i] } else { ' ' }).collect()
}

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

/// Split a line into chunks, each read in one breath group.
pub fn chunks(line: &str) -> Vec<Chunk> {
    let chars: Vec<char> = spell_out(&without_plain_slashes(line)).chars().collect();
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
    han + 2 * text.split(|c| !is_word_char(c)).filter_map(trim_word).count()
}

fn clause_ahead(rest: &[char]) -> usize {
    let clause: String = rest.iter().take_while(|c| !"，。！？；：,!?;:.".contains(**c)).collect();
    weight(&clause)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(line: &str) -> Vec<String> {
        chunks(line).into_iter().map(|c| c.text).collect()
    }

    #[test]
    fn long_chinese_sentence_stays_whole() {
        let line = "我昨天在咖啡馆遇到了一个很久没见的大学同学。";
        assert_eq!(texts(line), [line]);
    }

    #[test]
    fn splits_sentences_and_long_clauses_only() {
        assert_eq!(texts("你好，欢迎来到我们的节目。今天很冷！"), ["你好，欢迎来到我们的节目。", "今天很冷！"]);
        let parts = chunks("因为昨天睡得太晚，所以今天起不来。");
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
    fn plain_slashes_are_not_breaks() {
        let breaks = |line: &str| {
            let chars: Vec<char> = line.chars().collect();
            (0..chars.len()).filter(|&i| is_break(&chars, i)).collect::<Vec<_>>()
        };
        assert_eq!(breaks("我昨天/在家"), [3]);
        assert_eq!(breaks("and/or 1/2"), [0usize; 0]);
        assert_eq!(breaks("hello /there/"), [6, 12]);
        assert_eq!(breaks("/好//的"), [0, 2, 3]);
        assert_eq!(texts("and/or"), ["and or"]);
        assert_eq!(texts("有1/2个"), ["有一 两个"]);
    }

    #[test]
    fn punctuation_alone_makes_no_chunk() {
        assert!(chunks("……。").is_empty());
    }
}
