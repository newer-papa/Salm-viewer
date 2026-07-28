//! TCP client: reconnect, length-prefixed frames, bounded receive queue.

mod client;
mod error;
mod queue;

pub use client::{ConnectionEvent, NetHandle, NetStats};
pub use error::NetError;
pub use queue::BoundedFrameQueue;
