use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Color32, RichText};
use net::{ConnectionEvent, NetHandle};
use protocol::Frame;
use scene::{ColorMode, SceneState, Trajectory};
use storage::{RobotConfig, SessionMeta, SessionReader, SessionWriter};

use crate::settings::{color_mode_label, AppSettings};
use crate::ui::MapView;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppMode {
    Live,
    Replay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlayState {
    Playing,
    Paused,
}

pub struct SlamViewerApp {
    settings: AppSettings,
    mode: AppMode,
    scene: SceneState,
    map: MapView,

    // Network
    net: Option<NetHandle>,
    conn_status: String,
    dropped_hint: u64,

    // Recording
    recording: bool,
    writer: Option<SessionWriter>,
    record_dir: Option<PathBuf>,

    // Replay
    reader: Option<SessionReader>,
    play: PlayState,
    play_speed: f32,
    last_tick: Instant,
    follow_live: bool,

    // Timeline
    frame_index: usize,
    /// 跳转目标帧（UI 输入缓冲）
    jump_to_frame: u32,
    /// 重建强度区间参数
    band_regen_start: f32,
    band_regen_end: f32,
    band_regen_step: f32,
    status: String,
}

impl SlamViewerApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::fonts::install_cjk_fonts(&cc.egui_ctx);
        let settings = AppSettings::load();
        let mut scene = SceneState::default();
        scene.apply_robot_config(&settings.robot);
        scene.point_frame = settings.point_frame;
        scene.display = settings.display.clone();

        Self {
            settings,
            mode: AppMode::Live,
            scene,
            map: MapView::default(),
            net: None,
            conn_status: "未连接".into(),
            dropped_hint: 0,
            recording: false,
            writer: None,
            record_dir: None,
            reader: None,
            play: PlayState::Paused,
            play_speed: 1.0,
            last_tick: Instant::now(),
            follow_live: true,
            frame_index: 0,
            jump_to_frame: 0,
            band_regen_start: 0.0,
            band_regen_end: 255.0,
            band_regen_step: 10.0,
            status: "就绪".into(),
        }
    }

    fn connect(&mut self) {
        self.disconnect();
        match NetHandle::start(
            self.settings.host.clone(),
            self.settings.port,
            self.settings.queue_capacity,
        ) {
            Ok(h) => {
                self.net = Some(h);
                self.mode = AppMode::Live;
                self.follow_live = true;
                self.conn_status = format!("连接中 {}:{}…", self.settings.host, self.settings.port);
                self.status = self.conn_status.clone();
            }
            Err(e) => {
                self.conn_status = format!("启动失败: {e}");
                self.status = self.conn_status.clone();
            }
        }
    }

    fn disconnect(&mut self) {
        if let Some(n) = self.net.take() {
            n.stop();
        }
        self.conn_status = "未连接".into();
    }

    fn start_recording(&mut self) {
        if self.recording {
            return;
        }
        let sessions = self.settings.default_sessions_dir();
        let _ = std::fs::create_dir_all(&sessions);
        let name = format!(
            "session_{}",
            chrono_like_stamp()
        );
        let mut meta = SessionMeta::new(&name, self.settings.robot.clone());
        meta.point_frame = self.settings.point_frame;
        match SessionWriter::create(&sessions, &name, meta) {
            Ok(w) => {
                self.record_dir = Some(w.dir().to_path_buf());
                self.writer = Some(w);
                self.recording = true;
                self.status = format!("录制中 → {name}");
            }
            Err(e) => self.status = format!("无法开始录制: {e}"),
        }
    }

    fn stop_recording(&mut self) {
        if let Some(w) = self.writer.take() {
            let dir = w.dir().to_path_buf();
            self.recording = false;
            self.status = format!("录制已停止: {}", dir.display());
            // Switch to replay of the same session
            if let Err(e) = self.open_session(dir) {
                self.status = format!("录制停止，但打开失败: {e}");
            }
        } else {
            self.recording = false;
        }
    }

    fn open_session(&mut self, dir: PathBuf) -> Result<(), String> {
        let mut reader = SessionReader::open(&dir).map_err(|e| e.to_string())?;
        self.scene.apply_robot_config(&reader.meta().robot);
        self.scene.point_frame = reader.meta().point_frame;
        self.settings.robot = reader.meta().robot.clone();
        self.settings.point_frame = reader.meta().point_frame;

        self.scene.trajectory = Trajectory::from_poses(reader.index().iter().map(|r| &r.pose));
        self.mode = AppMode::Replay;
        self.follow_live = false;
        self.play = PlayState::Paused;
        self.frame_index = 0;
        if reader.frame_count() > 0 {
            let frame = reader.read_frame(0).map_err(|e| e.to_string())?;
            self.scene.set_frame(Some(0), Some(frame));
        } else {
            self.scene.set_frame(None, None);
        }
        self.reader = Some(reader);
        self.record_dir = Some(dir.clone());
        self.status = format!("已打开: {}", dir.display());
        Ok(())
    }

    fn seek_frame(&mut self, index: usize) {
        let Some(reader) = self.reader.as_mut() else {
            return;
        };
        if reader.frame_count() == 0 {
            return;
        }
        let index = index.min(reader.frame_count() - 1);
        match reader.read_frame(index) {
            Ok(frame) => {
                self.frame_index = index;
                self.jump_to_frame = index as u32;
                self.scene.set_frame(Some(index), Some(frame));
            }
            Err(e) => self.status = format!("读帧失败: {e}"),
        }
    }

    fn step_frame(&mut self, delta: i64) {
        let count = self.frame_count();
        if count == 0 {
            return;
        }
        self.mode = AppMode::Replay;
        self.follow_live = false;
        self.play = PlayState::Paused;
        let next = (self.frame_index as i64 + delta).clamp(0, count as i64 - 1) as usize;
        if next == self.frame_index && delta != 0 {
            if delta < 0 {
                self.status = "已到第一帧".into();
            } else {
                self.status = "已到最后一帧".into();
            }
            return;
        }
        self.seek_frame(next);
    }

    fn frame_count(&self) -> usize {
        if let Some(r) = self.reader.as_ref() {
            return r.frame_count();
        }
        self.scene.trajectory.points.len()
    }

    fn jump_to(&mut self, index: usize) {
        let count = self.frame_count();
        if count == 0 {
            self.status = "无可跳转帧".into();
            return;
        }
        let index = index.min(count - 1);
        self.mode = AppMode::Replay;
        self.follow_live = false;
        self.play = PlayState::Paused;
        if self.reader.is_some() {
            self.seek_frame(index);
        } else {
            self.frame_index = index;
        }
        self.jump_to_frame = index as u32;
        self.status = format!("已跳转到第 {index} 帧");
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let mut step: Option<i64> = None;
        ctx.input(|i| {
            if i.key_pressed(egui::Key::A) {
                step = Some(-1);
            } else if i.key_pressed(egui::Key::D) {
                step = Some(1);
            } else if i.key_pressed(egui::Key::Q) {
                step = Some(-50);
            } else if i.key_pressed(egui::Key::E) {
                step = Some(50);
            }
        });
        if let Some(d) = step {
            self.step_frame(d);
        }
    }

    fn on_live_frame(&mut self, frame: Frame) {
        if self.recording {
            if let Some(w) = self.writer.as_mut() {
                if let Err(e) = w.append_frame(&frame) {
                    self.status = format!("写盘失败: {e}");
                }
            }
        }
        self.scene.trajectory.push_pose(&frame.pose);
        if self.follow_live {
            let idx = self.scene.trajectory.points.len().saturating_sub(1);
            self.frame_index = idx;
            self.scene.set_frame(Some(idx), Some(frame));
        }
    }

    fn poll_net(&mut self) {
        let Some(net) = self.net.as_mut() else {
            return;
        };
        for ev in net.poll_events() {
            match ev {
                ConnectionEvent::Connecting => self.conn_status = "连接中…".into(),
                ConnectionEvent::Connected => {
                    self.conn_status = "已连接".into();
                    self.status = "实时接收中".into();
                }
                ConnectionEvent::Disconnected { reason } => {
                    self.conn_status = format!("断开: {reason}");
                }
                ConnectionEvent::Reconnecting { attempt } => {
                    self.conn_status = format!("重连中 (#{attempt})");
                }
                ConnectionEvent::FrameError { message } => {
                    self.status = format!("坏帧: {message}");
                }
            }
        }
        let stats = net.stats();
        self.dropped_hint = stats.dropped_frames;
        let frames = net.queue().drain_latest(8);
        for frame in frames {
            self.on_live_frame(frame);
        }
    }

    fn tick_playback(&mut self) {
        if self.mode != AppMode::Replay || self.play != PlayState::Playing {
            self.last_tick = Instant::now();
            return;
        }
        let count = self.reader.as_ref().map(|r| r.frame_count()).unwrap_or(0);
        if count == 0 {
            return;
        }
        let elapsed = self.last_tick.elapsed();
        // Advance roughly at ~10 Hz * speed based on timestamps when possible
        let step_dur = Duration::from_millis((100.0 / self.play_speed.max(0.1)) as u64);
        if elapsed >= step_dur {
            self.last_tick = Instant::now();
            if self.frame_index + 1 < count {
                self.seek_frame(self.frame_index + 1);
            } else {
                self.play = PlayState::Paused;
            }
        }
    }
}

