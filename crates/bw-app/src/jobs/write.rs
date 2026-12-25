//! Every commit the engine makes to its store goes through [`Jobs::write`],
//! which acts on what the commit's checkpoint did (ARCHITECTURE §8.1).

use bw_core::ports::{Checkpoint, StateWrite};

use super::Jobs;
use crate::AppError;

impl Jobs {
    /// Stores `writes` in one commit, after any held states. The caller
    /// holds whatever lock the writes need. A commit that marked the scrub
    /// owed asks for the scrub, and one whose checkpoint failed on disk is
    /// logged as it happens; a busy one is normal, and the scrub's retries
    /// handle it.
    pub async fn write(&self, writes: Vec<StateWrite>) -> Result<(), AppError> {
        let held = self.full.take();
        let batch: Vec<StateWrite> = held.writes().chain(writes).collect();
        match self.state.commit(batch).await {
            Ok(committed) => {
                self.checkpointed(committed.checkpoint);
                Ok(())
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
            drop(self.warnings.send(line));
        }
        self.scrub_asked.send_replace(());
    }
}
