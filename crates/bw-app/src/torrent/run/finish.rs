//! The end of a torrent attempt that verified every selected piece: each
//! file takes its name under the job's conflict policy, and the job is
//! complete (ARCHITECTURE §5.1). The piece hashes were the check, so
//! verifying has nothing left to hash.

use bw_core::job::Event;
use bw_core::path::{ConflictPolicy, PartHandle, TargetPath};
use bw_core::ports::{StateWrite, StorageErrorKind};

use super::parts::placed_target;
use super::tally::Tally;
use super::{Job, Parts};
use crate::actor::Halt;
use crate::halt::{app_failure, file_exists, folder_in_the_way, invalid_target, storage_halt};
use crate::transfer::Attempt;

impl Attempt<'_> {
    pub(super) async fn finish_torrent(
        &self,
        job: &mut Job,
        tally: &mut Tally,
        mut parts: Parts,
    ) -> Result<(), Halt> {
        let storage = self.shared.storage.as_ref();
        if let Err(halt) = self.checkpoint_torrent(tally, &parts).await {
            drop(parts.close(storage).await);
            return Err(halt);
        }
        let jobs = &self.shared.jobs;
        jobs.apply(self.id, Event::BytesComplete, "swarm")
            .await
            .map_err(|_| Halt::Gone)?;
        let placed = self.place_files(job, tally, &mut parts).await;
        // The store stays with the job, whose pieces it completes for
        // seeding; removing the job removes it.
        if let Some(store) = parts.store.take() {
            storage.close(store).await.map_err(storage_halt)?;
        }
        placed?;
        jobs.apply(self.id, Event::Verified, "verify")
            .await
            .map_err(|_| Halt::Gone)?;
        jobs.apply(self.id, Event::StepsSucceeded, "post-process")
            .await
            .map_err(|_| Halt::Gone)?;
        Ok(())
    }

    /// Finalizes each selected file's part, keeping where a renamed one
    /// went; on a refusal the rest keep their parts. A skipped file's part
    /// stays a part, like the store, until the job goes.
    async fn place_files(&self, job: &mut Job, tally: &Tally, parts: &mut Parts) -> Result<(), Halt> {
        let storage = self.shared.storage.as_ref();
        let files = std::mem::take(&mut parts.files);
        let mut outcome = Ok(());
        for (index, part) in files.into_iter().enumerate() {
            let Some(part) = part else { continue };
            if outcome.is_err() || !tally.is_selected(index) {
                drop(storage.close(part).await);
                continue;
            }
            outcome = self.place_file(job, index, part).await;
        }
        let write = StateWrite::PutTorrent {
            job: self.id,
            torrent: Box::new(job.torrent.clone()),
        };
        self.shared.jobs.commit(vec![write]).await.map_err(app_failure)?;
        outcome
    }

    async fn place_file(&self, job: &mut Job, index: usize, part: PartHandle) -> Result<(), Halt> {
        let storage = self.shared.storage.as_ref();
        let policy = job.record.conflict.policy;
        let wanted = placed_target(&job.folder, &job.torrent.placed, index).map_err(invalid_target)?;
        if policy == ConflictPolicy::Overwrite {
            self.replace_at(&wanted, part).await?;
        }
        let finalized = storage
            .finalize(part, policy)
            .await
            .map_err(|error| match error.kind {
                StorageErrorKind::AlreadyExists => file_exists(policy),
                _ => storage_halt(error),
            })?;
        if let Ok(below) = finalized.as_path().strip_prefix(&job.folder) {
            let components: Option<Vec<&str>> =
                below.components().map(|part| part.as_os_str().to_str()).collect();
            if let Some(components) = components {
                job.torrent.placed[index] = components.join("/");
            }
        }
        Ok(())
    }

    /// Takes `wanted` from the file there as an HTTP job's finish does: a
    /// finished job that owns it lets go first, and takes it back when the
    /// file stays.
    async fn replace_at(&self, wanted: &TargetPath, part: PartHandle) -> Result<(), Halt> {
        let owners = self.shared.owners(wanted, self.id).await.map_err(app_failure)?;
        self.mark_replaced(&owners, true).await?;
        if let Err(halt) = self.clear_for(wanted, part).await {
            self.mark_replaced(&owners, false).await?;
            return Err(halt);
        }
        Ok(())
    }

    /// Moves a file at `wanted` to the Trash, so the part takes its name; a
    /// folder there keeps the part and fails the job.
    async fn clear_for(&self, wanted: &TargetPath, part: PartHandle) -> Result<(), Halt> {
        let storage = self.shared.storage.as_ref();
        let error = match storage.trash(wanted).await {
            Ok(_) => return Ok(()),
            Err(error) if error.kind == StorageErrorKind::NotFound => return Ok(()),
            Err(error) => error,
        };
        drop(storage.close(part).await);
        match error.kind {
            StorageErrorKind::IsFolder => Err(folder_in_the_way()),
            _ => Err(storage_halt(error)),
        }
    }
}
