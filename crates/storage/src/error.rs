use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),

    #[error("sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("json: {0}")]
    Json(#[from] serde_json::Error),

    #[error("protocol: {0}")]
    Protocol(#[from] protocol::ProtocolError),

    #[error("session not found: {0}")]
    NotFound(String),

    #[error("frame index out of range: {0}")]
    FrameOutOfRange(usize),

    #[error("corrupt session: {0}")]
    Corrupt(String),
}
