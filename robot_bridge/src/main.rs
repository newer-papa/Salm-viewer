//! Demo TCP bridge: accepts one client and streams synthetic frames (or reads stdin later).
//!
//! Usage:
//!   robot_bridge --listen 0.0.0.0:9000
//!   robot_bridge --listen 127.0.0.1:9000 --rate 20

use std::f32::consts::PI;
use std::net::SocketAddr;
use std::time::Duration;

use anyhow::Result;
use clap::Parser;
use protocol::{encode_frame, Frame, Point, Pose};
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tracing::{info, warn};

#[derive(Parser, Debug)]
#[command(name = "robot_bridge", about = "TCP frame demo sender for slam-viewer")]
struct Args {
    /// Listen address
    #[arg(long, default_value = "0.0.0.0:9000")]
    listen: String,

    /// Frames per second
    #[arg(long, default_value_t = 15.0)]
    rate: f32,

    /// Points per scan
    #[arg(long, default_value_t = 360)]
    points: usize,

    /// Robot radius used only for synthetic cloud ring (cm)
    #[arg(long, default_value_t = 80.0)]
    cloud_radius: f32,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter("info")
        .init();
    let args = Args::parse();
    let addr: SocketAddr = args.listen.parse()?;
    let listener = TcpListener::bind(addr).await?;
    info!("robot_bridge listening on {addr}");

    loop {
        let (stream, peer) = listener.accept().await?;
        info!("client connected: {peer}");
        let rate = args.rate;
        let points = args.points;
        let cloud_radius = args.cloud_radius;
        tokio::spawn(async move {
            if let Err(e) = stream_demo(stream, rate, points, cloud_radius).await {
                warn!("client session ended: {e}");
            }
        });
    }
}

async fn stream_demo(
    mut stream: TcpStream,
    rate: f32,
    n_points: usize,
    cloud_radius: f32,
) -> Result<()> {
    let period = Duration::from_secs_f32(1.0 / rate.max(0.1));
    let mut frame_id: u64 = 0;
    let mut t: f32 = 0.0;
    loop {
        let pose = Pose::from_xy_yaw(t.cos() * 50.0, t.sin() * 30.0, t);
        let mut points = Vec::with_capacity(n_points);
        for i in 0..n_points {
            let a = (i as f32 / n_points as f32) * 2.0 * PI;
            let r = cloud_radius + (a * 3.0 + t).sin() * 5.0;
            let lx = r * a.cos();
            let ly = r * a.sin();
            let (wx, wy, wz) = pose.transform_point(lx, ly, 0.0);
            points.push(Point {
                x: wx,
                y: wy,
                z: wz,
                intensity: 10.0 + 245.0 * ((a + t).sin() * 0.5 + 0.5), // 约 10–255
                angle: a.to_degrees(),
            });
        }
        let ts = (t * 1e9) as u64;
        let frame = Frame::new(frame_id, ts, pose, points);
        let bytes = encode_frame(&frame)?;
        stream.write_all(&bytes).await?;
        frame_id += 1;
        t += 0.05;
        tokio::time::sleep(period).await;
    }
}
