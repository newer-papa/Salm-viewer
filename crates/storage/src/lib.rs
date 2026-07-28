//! Session storage: meta.json + index.sqlite + points.bin

mod error;
mod meta;
mod session;

pub use error::StorageError;
pub use meta::{RobotConfig, SessionMeta};
pub use session::{FrameIndexRow, SessionReader, SessionWriter};
