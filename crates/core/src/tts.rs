use crate::{Error, Result, audio, lexicon::Lexicon, text, user, voices::Voice};
use sherpa_onnx::{GenerationConfig, OfflineTts, OfflineTtsConfig, OfflineTtsKokoroModelConfig, OfflineTtsModelConfig};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Bump when the same text would produce different audio, so old cache files are ignored.
pub const PIPELINE: &str = "kokoro-multi-lang-v1_0/2";

pub struct Engine(OfflineTts);

impl Engine {
    pub fn load(dir: &Path) -> Result<Self> {
        let file = |name: &str| dir.join(name).to_string_lossy().into_owned();
        let config = OfflineTtsConfig {
            model: OfflineTtsModelConfig {
                kokoro: OfflineTtsKokoroModelConfig {
                    model: Some(file("model.onnx")),
                    voices: Some(file("voices.bin")),
                    tokens: Some(file("tokens.txt")),
                    lexicon: Some(format!("{},{}", file("lexicon-us-en.txt"), file("lexicon-zh.txt"))),
                    length_scale: 1.0,
                    ..Default::default()
                },
                num_threads: 4,
                ..Default::default()
            },
            ..Default::default()
        };
        match OfflineTts::create(&config) {
            Some(tts) if tts.sample_rate() == audio::SAMPLE_RATE as i32 => Ok(Self(tts)),
            _ => user(
                "The voice model could not be opened. Delete it and download it again in Settings.",
                "Không mở được model giọng. Hãy xóa và tải lại trong Cài đặt.",
            ),
        }
    }

    /// Read one line of the script.
    pub fn speak(
        &self,
        line: &str,
        voice: &Voice,
        speed: f32,
        lexicon: &Lexicon,
        cancel: &AtomicBool,
    ) -> Result<Vec<f32>> {
        let chunks = text::chunks(line);
        let mut out: Vec<f32> = vec![];
        let mut pause = 0.0;
        for chunk in &chunks {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            let speech = audio::trim(&self.generate(&lexicon.phonemes(&chunk.text), voice.speaker, speed)?);
            if !speech.is_empty() {
                if !out.is_empty() {
                    out.extend(audio::silence(pause));
                }
                out.extend(speech);
            }
            pause = chunk.pause;
        }
        if out.is_empty() {
            return user("This line has nothing that can be read", "Câu này không có chữ nào đọc được");
        }
        audio::level(&mut out);
        Ok(out)
    }

    fn generate(&self, phonemes: &str, sid: i32, speed: f32) -> Result<Vec<f32>> {
        let codepoints = phonemes.chars().map(|c| c as i32).collect();
        let config = GenerationConfig {
            sid,
            speed,
            silence_scale: 1.0,
            phoneme_codepoints: Some(vec![codepoints]),
            ..Default::default()
        };
        match self.0.generate_with_config("", &config, None::<fn(&[f32], f32) -> bool>) {
            Some(audio) if !audio.samples().is_empty() => Ok(audio.samples().to_vec()),
            _ => user("The model could not read this line", "Model không đọc được câu này"),
        }
    }
}
