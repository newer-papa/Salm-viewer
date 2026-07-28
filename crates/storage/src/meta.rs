use protocol::{PointFieldLayout, PointFrame, PROTOCOL_VERSION};
use serde::{Deserialize, Serialize};

/// Robot / TOF geometry stored in session meta (cm).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RobotConfig {
    pub robot_radius: f32,
    pub tof_offset_x: f32,
    pub tof_offset_y: f32,
    /// Optional yaw offset of TOF relative to robot heading (rad).
    pub tof_yaw_offset: f32,
}

impl Default for RobotConfig {
    fn default() -> Self {
        Self {
            robot_radius: 17.5,
            tof_offset_x: 0.0,
            tof_offset_y: 0.0,
            tof_yaw_offset: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionMeta {
    pub unit: String,
    pub protocol_version: u16,
    pub robot: RobotConfig,
    pub point_layout: PointFieldLayout,
    pub point_frame: PointFrame,
    pub created_at_unix_ms: u64,
    pub name: String,
}

impl SessionMeta {
    pub fn new(name: impl Into<String>, robot: RobotConfig) -> Self {
        Self {
            unit: "cm".into(),
            protocol_version: PROTOCOL_VERSION,
            robot,
            point_layout: PointFieldLayout::default(),
            point_frame: PointFrame::World,
            created_at_unix_ms: now_unix_ms(),
            name: name.into(),
        }
    }
}

fn now_unix_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
