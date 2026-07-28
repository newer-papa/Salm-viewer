use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use protocol::Frame;

/// Bounded queue: on overflow drop oldest and count drops.
#[derive(Debug)]
pub struct BoundedFrameQueue {
    inner: Mutex<Inner>,
}

#[derive(Debug)]
struct Inner {
    q: VecDeque<Frame>,
    capacity: usize,
    dropped: u64,
}

impl BoundedFrameQueue {
    pub fn new(capacity: usize) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(Inner {
                q: VecDeque::with_capacity(capacity),
                capacity: capacity.max(1),
                dropped: 0,
            }),
        })
    }

    pub fn push(&self, frame: Frame) {
        let mut g = self.inner.lock().expect("queue lock");
        while g.q.len() >= g.capacity {
            g.q.pop_front();
            g.dropped += 1;
        }
        g.q.push_back(frame);
    }

    pub fn pop(&self) -> Option<Frame> {
        self.inner.lock().expect("queue lock").q.pop_front()
    }

    /// Drain up to `max` frames (keep newest bias by draining all then taking last max).
    pub fn drain_latest(&self, max: usize) -> Vec<Frame> {
        let mut g = self.inner.lock().expect("queue lock");
        if g.q.is_empty() {
            return Vec::new();
        }
        let mut all: Vec<Frame> = g.q.drain(..).collect();
        if all.len() > max {
            let skip = all.len() - max;
            all.drain(0..skip);
        }
        all
    }

    pub fn len(&self) -> usize {
        self.inner.lock().expect("queue lock").q.len()
    }

    pub fn dropped(&self) -> u64 {
        self.inner.lock().expect("queue lock").dropped
    }

    pub fn clear(&self) {
        let mut g = self.inner.lock().expect("queue lock");
        g.q.clear();
    }
}
