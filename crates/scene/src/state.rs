use protocol::{Frame, PointFrame, Pose};
use serde::{Deserialize, Serialize};
use storage::RobotConfig;

use crate::geometry::{tof_world_pose, RobotGeometry, Trajectory};
use crate::pick::{PickedPoint, ViewTransform};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ColorMode {
    #[default]
    Intensity,
    Angle,
    Uniform,
}

/// 单个强度半开区间 `[min, max)` 及其显示颜色。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct IntensityBand {
    /// 含下界
    pub min: f32,
    /// 不含上界（最后一档会额外包含等于 max 的值）
    pub max: f32,
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl IntensityBand {
    pub fn new(min: f32, max: f32, r: u8, g: u8, b: u8) -> Self {
        Self { min, max, r, g, b }
    }

    pub fn label(&self) -> String {
        format!("[{:.0}, {:.0})", self.min, self.max)
    }

    pub fn rgb(&self) -> [u8; 3] {
        [self.r, self.g, self.b]
    }

    pub fn set_rgb(&mut self, rgb: [u8; 3]) {
        self.r = rgb[0];
        self.g = rgb[1];
        self.b = rgb[2];
    }
}

/// 按强度区间查色：每个 `[min,max)` 可独立配置颜色。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntensityColorConfig {
    pub bands: Vec<IntensityBand>,
    /// 未命中任何区间时的颜色
    pub fallback_r: u8,
    pub fallback_g: u8,
    pub fallback_b: u8,
}

impl Default for IntensityColorConfig {
    fn default() -> Self {
        Self::default_0_255_step10()
    }
}

impl IntensityColorConfig {
    /// 默认：`[0,10),[10,20),…,[240,255)`，每档不同颜色。
    pub fn default_0_255_step10() -> Self {
        let mut bands = Vec::new();
        let mut lo = 0.0f32;
        while lo < 240.0 {
            let hi = lo + 10.0;
            let t = lo / 240.0;
            let (r, g, b) = rainbow_rgb(t);
            bands.push(IntensityBand::new(lo, hi, r, g, b));
            lo = hi;
        }
        // 最后一档 [240, 255)
        let (r, g, b) = rainbow_rgb(1.0);
        bands.push(IntensityBand::new(240.0, 255.0, r, g, b));
        Self {
            bands,
            fallback_r: 128,
            fallback_g: 128,
            fallback_b: 128,
        }
    }

    /// 按步长重建 `[start, end)` 区间（最后一档接到 end）。
    pub fn regenerate(&mut self, start: f32, end: f32, step: f32) {
        let step = step.abs().max(1e-3);
        let end = end.max(start + step);
        let old_colors: Vec<[u8; 3]> = self.bands.iter().map(|b| b.rgb()).collect();
        let mut bands = Vec::new();
        let mut lo = start;
        let mut i = 0usize;
        while lo + step < end - 1e-3 {
            let hi = lo + step;
            let rgb = old_colors
                .get(i)
                .copied()
                .unwrap_or_else(|| {
                    let (r, g, b) = rainbow_rgb(lo / end.max(1.0));
                    [r, g, b]
                });
            bands.push(IntensityBand::new(lo, hi, rgb[0], rgb[1], rgb[2]));
            lo = hi;
            i += 1;
        }
        let rgb = old_colors.get(i).copied().unwrap_or_else(|| {
            let (r, g, b) = rainbow_rgb(1.0);
            [r, g, b]
        });
        bands.push(IntensityBand::new(lo, end, rgb[0], rgb[1], rgb[2]));
        self.bands = bands;
    }

    /// 查找强度所在区间颜色；最后一档包含 `intensity == max`。
    pub fn color_for(&self, intensity: f32) -> [u8; 3] {
        let n = self.bands.len();
        for (i, band) in self.bands.iter().enumerate() {
            let is_last = i + 1 == n;
            let hit = intensity >= band.min
                && (intensity < band.max || (is_last && intensity <= band.max));
            if hit {
                return band.rgb();
            }
        }
        [self.fallback_r, self.fallback_g, self.fallback_b]
    }

    pub fn fallback_rgb(&self) -> [u8; 3] {
        [self.fallback_r, self.fallback_g, self.fallback_b]
    }

    pub fn set_fallback_rgb(&mut self, rgb: [u8; 3]) {
        self.fallback_r = rgb[0];
        self.fallback_g = rgb[1];
        self.fallback_b = rgb[2];
    }
}

