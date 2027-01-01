//! All DingDong logic. The desktop shell only forwards commands and events.
pub mod app;
pub mod audio;
pub mod lexicon;
pub mod model;
pub mod numbers;
pub mod pinyin;
pub mod player;
pub mod script;
pub mod store;
pub mod text;
pub mod tts;
pub mod voices;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    User(String),
    #[error("Lỗi đọc ghi file: {0}")]
    Io(#[from] std::io::Error),
    #[error("File âm thanh hỏng: {0}")]
    Wav(#[from] hound::Error),
    #[error("Dữ liệu lưu bị hỏng: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Lỗi mạng: {0}")]
    Network(String),
    #[error("Đã hủy")]
    Cancelled,
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn user<T>(message: impl Into<String>) -> Result<T> {
    Err(Error::User(message.into()))
}
