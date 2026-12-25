//! The end of an attempt that fetched every range: checkpoint, verify,
//! then move the part into place and run the remaining steps, or after a
//! mismatch start over once and then fail (ARCHITECTURE §5.1, §7.6).

use bw_core::checksum::Checksum;
use bw_core::ids::JobId;
use bw_core::job::{Event, JobErrorKind};
use bw_core::path::ConflictPolicy;
use bw_core::ports::{
    AdapterFailure, DomainEvent, JobRecord, ResourceRecord, Retry, StateWrite, StorageError, StorageErrorKind,
};
use bw_core::segment::SegmentMap;

use super::{Attempt, Prepared};
use crate::actor::Halt;
use crate::halt::{app_failure, file_exists, folder_in_the_way, storage_halt};
use crate::jobs::Change;
use crate::plan::Plan;
use crate::progress::Coverage;
use crate::verify::{Prefix, Verdict};

pub(super) const COMMAND: &str = "verify";

impl Attempt<'_> {
    /// Stores the size of a file the server gave none for, once every byte
    /// is on disk and matched, with a complete map: a part a refused
    /// finalize keeps is then placed by the next attempt without fetching
    /// it again.
    async fn settle_size(&self, prepared: &Prepared) -> Result<(), Halt> {
        let Coverage::Prefix(size) = prepared.progress.coverage() else {
            return Ok(());
        };
        let Ok(mut map) = SegmentMap::new(size) else {
            return Ok(());
        };
        map.mark_complete(0..size);
        let resource = ResourceRecord {
            size: Some(size),
            ..prepared.resource.clone()
        };
        let map = StateWrite::PutSegmentMap {
            resource: resource.id,
            map: map.encode(),
        };
        let writes = vec![StateWrite::PutResource(resource), map];
        self.shared.jobs.commit(writes).await.map_err(app_failure)
    }

    /// Verifies and places a job whose bytes are all on disk already.
    pub(super) async fn verify_downloaded(&mut self, plan: Plan, checksums: &[Checksum]) -> Result<(), Halt> {
        let prepared = self.prepare(plan).await?;
        match self.start_hashing(&prepared.progress, checksums).await {
            Ok(prefix) => self.finish(&prepared, prefix).await,
            Err(halt) => Err(self.release(&prepared, halt).await),
        }
    }

    pub(super) async fn finish(&mut self, prepared: &Prepared, prefix: Prefix) -> Result<(), Halt> {
        let progress = &prepared.progress;
        if let Coverage::Blocks(map) = progress.coverage()
            && !map.is_complete()
        {
            prefix.abort();
            let message = format!("got {} of {} bytes", map.completed_bytes(), map.size());
            let failure = AdapterFailure::new(JobErrorKind::Network, Retry::Transient, message);
            return Err(self.release(prepared, Halt::from(failure)).await);
        }
        let checkpointer = &self.shared.checkpointer;
        checkpointer.untrack(&self.shared.jobs, self.id).await;
        if let Err(error) = checkpointer.checkpoint_one(self.shared, progress).await {
            prefix.abort();
            return Err(self.release(prepared, storage_halt(error)).await);
        }
        let jobs = &self.shared.jobs;
        jobs.apply(self.id, Event::BytesComplete, "transfer")
            .await
            .map_err(|_| Halt::Gone)?;
        let (verdict, _placing) = match self.verify(progress, prefix).await {
            Ok(judged) => judged,
            Err(halt) => return Err(self.release(prepared, halt).await),
        };
        match verdict {
            Verdict {
                is_mismatch: false,
                checksums,
                ..
            } => self.place(prepared, checksums).await,
            Verdict {
                has_restarted: false,
                checksums,
                ..
            } => Err(self.restart(progress, checksums).await),
            Verdict { checksums, .. } => Err(self.reject(progress, checksums).await),
        }
    }

    /// Moves the part into place under the job's conflict policy and runs
    /// the remaining steps, once no removal has the job marked, and with
    /// any removal that marks it meanwhile waiting till the job is
    /// complete. A name taken under `Skip` or `Fail` leaves the part where
    /// it is; under `Overwrite` the file goes to the Trash first.
    async fn place(&mut self, prepared: &Prepared, checksums: Vec<Checksum>) -> Result<(), Halt> {
        let placed = match self.placing().await {
            Ok(placed) => placed,
            Err(halt) => return Err(self.let_go(prepared, halt).await),
        };
        let outcome = self.place_now(prepared, checksums).await;
        drop(placed);
        outcome
    }

    /// Closes the part of an attempt stopped before it placed it, for its
    /// removal to delete or the next attempt to verify again.
    async fn let_go(&self, prepared: &Prepared, halt: Halt) -> Halt {
        match self.shared.storage.close(prepared.progress.part).await {
            Ok(()) => halt,
            Err(error) => storage_halt(error),
        }
    }

    async fn place_now(&self, prepared: &Prepared, checksums: Vec<Checksum>) -> Result<(), Halt> {
        self.settle_size(prepared).await?;
        let (jobs, progress) = (&self.shared.jobs, &prepared.progress);
        let job = jobs.get(self.id).await.map_err(|_| Halt::Gone)?;
        if job.conflict.policy == ConflictPolicy::Overwrite {
            self.replace(prepared).await?;
        }
        let placed = self
            .shared
            .storage
            .finalize(progress.part, job.conflict.policy)
            .await
            .map_err(|error| not_placed(error, job.conflict.policy))?;
        let final_name = placed
            .as_path()
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned);
        if let Some(final_name) = final_name {
            jobs.update(self.id, |job| job.name = final_name, Vec::new())
                .await
                .map_err(app_failure)?;
        }
        let verified = Change {
            event: Event::Verified,
            command: COMMAND,
            edit: |job: &mut JobRecord| job.checksums = checksums,
            extra: Vec::new(),
            notes: Vec::new(),
        };
        jobs.apply_change(self.id, verified)
            .await
            .map_err(|_| Halt::Gone)?;
        jobs.apply(self.id, Event::StepsSucceeded, "post-process")
            .await
            .map_err(|_| Halt::Gone)?;
        Ok(())
    }
}

