//! What a connection's stream has delivered, and when it last did.

use std::ops::Range;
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
    /// What its response failed a content digest for, to fetch again.
    rejected: Mutex<Option<Range<u64>>>,
}

impl Received {
    pub fn new(requested_at: Instant) -> Self {
        Self {
            bytes: AtomicU64::new(0),
            last_at: Mutex::new(requested_at),
            rejected: Mutex::new(None),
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

    pub fn reject(&self, refetch: Range<u64>) {
        *self.rejected.lock().expect("received lock") = Some(refetch);
    }

    pub fn rejected(&self) -> Option<Range<u64>> {
        self.rejected.lock().expect("received lock").clone()
    }
}