impl eframe::App for SlamViewerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_net();
        self.tick_playback();
        self.handle_shortcuts(ctx);
        ctx.request_repaint_after(Duration::from_millis(33));

        egui::TopBottomPanel::top("timeline").show(ctx, |ui| {
            self.ui_timeline(ui);
        });

        egui::SidePanel::right("details")
            .default_width(320.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    self.ui_details(ui);
                });
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            self.map.show(ui, &mut self.scene);
        });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.recording {
            self.stop_recording();
        }
        self.settings.display = self.scene.display.clone();
        self.settings.robot = RobotConfig {
            robot_radius: self.scene.geometry.radius_cm,
            tof_offset_x: self.scene.geometry.tof_offset_x,
            tof_offset_y: self.scene.geometry.tof_offset_y,
            tof_yaw_offset: self.scene.geometry.tof_yaw_offset,
        };
        self.settings.point_frame = self.scene.point_frame;
        self.settings.save();
        self.disconnect();
    }
}

impl SlamViewerApp {
    fn ui_timeline(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // Record
            let rec_label = if self.recording {
                RichText::new("● 停止录制").color(Color32::RED)
            } else {
                RichText::new("○ 录制")
            };
            if ui.button(rec_label).clicked() {
                if self.recording {
                    self.stop_recording();
                } else {
                    self.start_recording();
                }
            }

            if ui.button("打开日志").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("选择 session 目录（含 meta.json）")
                    .pick_folder()
                {
                    if let Err(e) = self.open_session(path) {
                        self.status = e;
                    }
                }
            }

