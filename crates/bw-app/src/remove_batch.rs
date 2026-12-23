//! One batch of `job.remove` (ARCHITECTURE §9.2), in this order: the
//! jobs are marked so that none starts, stopped, and taken off the list in
//! one transaction; only then are their files moved to the Trash or their
//! parts deleted. So nothing irreversible happens to a job that stays.

use std::collections::HashMap;

use bw_core::ids::{JobId, RemovalId};
use bw_core::job::State;
use bw_core::path::TargetPath;
use bw_core::ports::{
    DomainEvent, JobBelongings, JobRecord, Preallocate, StateWrite, StorageErrorKind, Trashed,
};
use bw_core::scheduler::holds_slot;

use crate::actor::Stop;
use crate::bulk::{Bulk, Skip, Skipped};
use crate::remove::{Data, Removal};
use crate::undo::Removed;
use crate::{AppError, Engine};

/// What one batch removed.
#[derive(Debug, Default)]
pub(crate) struct BatchRemoved {
    pub jobs: Bulk<JobId>,
    pub trashed: usize,
    /// Removed jobs whose file would not go to the Trash, or whose part
    /// would not go: it stays where it was, and Undo can bring the job back.
    pub data_kept: Vec<(JobId, StorageErrorKind)>,
}

/// How a batch removes its jobs, and the removal Undo holds them in.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Removing {
    pub removal: Removal,
    pub undo: RemovalId,
}

/// What a removed job's data needs once the job is off the list.
enum Work {
    Nothing,
    /// Its finished file goes to the Trash.
    Trash(TargetPath),
    /// Its part, when it has one, is deleted, which makes the removal final.
    Discard(Option<TargetPath>),
}

/// Each removed job with the work its data needs.
type Taken = Vec<(JobId, Work)>;

/// How a removed job's data was dealt with.
enum Dealt {
    /// Undo can bring the job back, with its file from the Trash if it went.
    Restorable(Option<Trashed>),
    /// Its part is gone, so the removal is final.
    Final,
}

impl Engine {
    /// Removes the jobs of `ids` as `removal` asks, holding them in removal
    /// `undo` from the commit on.
    pub(crate) async fn remove_batch(
        &self,
        ids: Vec<JobId>,
        removing: Removing,
    ) -> Result<BatchRemoved, AppError> {
        let jobs = &self.core.shared.jobs;
        jobs.mark_removing(&ids).await;
        let removed = self.remove_marked(&ids, removing).await;
        jobs.unmark_removing(&ids);
        removed
    }

    async fn remove_marked(&self, ids: &[JobId], removing: Removing) -> Result<BatchRemoved, AppError> {
        let mut skips = HashMap::new();
        let candidates = self.removable(ids, removing.removal, &mut skips).await?;
        for id in &candidates {
            self.core.halt(*id, Stop::Pause).await;
        }
        let taken = match self.commit_removals(&candidates, removing, &mut skips).await {
            Ok(taken) => taken,
            Err(error) => {
                self.requeue_stopped(&candidates).await;
                return Err(error);
            }
        };
        let mut removed = self.deal_with_data(&taken, removing.undo).await;
        removed.jobs.done = taken.into_iter().map(|(id, _)| id).collect();
        let left: Vec<JobId> = candidates
            .iter()
            .filter(|id| skips.contains_key(id))
            .copied()
            .collect();
        if !left.is_empty() {
            // Stopped, then found changed at the commit: they stay, so they run again.
            self.requeue_stopped(&left).await;
        }
        let in_order = ids
            .iter()
            .filter_map(|id| skips.get(id).map(|reason| (*id, *reason)));
        removed.jobs.skipped = in_order.map(|(job, reason)| Skipped { job, reason }).collect();
        Ok(removed)
    }

    /// The jobs of `ids` still there and in the group the client confirmed;
    /// the others are skipped and free to start again.
    async fn removable(
        &self,
        ids: &[JobId],
        removal: Removal,
        skips: &mut HashMap<JobId, Skip>,
    ) -> Result<Vec<JobId>, AppError> {
        let jobs = &self.core.shared.jobs;
        let found = jobs.state.jobs_by_ids(ids).await?;
        let kept = removal.judged(ids, found, skips);
        let left: Vec<JobId> = ids.iter().filter(|id| skips.contains_key(id)).copied().collect();
        jobs.unmark_removing(&left);
        Ok(kept.iter().map(|job| job.id).collect())
    }

    /// Takes the jobs still removable off the list in one transaction under
    /// the jobs lock, their records held in `undo` first so that no other
    /// job takes their names; returns each with the work its data needs.
    async fn commit_removals(
        &self,
        candidates: &[JobId],
        removing: Removing,
        skips: &mut HashMap<JobId, Skip>,
    ) -> Result<Taken, AppError> {
        let (shared, undo) = (&self.core.shared, removing.undo);
        let held = shared.jobs.hold().await;
        let found = shared.jobs.state.jobs_by_ids(candidates).await?;
        let kept = removing.removal.judged(candidates, found, skips);
        let ids: Vec<JobId> = kept.iter().map(|job| job.id).collect();
        let belongings = shared.jobs.state.belongings(&ids).await?;
        let frees_slot = kept.iter().any(|job| holds_slot(job.state));
        let (records, taken) = self.records(kept, belongings, removing.removal.data)?;
        shared.removals.add(undo, records);
        let deletes = ids.iter().map(|id| StateWrite::DeleteJob(*id)).collect();
        if let Err(error) = held.commit(deletes).await {
            shared.removals.settle(undo, &ids.iter().copied().collect(), |_| false);
            return Err(error);
        }
        drop(held);
        for id in &ids {
            shared.jobs.events.publish(DomainEvent::JobRemoved { job: *id });
        }
        if frees_slot {
            self.core.kick();
        }
        Ok(taken)
    }

