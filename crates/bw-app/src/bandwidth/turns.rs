//! Deficit round-robin over a job's connections, so they share its rate by
//! bytes whatever their chunk sizes.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};

use bw_core::ids::JobId;
use tokio::sync::Mutex;

use super::Bandwidth;
use super::credit::Credit;
use crate::version::Changes;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Quantum {
    pub version: u64,
    pub bytes: u64,
}

impl Quantum {
    fn left(&self, version: u64) -> u64 {
        if self.version == version { self.bytes } else { 0 }
    }

    fn spend(&mut self, available: u64) -> u64 {
        let bytes = available.min(self.bytes);
        self.bytes -= bytes;
        bytes
    }
}

pub(super) struct Reader {
    pub quantum: Quantum,
    pub left: u64,
}

pub(super) struct Turns {
    bandwidth: Arc<Bandwidth>,
    job: JobId,
    changes: Changes,
    line: Mutex<Credit>,
    spare: StdMutex<Quantum>,
    /// Low bit: whether a bucket above the job has a rate; other bits: the
    /// levels' version. Cached so a chunk takes the limiter's lock only after a
    /// change.
    limited_at: AtomicU64,
}

const NOT_LOOKED: u64 = u64::MAX;

impl Drop for Turns {
    fn drop(&mut self) {
        let spare = *self.spare.get_mut().expect("spare lock");
        self.bandwidth.leave(self.job, self.line.get_mut(), spare);
    }
}

impl Turns {
    pub fn new(bandwidth: &Arc<Bandwidth>, job: JobId, changes: Changes) -> Self {
        Self {
            bandwidth: Arc::clone(bandwidth),
            job,
            changes,
            line: Mutex::new(Credit::default()),
            spare: StdMutex::new(Quantum::default()),
            limited_at: AtomicU64::new(NOT_LOOKED),
        }
    }

    pub async fn take(&self, available: u64, reader: &mut Reader) -> u64 {
        let passed = self.paid(available, reader).await;
        reader.left = reader.left.saturating_sub(passed);
        passed
    }

    async fn paid(&self, available: u64, reader: &mut Reader) -> u64 {
        let version = self.changes.get();
        if !self.has_limit(version) {
            return available;
        }
        if reader.quantum.left(version) == 0 {
            reader.quantum = self.take_spare(version);
        }
        if reader.quantum.left(version) == 0 {
            let mut credit = self.line.lock().await;
            let wanted = reader.left.max(available);
            let Some(paid) = self.bandwidth.pass(self.job, wanted, &mut credit).await else {
                return available;
            };
            reader.quantum = paid;
        }
        reader.quantum.spend(available)
    }

    fn has_limit(&self, version: u64) -> bool {
        let looked = self.limited_at.load(Ordering::Acquire);
        if looked != NOT_LOOKED && looked >> 1 == version {
            return looked & 1 == 1;
        }
        let has_limit = self.bandwidth.has_limit(self.job);
        let looked = (version << 1) | u64::from(has_limit);
        self.limited_at.store(looked, Ordering::Release);
        has_limit
    }

    pub fn keep(&self, left: Quantum) {
        let mut spare = self.spare.lock().expect("spare lock");
        if left.version == spare.version {
            spare.bytes = spare.bytes.saturating_add(left.bytes);
        } else if left.version > spare.version {
            *spare = left;
        }
    }

    fn take_spare(&self, version: u64) -> Quantum {
        let mut spare = self.spare.lock().expect("spare lock");
        if spare.version != version {
            return Quantum::default();
        }
        std::mem::replace(&mut *spare, Quantum { version, bytes: 0 })
    }
}
