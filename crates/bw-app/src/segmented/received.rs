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
    /// Bytes of its claims that count as on disk.
    settled: AtomicU64,
    /// When the last chunk arrived; the request's time until one does.
    last_at: Mutex<Instant>,
    /// Claims of a checked response, on disk or on their way, that do not
    /// count until the check passes.
    unchecked: Mutex<Vec<Range<u64>>>,
    /// The claims of its response that failed a content digest, to fetch
    /// again; empty when the coordinator took them first.
    rejected: Mutex<Option<Vec<Range<u64>>>>,
    /// The rest of its segment it gave back unasked, to wait out a quiet
    /// period without a connection.
    given_back: Mutex<Option<Range<u64>>>,
}

impl Received {
    pub fn new(requested_at: Instant) -> Self {
        Self {
            bytes: AtomicU64::new(0),
            settled: AtomicU64::new(0),
            last_at: Mutex::new(requested_at),
            unchecked: Mutex::new(Vec::new()),
            rejected: Mutex::new(None),
            given_back: Mutex::new(None),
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

    pub fn give_back(&self, rest: Range<u64>) {
        *self.given_back.lock().expect("received lock") = Some(rest);
    }

    pub fn take_given_back(&self) -> Option<Range<u64>> {
        self.given_back.lock().expect("received lock").take()
    }
}