            let connected = self.net.as_ref().map(|n| n.is_connected()).unwrap_or(false);
            let conn_btn = if self.net.is_some() {
                if connected {
                    "断开"
                } else {
                    "停止连接"
                }
            } else {
                "连接"
            };
            if ui.button(conn_btn).clicked() {
                if self.net.is_some() {
                    self.disconnect();
                } else {
                    self.connect();
                }
            }

            ui.separator();

            if ui.button("◀").on_hover_text("上一帧 (A)").clicked() {
                self.step_frame(-1);
            }

            let play_label = match self.play {
                PlayState::Playing => "❚❚",
                PlayState::Paused => "▶",
            };
            if ui.button(play_label).clicked() {
                self.mode = AppMode::Replay;
                self.follow_live = false;
                self.play = match self.play {
                    PlayState::Playing => PlayState::Paused,
                    PlayState::Paused => PlayState::Playing,
                };
                self.last_tick = Instant::now();
            }

            if ui.button("▶|").on_hover_text("下一帧 (D)").clicked() {
                self.step_frame(1);
            }

            if ui.button("«50").on_hover_text("上 50 帧 (Q)").clicked() {
                self.step_frame(-50);
            }
            if ui.button("50»").on_hover_text("下 50 帧 (E)").clicked() {
                self.step_frame(50);
            }

            ui.separator();

            let max_frames = self.frame_count();
            let max_i = max_frames.saturating_sub(1);
            let mut idx = self.frame_index;
            ui.add(
                egui::Slider::new(&mut idx, 0..=max_i.max(0))
                    .text("帧")
                    .logarithmic(false),
            );
            if idx != self.frame_index {
                self.jump_to(idx);
            }

            ui.label("跳转");
            let max_jump = max_i as u32;
            ui.add(
                egui::DragValue::new(&mut self.jump_to_frame)
                    .range(0..=max_jump)
                    .speed(1),
            );
            if ui.button("Go").on_hover_text("跳转到指定帧").clicked() {
                self.jump_to(self.jump_to_frame as usize);
            }

            egui::ComboBox::from_id_salt("speed")
                .selected_text(format!("{:.0}×", self.play_speed))
                .show_ui(ui, |ui| {
                    for s in [0.5, 1.0, 2.0, 4.0] {
                        ui.selectable_value(&mut self.play_speed, s, format!("{s}×"));
                    }
                });

