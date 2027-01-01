use bw_core::ports::{Checkpoint, DomainEvent, StateWrite};

use super::Jobs;
use crate::AppError;

impl Jobs {
    /// The caller holds whatever lock the writes need. A busy commit is
    /// normal: the scrub's retries handle it.
    /// Returns the events the commit published, after the commit.
    pub async fn write(&self, writes: Vec<StateWrite>) -> Result<Vec<DomainEvent>, AppError> {
        let held = self.full.take();
        let batch: Vec<StateWrite> = held.writes().chain(writes).collect();
        match self.state.commit_with_events(batch).await {
            Ok((committed, published)) => {
                self.checkpointed(committed.checkpoint);
                Ok(published)
            }
            Err(error) => {
                self.full.restore(held);
                Err(self.refusal(error).await)
            }
        }
    }

    fn checkpointed(&self, checkpoint: Checkpoint) {
        if checkpoint == Checkpoint::NotNeeded {
            return;
        }
        if let Checkpoint::Failed(kind) = checkpoint {
            let line = format!(
                "store_checkpoint_failed {{ kind: {} }}: emptying the store's write-ahead log after a \
                 commit failed on disk; the commit is stored, and the scrub stays owed",
                kind.name()
            );
            self.warnings.send(line);
        }
        self.scrub_asked.send_replace(());
    }
}
