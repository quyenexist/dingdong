//! All DingDong logic. The desktop shell only forwards commands and events.
pub mod app;
pub mod audio;
pub mod cli;
pub mod lexicon;
pub mod listen;
pub mod model;
pub mod numbers;
pub mod pinyin;
pub mod player;
pub mod script;
pub mod store;
pub mod text;
pub mod tts;
pub mod voices;
pub mod writer;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Language of the app itself, not of the conversations.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Language {
    #[default]
    En,
    Vi,
}

impl Language {
    pub fn pick<'a>(self, en: &'a str, vi: &'a str) -> &'a str {
        match self {
            Self::En => en,
            Self::Vi => vi,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Something the user can act on, worded in both languages.
    #[error("{en}")]
    User { en: String, vi: String },
    #[error("File error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Broken audio file: {0}")]
    Wav(#[from] hound::Error),
    #[error("Broken saved data: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Network error: {0}")]
    Network(String),
    #[error("Cancelled")]
    Cancelled,
}

impl Error {
    pub fn text(&self, language: Language) -> String {
        if language == Language::En {
            return self.to_string();
        }
        match self {
            Self::User { vi, .. } => vi.clone(),
            Self::Io(e) => format!("Lỗi đọc ghi file: {e}"),
            Self::Wav(e) => format!("File âm thanh hỏng: {e}"),
            Self::Json(e) => format!("Dữ liệu lưu bị hỏng: {e}"),
            Self::Network(e) => format!("Lỗi mạng: {e}"),
            Self::Cancelled => "Đã hủy".into(),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn user<T>(en: impl Into<String>, vi: impl Into<String>) -> Result<T> {
    Err(Error::User { en: en.into(), vi: vi.into() })
}
