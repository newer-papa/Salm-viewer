use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use protocol::{decode_payload, FRAME_MAGIC};
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use tracing::{info, warn};

use crate::error::NetError;
use crate::queue::BoundedFrameQueue;

#[derive(Debug, Clone)]
pub enum ConnectionEvent {
    Connecting,
    Connected,
    Disconnected { reason: String },
    Reconnecting { attempt: u32 },
    FrameError { message: String },
}

#[derive(Debug, Clone, Default)]
pub struct NetStats {
    pub dropped_frames: u64,
    pub frames_received: u64,
    pub decode_errors: u64,
}

/// Handle to background TCP receive loop.
pub struct NetHandle {
    queue: Arc<BoundedFrameQueue>,
    events: mpsc::UnboundedReceiver<ConnectionEvent>,
    stop: Arc<AtomicBool>,
    connected: Arc<AtomicBool>,
    frames_received: Arc<std::sync::atomic::AtomicU64>,
    decode_errors: Arc<std::sync::atomic::AtomicU64>,
    _rt: Runtime,
}

impl NetHandle {
    pub fn start(host: String, port: u16, queue_capacity: usize) -> Result<Self, NetError> {
        let rt = Runtime::new()?;
        let queue = BoundedFrameQueue::new(queue_capacity);
        let (tx, rx) = mpsc::unbounded_channel();
        let stop = Arc::new(AtomicBool::new(false));
        let connected = Arc::new(AtomicBool::new(false));
        let frames_received = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let decode_errors = Arc::new(std::sync::atomic::AtomicU64::new(0));

        let stop_c = stop.clone();
        let connected_c = connected.clone();
        let queue_c = queue.clone();
        let fr = frames_received.clone();
        let de = decode_errors.clone();

        rt.spawn(async move {
            let mut attempt: u32 = 0;
            while !stop_c.load(Ordering::Relaxed) {
                let _ = tx.send(ConnectionEvent::Connecting);
                if attempt > 0 {
                    let _ = tx.send(ConnectionEvent::Reconnecting { attempt });
                }
                match TcpStream::connect((host.as_str(), port)).await {
                    Ok(stream) => {
                        attempt = 0;
                        connected_c.store(true, Ordering::Relaxed);
                        let _ = tx.send(ConnectionEvent::Connected);
                        info!("TCP connected to {host}:{port}");
                        if let Err(e) =
                            recv_loop(stream, &queue_c, &stop_c, &fr, &de, &tx).await
                        {
                            warn!("recv loop ended: {e}");
                            let _ = tx.send(ConnectionEvent::Disconnected {
                                reason: e.to_string(),
                            });
                        }
                        connected_c.store(false, Ordering::Relaxed);
                    }
                    Err(e) => {
                        let _ = tx.send(ConnectionEvent::Disconnected {
                            reason: e.to_string(),
                        });
                    }
                }
                if stop_c.load(Ordering::Relaxed) {
                    break;
                }
                attempt = attempt.saturating_add(1);
                let backoff = Duration::from_millis((200u64 * attempt as u64).min(3000));
                tokio::time::sleep(backoff).await;
            }
        });

        Ok(Self {
            queue,
            events: rx,
            stop,
            connected,
            frames_received,
            decode_errors,
            _rt: rt,
        })
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    pub fn queue(&self) -> &Arc<BoundedFrameQueue> {
        &self.queue
    }

    pub fn poll_events(&mut self) -> Vec<ConnectionEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.events.try_recv() {
            out.push(ev);
        }
        out
    }

    pub fn stats(&self) -> NetStats {
        NetStats {
            dropped_frames: self.queue.dropped(),
            frames_received: self.frames_received.load(Ordering::Relaxed),
            decode_errors: self.decode_errors.load(Ordering::Relaxed),
        }
    }
}

impl Drop for NetHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

async fn recv_loop(
    mut stream: TcpStream,
    queue: &BoundedFrameQueue,
    stop: &AtomicBool,
    frames_received: &std::sync::atomic::AtomicU64,
    decode_errors: &std::sync::atomic::AtomicU64,
    tx: &mpsc::UnboundedSender<ConnectionEvent>,
) -> Result<(), NetError> {
    let mut len_buf = [0u8; 4];
    while !stop.load(Ordering::Relaxed) {
        stream.read_exact(&mut len_buf).await?;
        let len = u32::from_le_bytes(len_buf) as usize;
        if len < 4 || len > 64 * 1024 * 1024 {
            decode_errors.fetch_add(1, Ordering::Relaxed);
            let _ = tx.send(ConnectionEvent::FrameError {
                message: format!("invalid length prefix: {len}"),
            });
            return Err(NetError::Disconnected);
        }
        let mut payload = vec![0u8; len];
        stream.read_exact(&mut payload).await?;

        if payload.len() >= 4 && payload[0..4] != FRAME_MAGIC {
            decode_errors.fetch_add(1, Ordering::Relaxed);
            let _ = tx.send(ConnectionEvent::FrameError {
                message: "bad magic".into(),
            });
            continue;
        }

        match decode_payload(&payload) {
            Ok(frame) => {
                frames_received.fetch_add(1, Ordering::Relaxed);
                queue.push(frame);
            }
            Err(e) => {
                decode_errors.fetch_add(1, Ordering::Relaxed);
                let _ = tx.send(ConnectionEvent::FrameError {
                    message: e.to_string(),
                });
            }
        }
    }
    Ok(())
}