/// 蓝→青→绿→黄→红
fn rainbow_rgb(t: f32) -> (u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    let (r, g, b) = if t < 0.25 {
        let u = t / 0.25;
        (0.0, u, 1.0)
    } else if t < 0.5 {
        let u = (t - 0.25) / 0.25;
        (0.0, 1.0, 1.0 - u)
    } else if t < 0.75 {
        let u = (t - 0.5) / 0.25;
        (u, 1.0, 0.0)
    } else {
        let u = (t - 0.75) / 0.25;
        (1.0, 1.0 - u, 0.0)
    };
    ((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayOptions {
    pub color_mode: ColorMode,
    pub show_robot: bool,
    pub show_tof: bool,
    pub show_trajectory: bool,
    pub point_size: f32,
    #[serde(default)]
    pub intensity: IntensityColorConfig,
}

impl Default for DisplayOptions {
    fn default() -> Self {
        Self {
            color_mode: ColorMode::Intensity,
            show_robot: true,
            show_tof: true,
            show_trajectory: true,
            point_size: 2.0,
            intensity: IntensityColorConfig::default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SceneState {
    pub current: Option<Frame>,
    pub current_index: Option<usize>,
    pub trajectory: Trajectory,
    pub geometry: RobotGeometry,
    pub point_frame: PointFrame,
    pub display: DisplayOptions,
    pub picked: Option<PickedPoint>,
}

impl Default for SceneState {
    fn default() -> Self {
        Self {
            current: None,
            current_index: None,
            trajectory: Trajectory::default(),
            geometry: RobotGeometry::default(),
            point_frame: PointFrame::World,
            display: DisplayOptions::default(),
            picked: None,
        }
    }
}

impl SceneState {
    pub fn apply_robot_config(&mut self, cfg: &RobotConfig) {
        self.geometry = RobotGeometry::from(cfg);
    }

    pub fn set_frame(&mut self, index: Option<usize>, frame: Option<Frame>) {
        self.current_index = index;
        self.current = frame;
        self.picked = None;
    }

    pub fn clear_pick(&mut self) {
        self.picked = None;
    }

    pub fn tof_marker_world(&self) -> Option<(f32, f32, f32)> {
        self.current
            .as_ref()
            .map(|f| tof_world_pose(&f.pose, &self.geometry))
    }

    pub fn path_length_cm(&self) -> f32 {
        match self.current_index {
            Some(i) => self.trajectory.path_length_at(i),
            None => self.trajectory.total_length(),
        }
    }

    pub fn world_points_for_draw(&self) -> Vec<protocol::Point> {
        let Some(frame) = &self.current else {
            return Vec::new();
        };
        match self.point_frame {
            PointFrame::World => frame.points.clone(),
            PointFrame::Sensor => {
                let (tx, ty, tyaw) = tof_world_pose(&frame.pose, &self.geometry);
                let sensor_pose = Pose::from_xy_yaw(tx, ty, tyaw);
                frame
                    .points
                    .iter()
                    .map(|p| {
                        let (x, y, z) = sensor_pose.transform_point(p.x, p.y, p.z);
                        protocol::Point {
                            x,
                            y,
                            z,
                            intensity: p.intensity,
                            angle: p.angle,
                        }
                    })
                    .collect()
            }
        }
    }

    pub fn try_pick(
        &mut self,
        click_x: f32,
        click_y: f32,
        view: &ViewTransform,
        tolerance_px: f32,
    ) -> bool {
        let Some(frame) = &self.current else {
            self.picked = None;
            return false;
        };
        let world_pts = self.world_points_for_draw();
        let mut temp = frame.clone();
        temp.points = world_pts;
        match crate::pick::pick_nearest_point(&temp, click_x, click_y, view, tolerance_px) {
            Some(hit) => {
                self.picked = Some(hit.picked);
                true
            }
            None => {
                self.picked = None;
                false
            }
        }
    }
}

#[cfg(test)]
mod intensity_tests {
    use super::*;

    #[test]
    fn bands_cover_0_255() {
        let cfg = IntensityColorConfig::default_0_255_step10();
        assert_eq!(cfg.bands.len(), 25); // 0..240 step10 = 24, + [240,255)
        assert!((cfg.bands[0].min - 0.0).abs() < 1e-6);
        assert!((cfg.bands[0].max - 10.0).abs() < 1e-6);
        assert!((cfg.bands.last().unwrap().min - 240.0).abs() < 1e-6);
        assert!((cfg.bands.last().unwrap().max - 255.0).abs() < 1e-6);
        let c0 = cfg.color_for(0.0);
        let c9 = cfg.color_for(9.9);
        let c10 = cfg.color_for(10.0);
        assert_eq!(c0, c9);
        assert_ne!(c0, c10);
        let c255 = cfg.color_for(255.0);
        assert_eq!(c255, cfg.bands.last().unwrap().rgb());
    }
}
