//! Hashing during the transfer: whenever the bytes written in order from
//! the start grow by a chunk, they are read back and hashed, so most of
//! the cost is paid before the last byte arrives (ARCHITECTURE §7.6).

use std::sync::Arc;

use bw_core::ports::{StorageError, StoragePort};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use super::digests::{CHUNK, Digests, PartFile};
use crate::progress::Progress;

/// The hashing task of one attempt.
pub(crate) struct Prefix {
    stop: oneshot::Sender<()>,
    task: JoinHandle<Result<Digests, StorageError>>,
}

impl Prefix {
    pub fn start(storage: Arc<dyn StoragePort>, progress: Arc<Progress>, digests: Digests) -> Self {
        let (stop, stopped) = oneshot::channel();
        let follower = Follower {
            storage,
            progress,
            digests,
        };
        let task = tokio::spawn(follower.follow(stopped));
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

/// What the hashing task works on.
struct Follower {
    storage: Arc<dyn StoragePort>,
    progress: Arc<Progress>,
    digests: Digests,
}

impl Follower {
    async fn follow(mut self, mut stopped: oneshot::Receiver<()>) -> Result<Digests, StorageError> {
        if self.digests.is_empty() {
            // Nothing to hash: wait for the end without reading.
            drop(stopped.await);
            return Ok(self.digests);
        }
        loop {
            let ready = self.progress.coverage().prefix_end();
            let hashed = self.digests.hashed();
            if ready >= hashed.saturating_add(CHUNK) {
                let whole_chunks = ready - (ready - hashed) % CHUNK;
                let file = PartFile {
                    storage: &*self.storage,
                    part: &self.progress.part,
                };
                while self.digests.hash_chunk(&file, whole_chunks).await? {}
                continue;
            }
            tokio::select! {
                biased;
                _ = &mut stopped => return Ok(self.digests),
                () = self.progress.written() => {}
            }
        }
    }
}
