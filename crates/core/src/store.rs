//! Conversations and settings as JSON files, generated clips as WAV files.
use crate::cli::Provider;
use crate::listen::Check;
use crate::model::Model;
use crate::script::{Conversation, Speaker};
use crate::tts::PIPELINE;
use crate::{Language, Result, audio};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct Settings {
    pub language: Language,
    pub show_pinyin: bool,
    /// Seconds of silence between two lines.
    pub turn_pause: f32,
    pub current: Option<String>,
    /// Who writes scripts.
    pub provider: Provider,
    /// Which Claude login to use when there are several.
    pub claude_account: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::En,
            show_pinyin: true,
            turn_pause: 0.5,
            current: None,
            provider: Provider::Claude,
            claude_account: None,
        }
    }
}

pub struct Store {
    data: PathBuf,
    clips: PathBuf,
}

impl Store {
    pub fn open(data: &Path, cache: &Path) -> Result<Self> {
        let store = Self { data: data.into(), clips: cache.join("clips") };
        fs::create_dir_all(store.conversations())?;
        fs::create_dir_all(&store.clips)?;
        Ok(store)
    }

    fn conversations(&self) -> PathBuf {
        self.data.join("conversations")
    }

    pub fn model_dir(&self, model: Model) -> PathBuf {
        self.data.join("models").join(model.folder())
    }

    /// Newest first. A file that cannot be read is left in place and skipped.
    pub fn load_conversations(&self) -> Result<Vec<Conversation>> {
        let mut all: Vec<Conversation> = vec![];
        for entry in fs::read_dir(self.conversations())? {
            let path = entry?.path();
            if path.extension().is_some_and(|e| e == "json") {
                match fs::read(&path).map_err(crate::Error::from).and_then(|b| Ok(serde_json::from_slice(&b)?)) {
                    Ok(conversation) => all.push(conversation),
                    Err(e) => eprintln!("skip {}: {e}", path.display()),
                }
            }
        }
        all.sort_by(|a, b| b.id.cmp(&a.id));
        Ok(all)
    }

    pub fn save(&self, conversation: &Conversation) -> Result<()> {
        write_json(&self.conversations().join(format!("{}.json", conversation.id)), conversation)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        Ok(fs::remove_file(self.conversations().join(format!("{id}.json")))?)
    }

    pub fn load_settings(&self) -> Settings {
        let bytes = fs::read(self.data.join("settings.json")).unwrap_or_default();
        serde_json::from_slice(&bytes).unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        write_json(&self.data.join("settings.json"), settings)
    }

    pub fn clip(&self, key: &str) -> PathBuf {
        self.clips.join(format!("{key}.wav"))
    }

    pub fn clip_seconds(&self, key: &str) -> Option<f32> {
        audio::wav_seconds(&self.clip(key))
    }

    /// Result of listening to a clip, kept next to it.
    pub fn load_check(&self, key: &str) -> Option<Check> {
        serde_json::from_slice(&fs::read(self.clip(key).with_extension("json")).ok()?).ok()
    }

    pub fn save_check(&self, key: &str, check: &Check) -> Result<()> {
        write_json(&self.clip(key).with_extension("json"), check)
    }

    /// Delete clips that no conversation uses any more.
    pub fn sweep(&self, used: &HashSet<String>) -> Result<()> {
        for entry in fs::read_dir(&self.clips)? {
            let path = entry?.path();
            let key = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            if !used.contains(&key) {
                fs::remove_file(path)?;
            }
        }
        Ok(())
    }
}

/// Same text, voice and speed give the same audio, so the key names the clip.
pub fn clip_key(text: &str, speaker: &Speaker) -> String {
    let input = format!("{PIPELINE}\n{}\n{:.2}\n{text}", speaker.voice, speaker.speed);
    Sha256::digest(input).iter().take(16).map(|b| format!("{b:02x}")).collect()
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let partial = path.with_extension("partial");
    fs::write(&partial, serde_json::to_vec_pretty(value)?)?;
    Ok(fs::rename(partial, path)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversations_survive_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path(), dir.path()).unwrap();
        let sample = Conversation::sample("1".into(), Language::En);
        store.save(&sample).unwrap();
        fs::write(dir.path().join("conversations/bad.json"), "{").unwrap();
        assert_eq!(store.load_conversations().unwrap(), [sample]);
        store.delete("1").unwrap();
        assert!(store.load_conversations().unwrap().is_empty());
    }

    #[test]
    fn sweep_keeps_used_clips() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path(), dir.path()).unwrap();
        for key in ["old", "used"] {
            fs::write(store.clip(key), "x").unwrap();
        }
        store.sweep(&HashSet::from(["used".to_string()])).unwrap();
        assert!(store.clip("used").exists() && !store.clip("old").exists());
    }
}
