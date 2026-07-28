use egui::{Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use protocol::Pose;
use scene::{ColorMode, IntensityColorConfig, SceneState, ViewTransform};

/// Interactive 2D top-down view.
pub struct MapView {
    pub pan_x: f32,
    pub pan_y: f32,
    pub scale: f32, // px per cm
    /// 鼠标悬停世界坐标（cm），未悬停时为 None
    pub cursor_world: Option<(f32, f32)>,
}

impl Default for MapView {
    fn default() -> Self {
        Self {
            pan_x: 0.0,
            pan_y: 0.0,
            scale: 2.0,
            cursor_world: None,
        }
    }
}

impl MapView {
    pub fn view_transform(&self, rect: Rect) -> ViewTransform {
        ViewTransform {
            pan_x: self.pan_x,
            pan_y: self.pan_y,
            scale: self.scale,
            screen_origin_x: rect.center().x,
            screen_origin_y: rect.center().y,
        }
    }

    pub fn show(&mut self, ui: &mut Ui, scene: &mut SceneState) -> Option<(f32, f32)> {
        let (response, painter) =
            ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = response.rect;

        painter.rect_filled(rect, 0.0, Color32::from_rgb(18, 22, 28));

        if response.dragged() {
            let delta = response.drag_delta();
            self.pan_x -= delta.x / self.scale;
            self.pan_y += delta.y / self.scale;
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.0 {
                let factor = if scroll > 0.0 { 1.1 } else { 1.0 / 1.1 };
                self.scale = (self.scale * factor).clamp(0.05, 50.0);
            }
        }

        let view = self.view_transform(rect);

        self.cursor_world = response.hover_pos().map(|pos| view.screen_to_world(pos.x, pos.y));

        let grid_step = draw_grid(&painter, rect, &view);

        if scene.display.show_trajectory && scene.trajectory.points.len() >= 2 {
            let pts: Vec<Pos2> = scene
                .trajectory
                .points
                .iter()
                .map(|(x, y)| {
                    let (sx, sy) = view.world_to_screen(*x, *y);
                    Pos2::new(sx, sy)
                })
                .collect();
            painter.add(egui::Shape::line(
                pts,
                Stroke::new(1.5, Color32::from_rgb(80, 180, 255)),
            ));
        }

        let points = scene.world_points_for_draw();
        let point_size = scene.display.point_size;
        let intensity_cfg = &scene.display.intensity;
        for p in &points {
            let (sx, sy) = view.world_to_screen(p.x, p.y);
            if !rect.contains(Pos2::new(sx, sy)) {
                continue;
            }
            let color = point_color(
                p.intensity,
                p.angle,
                scene.display.color_mode,
                intensity_cfg,
            );
            painter.circle_filled(Pos2::new(sx, sy), point_size, color);
        }

        if let Some(ref picked) = scene.picked {
            let (sx, sy) = view.world_to_screen(picked.world.x, picked.world.y);
            painter.circle_stroke(
                Pos2::new(sx, sy),
                point_size + 4.0,
                Stroke::new(2.0, Color32::YELLOW),
            );
        }

        if let Some(frame) = scene.current.as_ref() {
            if scene.display.show_robot {
                draw_robot(&painter, &view, &frame.pose, scene.geometry.radius_cm);
            }
            if scene.display.show_tof {
                if let Some((tx, ty, tyaw)) = scene.tof_marker_world() {
                    draw_tof(&painter, &view, tx, ty, tyaw);
                }
            }
        }

        let mut click = None;
        if response.clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                click = Some((pos.x, pos.y));
                let _ = scene.try_pick(pos.x, pos.y, &view, 8.0);
            }
        }

        // HUD：比例尺 + 鼠标世界坐标
        let mut hud = format!(
            "网格: 每格 {:.0} cm  |  比例 {:.2} px/cm",
            grid_step, self.scale
        );
        if let Some((wx, wy)) = self.cursor_world {
            hud.push_str(&format!("  |  光标: ({wx:.2}, {wy:.2}) cm"));
        }
        painter.text(
            rect.left_top() + Vec2::new(8.0, 8.0),
            egui::Align2::LEFT_TOP,
            hud,
            FontId::proportional(13.0),
            Color32::from_rgb(220, 230, 240),
        );

        // 强度图例（强度着色时）
        if scene.display.color_mode == ColorMode::Intensity {
            draw_intensity_legend(&painter, rect, &scene.display.intensity);
        }

        // 跟随鼠标的坐标提示气泡
        if let Some(pos) = response.hover_pos() {
            if let Some((wx, wy)) = self.cursor_world {
                let tip = format!("({wx:.2}, {wy:.2}) cm");
                let galley = painter.layout_no_wrap(
                    tip,
                    FontId::proportional(12.0),
                    Color32::WHITE,
                );
                let pad = Vec2::new(6.0, 4.0);
                let tip_pos = pos + Vec2::new(14.0, 14.0);
                let bg = Rect::from_min_size(tip_pos, galley.size() + pad * 2.0);
                painter.rect_filled(bg, 4.0, Color32::from_rgba_unmultiplied(20, 24, 32, 210));
                painter.galley(tip_pos + pad, galley, Color32::WHITE);
            }
        }

        click
    }
}

