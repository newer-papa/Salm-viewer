//! Scene state: current frame, trajectory, robot geometry, point picking.

mod geometry;
mod pick;
mod state;

pub use geometry::{tof_world_pose, RobotGeometry, Trajectory};
pub use pick::{pick_nearest_point, picked_from_index, PickedPoint, PickHit, ViewTransform};
pub use state::{ColorMode, DisplayOptions, IntensityBand, IntensityColorConfig, SceneState};
