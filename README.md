# slam-viewer

扫地机器 SLAM 点云 / 轨迹 2D 查看器（局域网实时 + 本地 session 回放）。

## 功能

- TCP 实时接收点云 + 位姿（单位 cm）
- 2D 俯视：点云、轨迹、圆形机身、TOF 标记
- 录制 / 打开 session（`meta.json` + `index.sqlite` + `points.bin`）
- 时间轴播放、逐帧、倍速、点选详情

## 构建

需要：Rust stable MSVC、Visual Studio Build Tools（C++ 桌面开发）、Git。

```bash
cargo build --release
```

运行查看器：

```bash
cargo run -p slam-viewer --release
```

运行演示推流（另一终端）：

```bash
cargo run -p robot_bridge --release -- --listen 127.0.0.1:9000 --rate 15
```

然后在 UI 中点击「连接」（默认 `127.0.0.1:9000`）。

## Workspace

```
crates/protocol  帧编解码
crates/storage   session 读写
crates/net       TCP 客户端
crates/scene     轨迹 / 机身 / 点选
crates/app       egui 应用
robot_bridge     演示推流
```

## 协议摘要

长度前缀 `u32 LE` + `PCFR` header + 点数组（每点 `x,y,z,intensity,angle`，f32，位置 cm）。