impl Attempt<'_> {
    /// Takes the job's name from the file there: a finished job that owns
    /// it lets go first, in a commit of its own, so no moment has two
    /// owners; it takes the name back when the file stays.
    async fn replace(&self, prepared: &Prepared) -> Result<(), Halt> {
        let owners = self.shared.owners(&prepared.target, self.id).await;
        let owners = owners.map_err(app_failure)?;
        self.mark_replaced(&owners, true).await?;
        if let Err(halt) = self.clear(prepared).await {
            self.mark_replaced(&owners, false).await?;
            return Err(halt);
        }
        Ok(())
    }

    /// Marks each of `owners` as having had its file replaced, or not.
    pub(crate) async fn mark_replaced(&self, owners: &[JobId], is_replaced: bool) -> Result<(), Halt> {
        if owners.is_empty() {
            return Ok(());
        }
        let jobs = &self.shared.jobs;
        let mark = |job: &mut JobRecord| job.is_file_replaced = is_replaced;
        jobs.update_many(owners, mark, Vec::new())
            .await
            .map_err(app_failure)?;
        for &job in owners {
            jobs.events.publish(DomainEvent::JobUpdated {
                job,
                has_moved: false,
            });
        }
        Ok(())
    }

    /// Moves a file with the job's name to the Trash, so the part can take
    /// its name; a folder there, or a file that will not go, keeps the part
    /// and fails the job. A link goes itself, never what it points to.
    async fn clear(&self, prepared: &Prepared) -> Result<(), Halt> {
        let storage = &self.shared.storage;
        let error = match storage.trash(&prepared.target).await {
            Ok(_) => return Ok(()),
            Err(error) if error.kind == StorageErrorKind::NotFound => return Ok(()),
            Err(error) => error,
        };
        let halt = match error.kind {
            StorageErrorKind::IsFolder => folder_in_the_way(),
            _ => storage_halt(error),
        };
        match storage.close(prepared.progress.part).await {
            Ok(()) => Err(halt),
            Err(error) => Err(storage_halt(error)),
        }
    }
}

fn not_placed(error: StorageError, policy: ConflictPolicy) -> Halt {
    if error.kind == StorageErrorKind::AlreadyExists {
        return file_exists(policy);
    }
    storage_halt(error)
}