            if self.mode == AppMode::Live {
                ui.checkbox(&mut self.follow_live, "跟随最新");
            }

            ui.label(
                RichText::new("快捷键 A/D ±1  Q/E ±50")
                    .small()
                    .color(Color32::GRAY),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(&self.status).small());
                ui.label(RichText::new(&self.conn_status).small().color(Color32::LIGHT_BLUE));
                if self.dropped_hint > 0 {
                    ui.label(
                        RichText::new(format!("dropped={}", self.dropped_hint))
                            .small()
                            .color(Color32::YELLOW),
                    );
                }
                if self.recording {
                    ui.label(RichText::new("REC").color(Color32::RED).strong());
                }
            });
        });
    }

    fn ui_details(&mut self, ui: &mut egui::Ui) {
        ui.heading("帧信息");
        if let Some(frame) = self.scene.current.as_ref() {
            ui.label(format!("frame_id: {}", frame.frame_id));
            ui.label(format!("timestamp_ns: {}", frame.timestamp_ns));
            ui.label(format!("点数: {}", frame.points.len()));
            ui.label(format!(
                "位姿 xyz: ({:.2}, {:.2}, {:.2}) cm",
                frame.pose.x, frame.pose.y, frame.pose.z
            ));
            ui.label(format!("yaw: {:.2}°", frame.pose.yaw_deg()));
            ui.label(format!(
                "轨迹长度: {:.1} cm",
                self.scene.path_length_cm()
            ));
        } else {
            ui.label("无当前帧");
        }

        ui.separator();
        ui.heading("选中点");
        if let Some(ref p) = self.scene.picked {
            ui.label(format!("索引: {}", p.index));
            ui.label(format!(
                "世界: ({:.2}, {:.2}, {:.2}) cm",
                p.world.x, p.world.y, p.world.z
            ));
            ui.label(format!(
                "相对机心: ({:.2}, {:.2}, {:.2}) cm",
                p.robot_relative.0, p.robot_relative.1, p.robot_relative.2
            ));
            ui.label(format!("强度: {:.3}", p.world.intensity));
            ui.label(format!("角度: {:.2}", p.world.angle));
        } else {
            ui.label("未选中（点击点云）");
        }

        ui.separator();
        ui.heading("连接");
        ui.horizontal(|ui| {
            ui.label("IP");
            ui.text_edit_singleline(&mut self.settings.host);
        });
        ui.add(egui::DragValue::new(&mut self.settings.port).prefix("端口 "));

        ui.separator();
        ui.heading("机器人");
        ui.add(
            egui::DragValue::new(&mut self.scene.geometry.radius_cm)
                .prefix("半径 ")
                .suffix(" cm")
                .speed(0.1),
        );
        ui.add(
            egui::DragValue::new(&mut self.scene.geometry.tof_offset_x)
                .prefix("TOF dx ")
                .suffix(" cm")
                .speed(0.1),
        );
        ui.add(
            egui::DragValue::new(&mut self.scene.geometry.tof_offset_y)
                .prefix("TOF dy ")
                .suffix(" cm")
                .speed(0.1),
        );
        let mut yaw_deg = self.scene.geometry.tof_yaw_offset.to_degrees();
        if ui
            .add(
                egui::DragValue::new(&mut yaw_deg)
                    .prefix("TOF yaw ")
                    .suffix(" °")
                    .speed(0.5),
            )
            .changed()
        {
            self.scene.geometry.tof_yaw_offset = yaw_deg.to_radians();
        }

        ui.separator();
        ui.heading("显示");
        egui::ComboBox::from_label("着色")
            .selected_text(color_mode_label(self.scene.display.color_mode))
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut self.scene.display.color_mode,
                    ColorMode::Intensity,
                    "强度分层",
                );
                ui.selectable_value(&mut self.scene.display.color_mode, ColorMode::Angle, "角度");
                ui.selectable_value(
                    &mut self.scene.display.color_mode,
                    ColorMode::Uniform,
                    "单色",
                );
            });

        if self.scene.display.color_mode == ColorMode::Intensity {
            ui.separator();
            ui.heading("强度区间颜色");
            ui.label(
                RichText::new("半开区间 [min, max)，最后一档含 max；强度按原始数值匹配（如 0–255）")
                    .small()
                    .color(Color32::GRAY),
            );

            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut self.band_regen_start)
                        .prefix("起 ")
                        .speed(1.0),
                );
                ui.add(
                    egui::DragValue::new(&mut self.band_regen_end)
                        .prefix("止 ")
                        .speed(1.0),
                );
                ui.add(
                    egui::DragValue::new(&mut self.band_regen_step)
                        .prefix("步长 ")
                        .speed(1.0)
                        .range(1.0..=255.0),
                );
            });
            ui.horizontal(|ui| {
                if ui.button("按步长重建区间").clicked() {
                    self.scene.display.intensity.regenerate(
                        self.band_regen_start,
                        self.band_regen_end,
                        self.band_regen_step,
                    );
                    self.status = format!(
                        "已重建 {} 个强度区间",
                        self.scene.display.intensity.bands.len()
                    );
                }
                if ui.button("恢复默认 0–255/10").clicked() {
                    self.scene.display.intensity =
                        scene::IntensityColorConfig::default_0_255_step10();
                    self.band_regen_start = 0.0;
                    self.band_regen_end = 255.0;
                    self.band_regen_step = 10.0;
                    self.status = "已恢复默认强度区间颜色".into();
                }
            });

            ui.horizontal(|ui| {
                ui.label("未命中颜色");
                let mut fb = self.scene.display.intensity.fallback_rgb();
                if ui.color_edit_button_srgb(&mut fb).changed() {
                    self.scene.display.intensity.set_fallback_rgb(fb);
                }
            });

            if ui.button("＋ 添加区间").clicked() {
                let last_max = self
                    .scene
                    .display
                    .intensity
                    .bands
                    .last()
                    .map(|b| b.max)
                    .unwrap_or(0.0);
                self.scene.display.intensity.bands.push(scene::IntensityBand::new(
                    last_max,
                    last_max + self.band_regen_step.max(1.0),
                    200,
                    200,
                    200,
                ));
            }

            egui::ScrollArea::vertical()
                .max_height(280.0)
                .id_salt("intensity_bands")
                .show(ui, |ui| {
                    let mut remove_idx: Option<usize> = None;
                    for (i, band) in self.scene.display.intensity.bands.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(format!("#{}", i + 1));
                            ui.add(
                                egui::DragValue::new(&mut band.min)
                                    .prefix("[")
                                    .speed(0.5)
                                    .range(-1.0e6..=1.0e6),
                            );
                            ui.label(",");
                            ui.add(
                                egui::DragValue::new(&mut band.max)
                                    .suffix(")")
                                    .speed(0.5)
                                    .range(-1.0e6..=1.0e6),
                            );
                            let mut rgb = band.rgb();
                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                band.set_rgb(rgb);
                            }
                            // 色块预览
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(18.0, 14.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().rect_filled(
                                rect,
                                2.0,
                                Color32::from_rgb(band.r, band.g, band.b),
                            );
                            if ui.small_button("删").clicked() {
                                remove_idx = Some(i);
                            }
                        });
                    }
                    if let Some(i) = remove_idx {
                        if self.scene.display.intensity.bands.len() > 1 {
                            self.scene.display.intensity.bands.remove(i);
                        }
                    }
                });
        }

        ui.checkbox(&mut self.scene.display.show_robot, "显示机身");
        ui.checkbox(&mut self.scene.display.show_tof, "显示 TOF");
        ui.checkbox(&mut self.scene.display.show_trajectory, "显示轨迹");
        ui.add(
            egui::Slider::new(&mut self.scene.display.point_size, 1.0..=6.0).text("点大小"),
        );

        if let Some((wx, wy)) = self.map.cursor_world {
            ui.separator();
            ui.heading("光标坐标");
            ui.label(format!("X = {wx:.2} cm"));
            ui.label(format!("Y = {wy:.2} cm"));
        }

        ui.separator();
        ui.label(
            RichText::new("快捷键：A/D 上一/下一帧，Q/E 上/下 50 帧")
                .small()
                .color(Color32::GRAY),
        );

        ui.separator();
        if ui.button("保存设置").clicked() {
            self.settings.display = self.scene.display.clone();
            self.settings.robot = RobotConfig {
                robot_radius: self.scene.geometry.radius_cm,
                tof_offset_x: self.scene.geometry.tof_offset_x,
                tof_offset_y: self.scene.geometry.tof_offset_y,
                tof_yaw_offset: self.scene.geometry.tof_yaw_offset,
            };
            self.settings.point_frame = self.scene.point_frame;
            self.settings.save();
            self.status = "设置已保存".into();
        }
    }
}

fn chrono_like_stamp() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{ms}")
}
