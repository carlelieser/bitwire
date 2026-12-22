//! What [`Served`] does wrong on purpose: the content digests its streams
//! give, right or wrong, the bytes it spoils, and the requests it holds.

use std::ops::Range;
use std::time::Duration;

use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, ContentDigests, ProtocolError, Retry, VerifyPort};
use bw_core::request::RangeRequest;
use bw_testkit::fakes::FnvVerifier;

use super::served::{FLIPPED, Served};

/// How long a busy reply asks the client to wait, unless a test says otherwise.
pub const BUSY_FOR: Duration = Duration::from_secs(30);

/// A `503` reply with `Retry-After: {after}`.
pub fn busy(after: Duration) -> AdapterFailure {
    let after = Retry::TransientAfter(after);
    AdapterFailure::new(JobErrorKind::HttpStatus, after, "HTTP 503")
}

impl Served {
    /// Logs a request from `start`, and answers it [`busy`] if one is due.
    pub(super) fn answer_busy(&self, start: u64) -> Result<(), ProtocolError> {
        let now = tokio::time::Instant::now();
        self.requested.lock().expect("requests").push((now, start));
        let mut busy = self.busy_at.lock().expect("busy");
        match busy.iter().position(|at| *at == start) {
            Some(index) => {
                busy.remove(index);
                Err(ProtocolError::Failed(self::busy(self.busy_for)))
            }
            None => Ok(()),
        }
    }

    /// The content digests a stream of `range` gives.
    pub(super) async fn content_digests(&self, range: Range<u64>) -> Option<ContentDigests> {
        let algorithm = self.content_digest.clone()?;
        if range.start < self.undigested_before {
            return None;
        }
        if self.is_digesting_as_whole_file {
            let whole = self.digests.first()?;
            return Some(ContentDigests {
                covers: range,
                digests: vec![(whole.algorithm.clone(), whole.expected.clone())],
            });
        }
        let range = if self.is_digesting_whole_body {
            0..self.body.len() as u64
        } else {
            range
        };
        let is_wrong = {
            let mut wrong = self.wrong_content_at.lock().expect("wrong digests");
            let at = wrong.iter().position(|at| *at == range.start);
            at.map(|at| wrong.remove(at))
        };
        let mut hasher = FnvVerifier::default().hasher(&algorithm).await.expect("fnv");
        hasher.update(&self.body[range.start as usize..range.end as usize]);
        hasher.update(if is_wrong.is_some() { b"wrong" } else { b"" });
        // A body of unknown length is digested to its end, as a `200`
        // without `Content-Length` covers it.
        let end = if self.is_size_known {
            range.end
        } else {
            RangeRequest::OPEN_END
        };
        Some(ContentDigests {
            covers: range.start..end,
            digests: vec![(algorithm, hasher.finish())],
        })
    }

    /// Waits for the gate, or the open gate if there is one, before
    /// answering a request from `held_open_at`.
    pub(super) async fn hold_open(&self, start: u64) {
        if start == self.held_open_at {
            self.reached.send_replace(true);
            let mut gate = self.open_gate.as_ref().unwrap_or(&self.gate).subscribe();
            drop(gate.wait_for(|is_open| *is_open).await);
        }
    }

    /// Spoils the first of `bytes`, a stream from `at`, if one is due.
    pub(super) fn spoil(&self, at: u64, bytes: &mut [u8]) {
        let mut bad = self.bad_bytes_at.lock().expect("bad bytes");
        let Some(index) = bad.iter().position(|start| *start == at) else {
            return;
        };
        bad.remove(index);
        let left = bad.iter().filter(|start| **start == at).count();
        if let Some(first) = bytes.first_mut() {
            *first = FLIPPED - left as u8;
        }
    }

    /// Spoils the byte of `bytes`, a stream of `range`, at the first
    /// offset due inside it.
    pub(super) fn spoil_within(&self, range: &Range<u64>, bytes: &mut [u8]) {
        let mut bad = self.bad_byte_at.lock().expect("bad byte");
        let Some(index) = bad.iter().position(|at| range.contains(at)) else {
            return;
        };
        let at = bad.remove(index);
        let left = bad.iter().filter(|other| **other == at).count();
        bytes[(at - range.start) as usize] = FLIPPED - left as u8;
    }

    /// Where a stream from `start` fails, if it starts before `fail_at`.
    pub(super) fn fails_at(&self, start: u64) -> u64 {
        if start < self.fail_at {
            self.fail_at
        } else {
            u64::MAX
        }
    }

    /// Cuts `bytes`, a stream of `range`, at the first offset due inside it.
    pub(super) fn truncate(&self, range: &Range<u64>, bytes: &mut Vec<u8>) {
        let mut truncated = self.truncated_at.lock().expect("truncated");
        let inside = |at: &u64| range.start < *at && *at < range.end;
        if let Some(index) = truncated.iter().position(inside) {
            let at = truncated.remove(index);
            bytes.truncate((at - range.start) as usize);
        }
    }
}