    /// What Undo needs of each job, and the work its data needs.
    fn records(
        &self,
        kept: Vec<JobRecord>,
        belongings: Vec<JobBelongings>,
        data: Data,
    ) -> Result<(Vec<Removed>, Taken), AppError> {
        let shared = &self.core.shared;
        let mut records = Vec::with_capacity(kept.len());
        let mut taken = Vec::with_capacity(kept.len());
        for (job, belongings) in kept.into_iter().zip(belongings) {
            let is_complete = job.state == State::Complete;
            let target = if is_complete {
                shared.target(&job, &job.name)?
            } else {
                shared.target_of(&job, &belongings.resources)?
            };
            let work = match (is_complete, data) {
                (true, Data::Delete) if !job.is_file_replaced => Work::Trash(target.clone()),
                (false, Data::KeepFinished | Data::Delete) => Work::Discard(self.part_of(&job, &belongings)?),
                _ => Work::Nothing,
            };
            taken.push((job.id, work));
            records.push(Removed::of(job, belongings, target));
        }
        Ok((records, taken))
    }

    /// Where the job's part is, when it has a resource to have one for.
    fn part_of(&self, job: &JobRecord, belongings: &JobBelongings) -> Result<Option<TargetPath>, AppError> {
        let resource = belongings.resources.first();
        resource
            .map(|resource| self.core.shared.target(job, &resource.name))
            .transpose()
    }

    /// Moves files to the Trash and deletes parts for the jobs a batch
    /// removed, and keeps in `undo` those that can come back.
    async fn deal_with_data(&self, taken: &[(JobId, Work)], undo: RemovalId) -> BatchRemoved {
        let mut removed = BatchRemoved::default();
        let mut dealt = HashMap::with_capacity(taken.len());
        for (id, work) in taken {
            match self.deal_with(work).await {
                Ok(one) => {
                    removed.trashed += usize::from(matches!(one, Dealt::Restorable(Some(_))));
                    dealt.insert(*id, one);
                }
                Err(kind) => removed.data_kept.push((*id, kind)),
            }
        }
        let removals = &self.core.shared.removals;
        let ids = taken.iter().map(|(id, _)| *id).collect();
        removals.settle(undo, &ids, |removed| match dealt.remove(&removed.job.id) {
            Some(Dealt::Final) => false,
            Some(Dealt::Restorable(trashed)) => {
                removed.trashed = trashed;
                true
            }
            None => true,
        });
        removed
    }

    async fn deal_with(&self, work: &Work) -> Result<Dealt, StorageErrorKind> {
        let storage = &self.core.shared.storage;
        match work {
            Work::Nothing => Ok(Dealt::Restorable(None)),
            Work::Trash(file) => match storage.trash(file).await {
                Ok(trashed) => Ok(Dealt::Restorable(Some(trashed))),
                // A file someone already moved or deleted needs nothing more.
                Err(error) if error.kind == StorageErrorKind::NotFound => Ok(Dealt::Restorable(None)),
                Err(error) => Err(error.kind),
            },
            Work::Discard(None) => Ok(Dealt::Final),
            Work::Discard(Some(target)) => {
                let part = storage.prepare(target, None, Preallocate::Auto).await;
                let discarded = match part {
                    Ok(part) => storage.discard(part).await,
                    Err(error) => Err(error),
                };
                discarded.map(|()| Dealt::Final).map_err(|error| error.kind)
            }
        }
    }

    /// Queues again the jobs the removal stopped and left on the list, so
    /// none waits for a transfer that no longer runs.
    async fn requeue_stopped(&self, ids: &[JobId]) {
        let jobs = &self.core.shared.jobs;
        let held = jobs.hold().await;
        // A store that refused the removal may refuse this too; the next
        // start queues such jobs again.
        if let Ok(found) = jobs.state.jobs_by_ids(ids).await {
            let stopped = found.into_iter().filter(|job| holds_slot(job.state));
            let queued = stopped.map(|job| StateWrite::put_job(requeued(job)));
            drop(held.commit(queued.collect()).await);
        }
        drop(held);
        self.core.kick();
    }
}

impl Removal {
    /// The jobs of `found` still in the group the client confirmed, in the
    /// order of `ids`; the others go into `skips`.
    fn judged(
        &self,
        ids: &[JobId],
        found: Vec<JobRecord>,
        skips: &mut HashMap<JobId, Skip>,
    ) -> Vec<JobRecord> {
        let mut found: HashMap<JobId, JobRecord> = found.into_iter().map(|job| (job.id, job)).collect();
        let mut kept = Vec::with_capacity(found.len());
        for id in ids {
            let reason = match found.remove(id) {
                None => Skip::Gone,
                Some(job) if !self.is_expected(&job) => Skip::StateChanged,
                Some(job) => {
                    kept.push(job);
                    continue;
                }
            };
            skips.insert(*id, reason);
        }
        kept
    }
}

fn requeued(job: JobRecord) -> JobRecord {
    JobRecord {
        state: State::Queued,
        started_at: None,
        retry_at: None,
        ..job
    }
}
