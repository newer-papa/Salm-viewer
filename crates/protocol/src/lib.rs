//! Frame protocol for slam-viewer.
//!
//! Wire layout (little-endian):
//! ```text
//! u32 length_prefix  // bytes after this field
//! [Header]
//!   magic: b"PCFR"
//!   version: u16
//!   frame_id: u64
//!   timestamp_ns: u64
//!   pose: x,y,z,qx,qy,qz,qw  (f32 each, position in cm)
//!   point_count: u32
//!   flags: u32
//! [Points]
//!   each: x,y,z,intensity,angle (f32 each, cm / unitless)
//! ```

mod codec;
mod error;
mod frame;
mod pose;

pub use codec::{
    decode_frame, decode_payload, encode_frame, encode_payload, payload_byte_len, FRAME_MAGIC,
    PROTOCOL_VERSION,
};
pub use error::ProtocolError;
pub use frame::{Frame, Point, PointCloudFrame};
pub use pose::Pose;

/// Point cloud coordinate frame convention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PointFrame {
    /// Points already in world / map coordinates.
    #[default]
    World,
    /// Points in sensor (TOF) frame; viewer transforms using pose + TOF offset.
    Sensor,
}

/// Layout description stored in session meta / settings.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PointFieldLayout {
    pub has_intensity: bool,
    pub has_angle: bool,
    /// Bytes per point on disk / wire for this layout.
    pub bytes_per_point: u32,
}

impl Default for PointFieldLayout {
    fn default() -> Self {
        Self {
            has_intensity: true,
            has_angle: true,
            bytes_per_point: 20, // 5 * f32
        }
    }
}

/// Header flags bitfield.
pub mod flags {
    pub const HAS_INTENSITY: u32 = 1 << 0;
    pub const HAS_ANGLE: u32 = 1 << 1;
}
