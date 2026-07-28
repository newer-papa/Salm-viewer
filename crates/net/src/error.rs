use thiserror::Error;

#[derive(Debug, Error)]
pub enum NetError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),

    #[error("protocol: {0}")]
    Protocol(#[from] protocol::ProtocolError),

    #[error("disconnected")]
    Disconnected,

    #[error("not running")]
    NotRunning,
}
