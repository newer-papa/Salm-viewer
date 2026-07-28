use protocol::{Frame, Point};

/// Result of picking a cloud point (not the robot body).
#[derive(Debug, Clone)]
pub struct PickedPoint {
    pub index: usize,
    pub world: Point,
    /// Relative to robot center (cm).
    pub robot_relative: (f32, f32, f32),
}

#[derive(Debug, Clone)]
pub struct PickHit {
    pub picked: PickedPoint,
    pub pixel_dist: f32,
}

/// Map world (x,y) cm → screen pixels via affine view.
#[derive(Debug, Clone, Copy)]
pub struct ViewTransform {
    /// World origin (cm) mapped to screen center-ish.
    pub pan_x: f32,
    pub pan_y: f32,
    /// Pixels per cm.
    pub scale: f32,
    pub screen_origin_x: f32,
    pub screen_origin_y: f32,
}

impl ViewTransform {
    pub fn world_to_screen(&self, wx: f32, wy: f32) -> (f32, f32) {
        let sx = self.screen_origin_x + (wx - self.pan_x) * self.scale;
        // Screen Y grows downward; world Y grows upward → flip
        let sy = self.screen_origin_y - (wy - self.pan_y) * self.scale;
        (sx, sy)
    }

    pub fn screen_to_world(&self, sx: f32, sy: f32) -> (f32, f32) {
        let wx = self.pan_x + (sx - self.screen_origin_x) / self.scale;
        let wy = self.pan_y - (sy - self.screen_origin_y) / self.scale;
        (wx, wy)
    }
}

/// Nearest-neighbor pick in screen space within `tolerance_px`.
pub fn pick_nearest_point(
    frame: &Frame,
    click_x: f32,
    click_y: f32,
    view: &ViewTransform,
    tolerance_px: f32,
) -> Option<PickHit> {
    let mut best: Option<PickHit> = None;
    for (index, p) in frame.points.iter().enumerate() {
        let (sx, sy) = view.world_to_screen(p.x, p.y);
        let dx = sx - click_x;
        let dy = sy - click_y;
        let dist = (dx * dx + dy * dy).sqrt();
        if dist <= tolerance_px {
            let better = best.as_ref().map(|h| dist < h.pixel_dist).unwrap_or(true);
            if better {
                let robot_relative = frame.pose.inverse_transform_point(p.x, p.y, p.z);
                best = Some(PickHit {
                    picked: PickedPoint {
                        index,
                        world: *p,
                        robot_relative,
                    },
                    pixel_dist: dist,
                });
            }
        }
    }
    best
}

/// Build picked point from known index (e.g. tests).
pub fn picked_from_index(frame: &Frame, index: usize) -> Option<PickedPoint> {
    let p = frame.points.get(index)?;
    let robot_relative = frame.pose.inverse_transform_point(p.x, p.y, p.z);
    Some(PickedPoint {
        index,
        world: *p,
        robot_relative,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::{Frame, Point, Pose};

    #[test]
    fn nearest_within_tolerance() {
        let frame = Frame::new(
            0,
            0,
            Pose::identity(),
            vec![
                Point {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    intensity: 1.0,
                    angle: 0.0,
                },
                Point {
                    x: 100.0,
                    y: 0.0,
                    z: 0.0,
                    intensity: 0.5,
                    angle: 90.0,
                },
            ],
        );
        let view = ViewTransform {
            pan_x: 0.0,
            pan_y: 0.0,
            scale: 1.0,
            screen_origin_x: 0.0,
            screen_origin_y: 0.0,
        };
        // world (0,0) → screen (0,0); click near it
        let hit = pick_nearest_point(&frame, 2.0, 0.0, &view, 5.0).unwrap();
        assert_eq!(hit.picked.index, 0);

        // click near second point: screen x=100
        let hit2 = pick_nearest_point(&frame, 100.0, 0.0, &view, 5.0).unwrap();
        assert_eq!(hit2.picked.index, 1);

        assert!(pick_nearest_point(&frame, 50.0, 50.0, &view, 5.0).is_none());
    }
}
