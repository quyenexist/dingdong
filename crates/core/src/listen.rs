//! Listens to a generated clip and reports words that do not sound like the script.
use crate::numbers::{is_han, spell_out};
use crate::pinyin::tokens;
use crate::{Result, audio, user};
use serde::{Deserialize, Serialize};
use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig, OfflineSenseVoiceModelConfig};
use std::path::Path;
use ts_rs::TS;

/// Particles the recognizer often drops or swaps although the voice said them.
const WEAK: &str = "了的得地着过啊吧呢吗呀嘛哦嗯个就也一是还在有";
/// Share of letters in an English word that may differ. Accents change a few letters.
const LETTERS_WRONG: f32 = 0.6;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Check {
    /// What the recognizer heard.
    pub heard: String,
    /// Parts of the script it did not hear. Empty when the clip sounds right.
    pub misheard: Vec<String>,
}

pub struct Listener(OfflineRecognizer);

impl Listener {
    pub fn load(dir: &Path) -> Result<Self> {
        let file = |name: &str| Some(dir.join(name).to_string_lossy().into_owned());
        let mut config = OfflineRecognizerConfig::default();
        config.model_config.sense_voice = OfflineSenseVoiceModelConfig {
            model: file("model.int8.onnx"),
            language: Some("auto".into()),
            use_itn: true,
        };
        config.model_config.tokens = file("tokens.txt");
        config.model_config.num_threads = 4;
        match OfflineRecognizer::create(&config) {
            Some(recognizer) => Ok(Self(recognizer)),
            None => user(
                "The listening model could not be opened. Delete it and download it again in Settings.",
                "Không mở được model nghe. Hãy xóa và tải lại trong Cài đặt.",
            ),
        }
    }

    pub fn check(&self, line: &str, samples: &[f32]) -> Check {
        let stream = self.0.create_stream();
        stream.accept_waveform(audio::SAMPLE_RATE as i32, samples);
        self.0.decode(&stream);
        let heard = stream.get_result().map(|r| r.text.trim().to_string()).unwrap_or_default();
        Check { misheard: misheard(line, &heard), heard }
    }
}

#[derive(Debug, PartialEq)]
struct Sound {
    /// Toneless pinyin for a Chinese character, one letter for English.
    sound: String,
    source: char,
    /// Which English word a letter belongs to.
    word: Option<usize>,
}

/// Compare by sound, so homophones count as correct.
fn sounds(text: &str) -> Vec<Sound> {
    let mut out = vec![];
    let (mut word, mut in_word) = (0, false);
    for token in tokens(&spell_out(text)) {
        if let Some(pinyin) = token.pinyin {
            in_word = false;
            out.extend(token.text.chars().map(|source| Sound { sound: toneless(&pinyin), source, word: None }));
            continue;
        }
        for c in token.text.chars() {
            if c.is_alphabetic() && !is_han(c) {
                word += usize::from(!in_word);
                in_word = true;
                out.push(Sound { sound: c.to_lowercase().collect(), source: c, word: Some(word) });
            } else {
                in_word = matches!(c, '\'' | '’') && in_word;
            }
        }
    }
    out
}

fn toneless(pinyin: &str) -> String {
    pinyin
        .chars()
        .map(|c| match c {
            'ā' | 'á' | 'ǎ' | 'à' => 'a',
            'ē' | 'é' | 'ě' | 'è' | 'ê' => 'e',
            'ī' | 'í' | 'ǐ' | 'ì' => 'i',
            'ō' | 'ó' | 'ǒ' | 'ò' => 'o',
            'ū' | 'ú' | 'ǔ' | 'ù' => 'u',
            'ǖ' | 'ǘ' | 'ǚ' | 'ǜ' => 'ü',
            _ => c,
        })
        .collect()
}

/// Mark which expected sounds were heard, using the cheapest alignment.
fn matched(expected: &[Sound], heard: &[Sound]) -> Vec<bool> {
    let (n, m) = (expected.len(), heard.len());
    let same = |i: usize, j: usize| {
        expected[i].word.is_some() == heard[j].word.is_some() && expected[i].sound == heard[j].sound
    };
    let mut cost = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..=n).rev() {
        for j in (0..=m).rev() {
            cost[i][j] = match (i == n, j == m) {
                (true, _) => m - j,
                (_, true) => n - i,
                _ => (cost[i + 1][j + 1] + usize::from(!same(i, j))).min(cost[i + 1][j] + 1).min(cost[i][j + 1] + 1),
            };
        }
    }
    let mut out = vec![false; n];
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if cost[i][j] == cost[i + 1][j + 1] + usize::from(!same(i, j)) {
            out[i] = same(i, j);
            i += 1;
            j += 1;
        } else if cost[i][j] == cost[i + 1][j] + 1 {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

fn misheard(line: &str, heard: &str) -> Vec<String> {
    let expected = sounds(line);
    let ok = matched(&expected, &sounds(heard));
    let mut out = vec![];
    let mut i = 0;
    while i < expected.len() {
        let start = i;
        if let Some(word) = expected[i].word {
            while i < expected.len() && expected[i].word == Some(word) {
                i += 1;
            }
            let wrong = ok[start..i].iter().filter(|ok| !**ok).count() as f32;
            if wrong / (i - start) as f32 > LETTERS_WRONG {
                out.push(expected[start..i].iter().map(|s| s.source).collect());
            }
        } else if ok[i] {
            i += 1;
        } else {
            while i < expected.len() && expected[i].word.is_none() && !ok[i] {
                i += 1;
            }
            let run: String = expected[start..i].iter().map(|s| s.source).collect();
            if run.chars().any(|c| !WEAK.contains(c)) {
                out.push(run);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn homophones_numbers_and_particles_are_fine() {
        for (line, heard) in [
            ("我们聊一聊人工智能。", "我们聊医疗人工智能"),
            ("我买了2个苹果，15000块。", "我买了两个苹果，15000块。"),
            ("遇到了一个同学", "遇到一个同学。"),
            ("I've got 3 questions.", "I've got three questions"),
            ("这个weekend你有空吗", "这个 wekend 你有空吗？"),
        ] {
            assert_eq!(misheard(line, heard), Vec::<String>::new(), "{line}");
        }
    }

    #[test]
    fn wrong_words_are_named() {
        assert_eq!(misheard("很久没见的大学同学。", "很久没见的大学童"), ["学"]);
        assert_eq!(misheard("我觉得这个 project 很有意思", "我觉得这个but很有意思"), ["project"]);
        assert_eq!(misheard("你好", ""), ["你好"]);
    }
}