fn point_color(
    intensity: f32,
    angle: f32,
    mode: ColorMode,
    intensity_cfg: &IntensityColorConfig,
) -> Color32 {
    match mode {
        ColorMode::Uniform => Color32::from_rgb(200, 220, 255),
        ColorMode::Intensity => {
            let [r, g, b] = intensity_cfg.color_for(intensity);
            Color32::from_rgb(r, g, b)
        }
        ColorMode::Angle => {
            let a = ((angle % 360.0) + 360.0) % 360.0;
            let h = a / 360.0;
            hsv_to_rgb(h, 0.85, 1.0)
        }
    }
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Color32 {
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match (i as i32).rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}

/// 绘制网格并标注大格间距，返回当前大格步长（cm）。
fn draw_grid(painter: &egui::Painter, rect: Rect, view: &ViewTransform) -> f32 {
    let step_cm = nice_grid_step(view.scale);
    let stroke = Stroke::new(1.0, Color32::from_rgb(35, 42, 52));
    let major_stroke = Stroke::new(1.5, Color32::from_rgb(48, 58, 72));

    let left = view.pan_x - rect.width() * 0.5 / view.scale;
    let right = view.pan_x + rect.width() * 0.5 / view.scale;
    let bottom = view.pan_y - rect.height() * 0.5 / view.scale;
    let top = view.pan_y + rect.height() * 0.5 / view.scale;

    let x0 = (left / step_cm).floor() * step_cm;
    let mut x = x0;
    while x <= right {
        let (sx, _) = view.world_to_screen(x, 0.0);
        let is_major = (x / step_cm).round().abs() % 5.0 < 0.1;
        painter.line_segment(
            [Pos2::new(sx, rect.top()), Pos2::new(sx, rect.bottom())],
            if is_major { major_stroke } else { stroke },
        );
        // 底部标注世界 X
        if is_major || step_cm >= 50.0 {
            painter.text(
                Pos2::new(sx + 2.0, rect.bottom() - 4.0),
                egui::Align2::LEFT_BOTTOM,
                format!("{x:.0}"),
                FontId::proportional(10.0),
                Color32::from_gray(140),
            );
        }
        x += step_cm;
    }

    let y0 = (bottom / step_cm).floor() * step_cm;
    let mut y = y0;
    while y <= top {
        let (_, sy) = view.world_to_screen(0.0, y);
        let is_major = (y / step_cm).round().abs() % 5.0 < 0.1;
        painter.line_segment(
            [Pos2::new(rect.left(), sy), Pos2::new(rect.right(), sy)],
            if is_major { major_stroke } else { stroke },
        );
        if is_major || step_cm >= 50.0 {
            painter.text(
                Pos2::new(rect.left() + 4.0, sy - 2.0),
                egui::Align2::LEFT_BOTTOM,
                format!("{y:.0}"),
                FontId::proportional(10.0),
                Color32::from_gray(140),
            );
        }
        y += step_cm;
    }

    // 坐标轴
    let (ox, oy) = view.world_to_screen(0.0, 0.0);
    painter.line_segment(
        [Pos2::new(ox, rect.top()), Pos2::new(ox, rect.bottom())],
        Stroke::new(1.0, Color32::from_rgb(70, 90, 70)),
    );
    painter.line_segment(
        [Pos2::new(rect.left(), oy), Pos2::new(rect.right(), oy)],
        Stroke::new(1.0, Color32::from_rgb(90, 70, 70)),
    );

    // 右下角比例尺条：1 格
    let bar_len_px = step_cm * view.scale;
    let bar_max = (rect.width() * 0.25).min(180.0);
    let (bar_cm, bar_px) = if bar_len_px > bar_max && bar_len_px > 1.0 {
        let n = (bar_len_px / bar_max).ceil();
        (step_cm / n, bar_len_px / n)
    } else {
        (step_cm, bar_len_px)
    };
    let origin = Pos2::new(rect.right() - 16.0 - bar_px, rect.bottom() - 28.0);
    painter.line_segment(
        [origin, origin + Vec2::new(bar_px, 0.0)],
        Stroke::new(3.0, Color32::from_rgb(230, 230, 240)),
    );
    painter.line_segment(
        [origin + Vec2::new(0.0, -5.0), origin + Vec2::new(0.0, 5.0)],
        Stroke::new(2.0, Color32::from_rgb(230, 230, 240)),
    );
    painter.line_segment(
        [
            origin + Vec2::new(bar_px, -5.0),
            origin + Vec2::new(bar_px, 5.0),
        ],
        Stroke::new(2.0, Color32::from_rgb(230, 230, 240)),
    );
    painter.text(
        origin + Vec2::new(bar_px * 0.5, -8.0),
        egui::Align2::CENTER_BOTTOM,
        format!("{bar_cm:.0} cm"),
        FontId::proportional(12.0),
        Color32::from_rgb(230, 230, 240),
    );

    step_cm
}

fn draw_intensity_legend(
    painter: &egui::Painter,
    rect: Rect,
    cfg: &IntensityColorConfig,
) {
    let bands = &cfg.bands;
    if bands.is_empty() {
        return;
    }
    let h = 8.0;
    let w = 14.0;
    let max_show = 16usize;
    let origin = Pos2::new(rect.right() - 110.0, rect.top() + 36.0);
    painter.text(
        origin + Vec2::new(0.0, -4.0),
        egui::Align2::LEFT_BOTTOM,
        "强度区间",
        FontId::proportional(11.0),
        Color32::from_gray(180),
    );

    // 高→低取样显示
    let n = bands.len();
    let show: Vec<usize> = if n <= max_show {
        (0..n).rev().collect()
    } else {
        let mut idxs = Vec::new();
        for i in 0..max_show {
            let t = i as f32 / (max_show - 1) as f32;
            let idx = ((1.0 - t) * (n - 1) as f32).round() as usize;
            if idxs.last().copied() != Some(idx) {
                idxs.push(idx);
            }
        }
        idxs
    };

    for (row, &idx) in show.iter().enumerate() {
        let band = &bands[idx];
        let y = origin.y + row as f32 * h;
        let [r, g, b] = band.rgb();
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(origin.x, y), Vec2::new(w, h - 1.0)),
            0.0,
            Color32::from_rgb(r, g, b),
        );
        if row == 0 || row + 1 == show.len() || n <= 8 {
            painter.text(
                Pos2::new(origin.x + w + 4.0, y + h * 0.5),
                egui::Align2::LEFT_CENTER,
                band.label(),
                FontId::proportional(9.0),
                Color32::from_gray(170),
            );
        }
    }
}

