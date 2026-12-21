//! What a connection's stream has delivered, and when it last did.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

/// Written by the connection's task as chunks arrive; read by the
/// coordinator at each sample.
#[derive(Debug)]
pub(super) struct Received {
    bytes: AtomicU64,
    /// When the last chunk arrived; the request's time until one does.
    last_at: Mutex<Instant>,
}

impl Received {
    pub fn new(requested_at: Instant) -> Self {
        Self {
            bytes: AtomicU64::new(0),
            last_at: Mutex::new(requested_at),
        }
    }

    /// Bytes read from the stream, claimed or not.
    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }

    pub fn last_at(&self) -> Instant {
        *self.last_at.lock().expect("received lock")
    }

    pub fn add(&self, bytes: u64, at: Instant) {
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
        *self.last_at.lock().expect("received lock") = at;
    }
}
