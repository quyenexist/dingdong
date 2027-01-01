//! Splits a line into tokens for display, with pinyin over each Chinese character.
use crate::numbers::is_han;
use crate::text::{BREAK, is_break};
use pinyin::ToPinyin;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::LazyLock;
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Token {
    pub text: String,
    pub pinyin: Option<String>,
    /// Character position in the line, used to add or remove a break before this token.
    pub at: usize,
    pub is_break: bool,
}

static WORDS: LazyLock<(HashMap<&str, &str>, usize)> = LazyLock::new(|| {
    let map: HashMap<&str, &str> =
        include_str!("../data/pinyin.txt").lines().filter_map(|l| l.split_once(' ')).collect();
    let longest = map.keys().map(|w| w.chars().count()).max().unwrap_or(1);
    (map, longest)
});

pub fn tokens(line: &str) -> Vec<Token> {
    let chars: Vec<char> = line.chars().collect();
    let mut out: Vec<Token> = vec![];
    let mut i = 0;
    while i < chars.len() {
        if is_break(&chars, i) {
            out.push(Token { text: BREAK.into(), pinyin: None, at: i, is_break: true });
            i += 1;
        } else if is_han(chars[i]) {
            let run = chars[i..].iter().take_while(|c| is_han(**c)).count();
            for (offset, reading) in read_run(&chars[i..i + run]).into_iter().enumerate() {
                out.push(Token { text: chars[i + offset].into(), pinyin: reading, at: i + offset, is_break: false });
            }
            i += run;
        } else {
            // A word with its trailing space, so lines can wrap between words.
            let start = i;
            while i < chars.len() && !is_break(&chars, i) && !is_han(chars[i]) {
                i += 1;
                if chars[i - 1].is_whitespace() {
                    break;
                }
            }
            out.push(Token { text: chars[start..i].iter().collect(), pinyin: None, at: start, is_break: false });
        }
    }
    out
}

fn read_run(run: &[char]) -> Vec<Option<String>> {
    let (words, longest) = &*WORDS;
    let mut out = vec![];
    while out.len() < run.len() {
        let rest = &run[out.len()..];
        let hit = (1..=rest.len().min(*longest)).rev().find_map(|len| {
            let word: String = rest[..len].iter().collect();
            words.get(word.as_str())
        });
        match hit {
            Some(reading) => out.extend(reading.split(' ').map(|r| Some(r.to_string()))),
            None => out.push(rest[0].to_pinyin().map(|p| p.with_tone().to_string())),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> String {
        tokens(line).into_iter().filter_map(|t| t.pinyin).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn picks_the_reading_by_word() {
        assert_eq!(read("银行"), "yín háng");
        assert_eq!(read("很重要"), "hěn zhòng yào");
        assert_eq!(read("我觉得"), "wǒ jué de");
        assert_eq!(read("睡觉了"), "shuì jiào le");
        assert_eq!(read("音乐和快乐"), "yīn yuè hé kuài lè");
        assert_eq!(read("长大"), "zhǎng dà");
        assert_eq!(read("女孩不去"), "nǚ hái bù qù");
    }

    #[test]
    fn keeps_every_character_and_its_position() {
        let line = "我/喜欢 iced latte，好吗？";
        let all = tokens(line);
        assert_eq!(all.iter().map(|t| t.text.as_str()).collect::<String>(), line);
        assert!(all[1].is_break);
        for t in &all {
            assert!(line.chars().skip(t.at).collect::<String>().starts_with(&t.text));
        }
    }
}
