//! Every commit the engine makes to its store goes through [`Jobs::write`],
//! which acts on what the commit's checkpoint did (ARCHITECTURE §8.1).

use bw_core::ports::{Checkpoint, StateError, StateWrite};

use super::Jobs;

impl Jobs {
    /// Stores `writes` in one commit. The caller holds whatever lock the
    /// writes need. A commit that marked the scrub owed asks for the scrub,
    /// and one whose checkpoint failed on disk is logged as it happens; a
    /// busy one is normal, and the scrub's retries handle it.
    pub async fn write(&self, writes: Vec<StateWrite>) -> Result<(), StateError> {
        let committed = self.state.commit(writes).await?;
        self.checkpointed(committed.checkpoint);
        Ok(())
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
