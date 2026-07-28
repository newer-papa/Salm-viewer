use serde::{Deserialize, Serialize};

/// Robot pose. Position unit: centimeters (cm).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub qx: f32,
    pub qy: f32,
    pub qz: f32,
    pub qw: f32,
}

impl Pose {
    pub fn identity() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            z: 0.0,
            qx: 0.0,
            qy: 0.0,
            qz: 0.0,
            qw: 1.0,
        }
    }

    /// Yaw (rad) around +Z from quaternion (xyzw-style).
    pub fn yaw(&self) -> f32 {
        let siny_cosp = 2.0 * (self.qw * self.qz + self.qx * self.qy);
        let cosy_cosp = 1.0 - 2.0 * (self.qy * self.qy + self.qz * self.qz);
        siny_cosp.atan2(cosy_cosp)
    }

    pub fn yaw_deg(&self) -> f32 {
        self.yaw().to_degrees()
    }

    /// Build pose from x,y (cm) and yaw (rad), flat on ground.
    pub fn from_xy_yaw(x: f32, y: f32, yaw: f32) -> Self {
        let half = yaw * 0.5;
        Self {
            x,
            y,
            z: 0.0,
            qx: 0.0,
            qy: 0.0,
            qz: half.sin(),
            qw: half.cos(),
        }
    }

    /// Transform a point from robot/body frame to world: p_w = R * p_b + t
    pub fn transform_point(&self, px: f32, py: f32, pz: f32) -> (f32, f32, f32) {
        let (x, y, z) = rotate_by_quat(self.qx, self.qy, self.qz, self.qw, px, py, pz);
        (x + self.x, y + self.y, z + self.z)
    }

    /// Inverse: world → robot/body frame.
    pub fn inverse_transform_point(&self, px: f32, py: f32, pz: f32) -> (f32, f32, f32) {
        let dx = px - self.x;
        let dy = py - self.y;
        let dz = pz - self.z;
        // conjugate quaternion
        rotate_by_quat(-self.qx, -self.qy, -self.qz, self.qw, dx, dy, dz)
    }
}

fn rotate_by_quat(qx: f32, qy: f32, qz: f32, qw: f32, x: f32, y: f32, z: f32) -> (f32, f32, f32) {
    // v' = q * v * q^{-1}
    let ix = qw * x + qy * z - qz * y;
    let iy = qw * y + qz * x - qx * z;
    let iz = qw * z + qx * y - qy * x;
    let iw = -qx * x - qy * y - qz * z;

    (
        ix * qw + iw * -qx + iy * -qz - iz * -qy,
        iy * qw + iw * -qy + iz * -qx - ix * -qz,
        iz * qw + iw * -qz + ix * -qy - iy * -qx,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaw_roundtrip() {
        let p = Pose::from_xy_yaw(10.0, 20.0, std::f32::consts::FRAC_PI_4);
        assert!((p.yaw() - std::f32::consts::FRAC_PI_4).abs() < 1e-5);
        assert!((p.x - 10.0).abs() < 1e-6);
    }

    #[test]
    fn transform_inverse() {
        let pose = Pose::from_xy_yaw(100.0, 50.0, 0.3);
        let (wx, wy, wz) = pose.transform_point(10.0, 5.0, 1.0);
        let (rx, ry, rz) = pose.inverse_transform_point(wx, wy, wz);
        assert!((rx - 10.0).abs() < 1e-4);
        assert!((ry - 5.0).abs() < 1e-4);
        assert!((rz - 1.0).abs() < 1e-4);
    }
}
