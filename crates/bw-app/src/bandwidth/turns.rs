//! A job's connections taking turns under the limiter. A turn pays one
//! piece, the connection's quantum, which it passes over as many chunks as
//! it takes (deficit round-robin), so the connections share the job's rate
//! by bytes whatever their chunk sizes.

use std::sync::{Arc, Mutex as StdMutex};

use bw_core::ids::JobId;
use tokio::sync::Mutex;

use super::Bandwidth;
use super::credit::Credit;

/// Bytes a connection paid for and has not passed, under the limiter's
/// rates version they were paid at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Quantum {
    pub version: u64,
    pub bytes: u64,
}

impl Quantum {
    /// What is left of it while the rates are still at `version`.
    fn left(&self, version: u64) -> u64 {
        if self.version == version { self.bytes } else { 0 }
    }

    fn spend(&mut self, available: u64) -> u64 {
        let bytes = available.min(self.bytes);
        self.bytes -= bytes;
        bytes
    }
}

/// One stream's side of the turns: what it paid for and has not passed,
/// and how much of its range is left to pass.
pub(super) struct Reader {
    pub quantum: Quantum,
    pub left: u64,
}

/// What a job's streams share: the limiter, the line its connections wait
/// in with what the job has paid for, and what ended streams left over.
pub(super) struct Turns {
    bandwidth: Arc<Bandwidth>,
    job: JobId,
    line: Mutex<Credit>,
    spare: StdMutex<Quantum>,
}

impl Drop for Turns {
    fn drop(&mut self) {
        let spare = *self.spare.get_mut().expect("spare lock");
        self.bandwidth.leave(self.job, self.line.get_mut(), spare);
    }
}

impl Turns {
    pub fn new(bandwidth: &Arc<Bandwidth>, job: JobId) -> Self {
        Self {
            bandwidth: Arc::clone(bandwidth),
            job,
            line: Mutex::new(Credit::default()),
            spare: StdMutex::new(Quantum::default()),
        }
    }

    /// How many of `available` bytes `reader` may pass now: from its
    /// quantum, else from what an ended stream left, else after a turn in
    /// line that pays a new one, no larger than the rest of its range.
    pub async fn take(&self, available: u64, reader: &mut Reader) -> u64 {
        let passed = self.paid(available, reader).await;
        reader.left = reader.left.saturating_sub(passed);
        passed
    }

    async fn paid(&self, available: u64, reader: &mut Reader) -> u64 {
        if !self.bandwidth.has_limit(self.job) {
            return available;
        }
        let version = self.bandwidth.version();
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

    /// Keeps what an ending stream did not pass for the job's others.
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
