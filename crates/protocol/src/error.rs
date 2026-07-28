use thiserror::Error;

#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error("buffer too short: need {need} bytes, have {have}")]
    Truncated { need: usize, have: usize },

    #[error("bad magic: expected PCFR, got {0:?}")]
    BadMagic([u8; 4]),

    #[error("unsupported protocol version: {0}")]
    UnsupportedVersion(u16),

    #[error("length prefix mismatch: declared {declared}, actual payload {actual}")]
    LengthMismatch { declared: u32, actual: usize },

    #[error("point count overflow / inconsistent size")]
    PointCountInconsistent,

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}
