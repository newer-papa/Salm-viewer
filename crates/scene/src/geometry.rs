use protocol::Pose;
use storage::RobotConfig;

/// Circular robot body + single TOF mount.
#[derive(Debug, Clone)]
pub struct RobotGeometry {
    pub radius_cm: f32,
    pub tof_offset_x: f32,
    pub tof_offset_y: f32,
    pub tof_yaw_offset: f32,
}

impl From<&RobotConfig> for RobotGeometry {
    fn from(c: &RobotConfig) -> Self {
        Self {
            radius_cm: c.robot_radius,
            tof_offset_x: c.tof_offset_x,
            tof_offset_y: c.tof_offset_y,
            tof_yaw_offset: c.tof_yaw_offset,
        }
    }
}

impl Default for RobotGeometry {
    fn default() -> Self {
        Self::from(&RobotConfig::default())
    }
}

/// World-space TOF position and yaw given robot pose.
/// `p = R(yaw) * tof_offset + t`
pub fn tof_world_pose(robot_pose: &Pose, geom: &RobotGeometry) -> (f32, f32, f32) {
    let yaw = robot_pose.yaw() + geom.tof_yaw_offset;
    let c = yaw.cos();
    let s = yaw.sin();
    let ox = geom.tof_offset_x;
    let oy = geom.tof_offset_y;
    let wx = c * ox - s * oy + robot_pose.x;
    let wy = s * ox + c * oy + robot_pose.y;
    let wyaw = yaw;
    (wx, wy, wyaw)
}

/// Polyline of historical poses (xy in cm).
#[derive(Debug, Clone, Default)]
pub struct Trajectory {
    pub points: Vec<(f32, f32)>,
    /// Accumulated path length from start (cm).
    pub lengths: Vec<f32>,
}

impl Trajectory {
    pub fn clear(&mut self) {
        self.points.clear();
        self.lengths.clear();
    }

    pub fn push_pose(&mut self, pose: &Pose) {
        let xy = (pose.x, pose.y);
        let len = if let Some(&(lx, ly)) = self.points.last() {
            let prev_len = self.lengths.last().copied().unwrap_or(0.0);
            let dx = xy.0 - lx;
            let dy = xy.1 - ly;
            prev_len + (dx * dx + dy * dy).sqrt()
        } else {
            0.0
        };
        self.points.push(xy);
        self.lengths.push(len);
    }

    pub fn path_length_at(&self, index: usize) -> f32 {
        self.lengths.get(index).copied().unwrap_or(0.0)
    }

    pub fn total_length(&self) -> f32 {
        self.lengths.last().copied().unwrap_or(0.0)
    }

    /// Rebuild from a slice of poses (e.g. after loading session index).
    pub fn from_poses<'a>(poses: impl IntoIterator<Item = &'a Pose>) -> Self {
        let mut t = Self::default();
        for p in poses {
            t.push_pose(p);
        }
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::Pose;

    #[test]
    fn tof_offset_world() {
        let pose = Pose::from_xy_yaw(100.0, 200.0, 0.0);
        let geom = RobotGeometry {
            radius_cm: 17.5,
            tof_offset_x: 10.0,
            tof_offset_y: 5.0,
            tof_yaw_offset: 0.0,
        };
        let (wx, wy, _) = tof_world_pose(&pose, &geom);
        assert!((wx - 110.0).abs() < 1e-4);
        assert!((wy - 205.0).abs() < 1e-4);
    }

    #[test]
    fn tof_rotated() {
        let pose = Pose::from_xy_yaw(0.0, 0.0, std::f32::consts::FRAC_PI_2);
        let geom = RobotGeometry {
            radius_cm: 17.5,
            tof_offset_x: 10.0,
            tof_offset_y: 0.0,
            tof_yaw_offset: 0.0,
        };
        let (wx, wy, _) = tof_world_pose(&pose, &geom);
        assert!(wx.abs() < 1e-4);
        assert!((wy - 10.0).abs() < 1e-4);
    }
}