fn nice_grid_step(scale: f32) -> f32 {
    let raw = 80.0 / scale;
    let exp = raw.log10().floor();
    let base = 10f32.powf(exp);
    let n = raw / base;
    let nice = if n < 1.5 {
        1.0
    } else if n < 3.5 {
        2.0
    } else if n < 7.5 {
        5.0
    } else {
        10.0
    };
    nice * base
}

fn draw_robot(painter: &egui::Painter, view: &ViewTransform, pose: &Pose, radius_cm: f32) {
    let (sx, sy) = view.world_to_screen(pose.x, pose.y);
    let r_px = radius_cm * view.scale;
    painter.circle_stroke(
        Pos2::new(sx, sy),
        r_px,
        Stroke::new(2.0, Color32::from_rgb(255, 180, 60)),
    );
    let yaw = pose.yaw();
    let len = radius_cm * 1.2;
    let ex = pose.x + yaw.cos() * len;
    let ey = pose.y + yaw.sin() * len;
    let (exs, eys) = view.world_to_screen(ex, ey);
    painter.arrow(
        Pos2::new(sx, sy),
        Vec2::new(exs - sx, eys - sy),
        Stroke::new(2.0, Color32::from_rgb(255, 120, 40)),
    );
}

fn draw_tof(painter: &egui::Painter, view: &ViewTransform, x: f32, y: f32, yaw: f32) {
    let (sx, sy) = view.world_to_screen(x, y);
    painter.circle_filled(Pos2::new(sx, sy), 4.0, Color32::from_rgb(80, 255, 160));
    let len = 12.0 / view.scale;
    let ex = x + yaw.cos() * len;
    let ey = y + yaw.sin() * len;
    let (exs, eys) = view.world_to_screen(ex, ey);
    painter.line_segment(
        [Pos2::new(sx, sy), Pos2::new(exs, eys)],
        Stroke::new(1.5, Color32::from_rgb(80, 255, 160)),
    );
}
