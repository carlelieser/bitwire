//! Hashing during the transfer: whenever the bytes written in order from
//! the start grow by a chunk, they are read back and hashed, so most of
//! the cost is paid before the last byte arrives (ARCHITECTURE §7.6).

use std::sync::Arc;

use bw_core::ports::{StorageError, StoragePort};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use super::digests::{CHUNK, Digests};
use crate::progress::Progress;

/// The hashing task of one attempt.
pub(crate) struct Prefix {
    stop: oneshot::Sender<()>,
    task: JoinHandle<Result<Digests, StorageError>>,
}

impl Prefix {
    pub fn start(storage: Arc<dyn StoragePort>, progress: Arc<Progress>, digests: Digests) -> Self {
        let (stop, stopped) = oneshot::channel();
        let task = tokio::spawn(follow(storage, progress, digests, stopped));
        Self { stop, task }
    }

    /// Lets the chunk being hashed finish and hands the hashers back.
    pub async fn stop(self) -> Result<Digests, StorageError> {
        // The task may have ended already, on a read error it returns.
        self.stop.send(()).ok();
        self.task
            .await
            .unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()))
    }

    /// Drops the hashers: the attempt ended without its last byte.
    pub fn abort(self) {
        self.task.abort();
    }
}

async fn follow(
    storage: Arc<dyn StoragePort>,
    progress: Arc<Progress>,
    mut digests: Digests,
    mut stopped: oneshot::Receiver<()>,
) -> Result<Digests, StorageError> {
    if digests.is_empty() {
        // Nothing to hash: wait for the end without reading.
        drop(stopped.await);
        return Ok(digests);
    }
    loop {
        let ready = progress.coverage().prefix_end();
        if ready >= digests.hashed().saturating_add(CHUNK) {
            let whole_chunks = ready - (ready - digests.hashed()) % CHUNK;
            digests = digests
                .hash_to(&*storage, &progress.part, whole_chunks, |_| {})
                .await?;
            continue;
        }
        tokio::select! {
            biased;
            _ = &mut stopped => return Ok(digests),
            () = progress.written() => {}
        }
    }
}
