use serde::{Deserialize, Serialize};

use crate::pose::Pose;

/// Single lidar/TOF point. Coordinates in cm.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Point {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub intensity: f32,
    pub angle: f32,
}

/// One frame = pose + point cloud.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub frame_id: u64,
    pub timestamp_ns: u64,
    pub pose: Pose,
    pub points: Vec<Point>,
    pub flags: u32,
}

/// Alias matching design doc naming.
pub type PointCloudFrame = Frame;

impl Frame {
    pub fn new(frame_id: u64, timestamp_ns: u64, pose: Pose, points: Vec<Point>) -> Self {
        use crate::flags::{HAS_ANGLE, HAS_INTENSITY};
        Self {
            frame_id,
            timestamp_ns,
            pose,
            points,
            flags: HAS_INTENSITY | HAS_ANGLE,
        }
    }

    pub fn point_count(&self) -> u32 {
        self.points.len() as u32
    }
}
