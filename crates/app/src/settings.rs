use std::path::PathBuf;

use protocol::PointFrame;
use scene::{ColorMode, DisplayOptions};
use serde::{Deserialize, Serialize};
use storage::RobotConfig;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub host: String,
    pub port: u16,
    pub robot: RobotConfig,
    pub point_frame: PointFrame,
    pub display: DisplayOptions,
    pub sessions_dir: Option<PathBuf>,
    pub queue_capacity: usize,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".into(),
            port: 9000,
            robot: RobotConfig::default(),
            point_frame: PointFrame::World,
            display: DisplayOptions::default(),
            sessions_dir: None,
            queue_capacity: 64,
        }
    }
}

impl AppSettings {
    pub fn load() -> Self {
        let path = settings_path();
        match path.and_then(|p| std::fs::read_to_string(p).ok()) {
            Some(s) => match serde_json::from_str::<Self>(&s) {
                Ok(mut settings) => {
                    // 旧版 intensity 无 bands 时 serde 会失败走 default；
                    // 若 bands 为空则填默认 0–255 区间表。
                    if settings.display.intensity.bands.is_empty() {
                        settings.display.intensity =
                            scene::IntensityColorConfig::default_0_255_step10();
                    }
                    settings
                }
                Err(_) => Self::default(),
            },
            None => Self::default(),
        }
    }

    pub fn save(&self) {
        if let Some(path) = settings_path() {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(s) = serde_json::to_string_pretty(self) {
                let _ = std::fs::write(path, s);
            }
        }
    }

    pub fn default_sessions_dir(&self) -> PathBuf {
        if let Some(ref d) = self.sessions_dir {
            return d.clone();
        }
        directories::ProjectDirs::from("com", "slam-viewer", "slam-viewer")
            .map(|d| d.data_dir().join("sessions"))
            .unwrap_or_else(|| PathBuf::from("sessions"))
    }
}

fn settings_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("com", "slam-viewer", "slam-viewer")
        .map(|d| d.config_dir().join("settings.json"))
}

pub fn color_mode_label(m: ColorMode) -> &'static str {
    match m {
        ColorMode::Intensity => "强度分层",
        ColorMode::Angle => "角度",
        ColorMode::Uniform => "单色",
    }
}
