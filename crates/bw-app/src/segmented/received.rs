//! What a connection's stream has delivered, and when it last did.

use std::ops::Range;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

/// Written by the connection's task as chunks arrive; read by the
/// coordinator at each sample.
#[derive(Debug)]
pub(super) struct Received {
    bytes: AtomicU64,
    /// Bytes of its claims that count as on disk.
    settled: AtomicU64,
    /// When the last chunk arrived; the request's time until one does.
    last_at: Mutex<Instant>,
    /// Its response is checked against a content digest before any of its
    /// claims count.
    is_checking: AtomicBool,
    /// Claims of a checked response, on disk or on their way, that do not
    /// count until the check passes.
    unchecked: Mutex<Vec<Range<u64>>>,
    /// The claims of its response that failed a content digest, to fetch
    /// again; empty when the coordinator took them first.
    rejected: Mutex<Option<Vec<Range<u64>>>>,
}

impl Received {
    pub fn new(requested_at: Instant) -> Self {
        Self {
            bytes: AtomicU64::new(0),
            settled: AtomicU64::new(0),
            last_at: Mutex::new(requested_at),
            is_checking: AtomicBool::new(false),
            unchecked: Mutex::new(Vec::new()),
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

    /// Bytes of its claims that count as on disk.
    pub fn settled(&self) -> u64 {
        self.settled.load(Ordering::Relaxed)
    }

    pub fn settle(&self, bytes: u64) {
        self.settled.fetch_add(bytes, Ordering::Relaxed);
    }

    pub fn is_checking(&self) -> bool {
        self.is_checking.load(Ordering::Relaxed)
    }

    pub fn set_checking(&self, is_checking: bool) {
        self.is_checking.store(is_checking, Ordering::Relaxed);
    }

    /// Holds `claim` back until the response's check passes; claims that
    /// touch are held as one range.
    pub fn hold(&self, claim: Range<u64>) {
        let mut unchecked = self.unchecked.lock().expect("received lock");
        match unchecked.last_mut() {
            Some(last) if last.end == claim.start => last.end = claim.end,
            _ => unchecked.push(claim),
        }
    }

    /// The claims held back so far; whoever takes them first decides
    /// whether they count or are fetched again.
    pub fn take_unchecked(&self) -> Vec<Range<u64>> {
        std::mem::take(&mut *self.unchecked.lock().expect("received lock"))
    }

    pub fn reject(&self, claims: Vec<Range<u64>>) {
        *self.rejected.lock().expect("received lock") = Some(claims);
    }

    pub fn rejected(&self) -> Option<Vec<Range<u64>>> {
        self.rejected.lock().expect("received lock").clone()
    }
}
