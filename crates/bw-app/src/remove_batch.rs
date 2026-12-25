//! One batch of `job.remove` (ARCHITECTURE §9.2), in this order: the
//! jobs are marked so that none starts or places its file, taken off the
//! list in one transaction, then stopped; only then are their files moved
//! to the Trash or their parts deleted. So nothing happens to a job that
//! stays, and each phase that waits ends at a stop's bound.

use std::collections::HashMap;

use bw_core::ids::{JobId, RemovalId};
use bw_core::job::State;
use bw_core::path::TargetPath;
use bw_core::ports::{DomainEvent, JobBelongings, JobRecord, StateWrite, StorageErrorKind};

use crate::bulk::{Bulk, Refused, Skip, Skipped};
use crate::remove::{Data, Removal};
use crate::remove_data::Work;
use crate::remove_torrent::TorrentWork;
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

/// Each removed job with the work its data needs.
type Taken = Vec<(JobId, Work)>;

impl Engine {
    /// Removes the jobs of `ids` as `removal` asks, holding them in removal
    /// `undo` from the commit on.
    pub(crate) async fn remove_batch(
        &self,
        ids: Vec<JobId>,
        removing: Removing,
    ) -> Result<BatchRemoved, AppError> {
        let owned = self.core.shared.jobs.mark_removing(&ids).await;
        // Only the marks it still holds are the batch's to take away: a job
        // it gave back may be another batch's by now.
        let mut held = owned.clone();
        let removed = self.remove_marked(&owned, removing, &mut held).await;
        self.unmark(&held).await;
        // Whatever happened, a job passed over while marked may start now.
        self.core.kick();
        let mut removed = removed?;
        // Another batch is removing the rest; it alone decides them.
        let others = ids.iter().filter(|id| !owned.contains(id));
        let others = others.map(|job| Skipped {
            job: *job,
            reason: Skip::StateChanged,
        });
        removed.jobs.skipped.extend(others);
        Ok(removed)
    }

    async fn remove_marked(
        &self,
        ids: &[JobId],
        removing: Removing,
        held: &mut Vec<JobId>,
    ) -> Result<BatchRemoved, AppError> {
        let mut skips = HashMap::new();
        let settled = self.settled(ids, &mut skips).await;
        self.let_go(held, &skips).await;
        let candidates = self.removable(&settled, removing.removal, &mut skips).await?;
        self.let_go(held, &skips).await;
        let taken = self.commit_removals(&candidates, removing, &mut skips).await?;
        // Only a job off the list is stopped, so one that stays runs on as it was.
        for (id, _) in &taken {
            self.halt_until_stop(*id).await;
        }
        let mut removed = self.deal_with_data(&taken, removing.undo).await;
        removed.jobs.done = taken.into_iter().map(|(id, _)| id).collect();
        let in_order = ids
            .iter()
            .filter_map(|id| skips.get(id).map(|reason| (*id, *reason)));
        removed.jobs.skipped = in_order.map(|(job, reason)| Skipped { job, reason }).collect();
        Ok(removed)
    }

    /// The jobs of `ids` placing no file. One that began placing before the
    /// mark is waited for, so that it is judged complete, until a stop's
    /// bound: one still placing then is skipped, for the stop to wait for.
    async fn settled(&self, ids: &[JobId], skips: &mut HashMap<JobId, Skip>) -> Vec<JobId> {
        let jobs = &self.core.shared.jobs;
        let placing = match self.until_stop(jobs.until_placed(ids)).await {
            Some(()) => Vec::new(),
            None => jobs.placing_of(ids),
        };
        for id in &placing {
            skips.insert(*id, Skip::Failed(Refused::Engine));
        }
        ids.iter().filter(|id| !placing.contains(id)).copied().collect()
    }

    /// Takes the jobs of `held` that `skips` gives back off it, and lets
    /// them start again.
    async fn let_go(&self, held: &mut Vec<JobId>, skips: &HashMap<JobId, Skip>) {
        let (skipped, kept): (Vec<JobId>, Vec<JobId>) = held.iter().partition(|id| skips.contains_key(id));
        *held = kept;
        self.unmark(&skipped).await;
    }

    /// Lets the jobs of `ids` start again, and pauses those `engine.pauseAll`
    /// passed over while they were marked.
    async fn unmark(&self, ids: &[JobId]) {
        let passed_over = self.core.shared.jobs.unmark_removing(ids);
        if !passed_over.is_empty() {
            // A job removed meanwhile is the pause's to skip.
            drop(self.pause_passed_over(&passed_over).await);
        }
    }

    /// The jobs of `ids` still there and in the group the client confirmed;
    /// the others are skipped.
    async fn removable(
        &self,
        ids: &[JobId],
        removal: Removal,
        skips: &mut HashMap<JobId, Skip>,
    ) -> Result<Vec<JobId>, AppError> {
        let jobs = &self.core.shared.jobs;
        let found = jobs.state.jobs_by_ids(ids).await?;
        let kept = removal.judged(ids, found, skips);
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
        let (records, taken) = self.records(kept, belongings, removing.removal.data)?;
        shared.removals.add(undo, records);
        // Work the store would not clear goes only with jobs leaving the
        // list, so a batch that takes none never fails on it.
        let uncleared = match ids.is_empty() {
            true => Vec::new(),
            false => shared.removals.take_uncleared(),
        };
        if let Err(error) = held.commit(owing(&ids, &taken, &uncleared)).await {
            shared.removals.clear_later(uncleared);
            shared
                .removals
                .settle(undo, &ids.iter().copied().collect(), |_| false);
            return Err(error);
        }
        drop(held);
        for id in &ids {
            shared.jobs.events.publish(DomainEvent::JobRemoved { job: *id });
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
            let work = self.work_of(&job, &belongings, data)?;
            taken.push((job.id, work));
            records.push(Removed::of(job, belongings, target));
        }
        Ok((records, taken))
    }

    /// What the job's data needs: a torrent's is its own (ARCHITECTURE §6.3).
    fn work_of(&self, job: &JobRecord, belongings: &JobBelongings, data: Data) -> Result<Work, AppError> {
        if let Some(torrent) = &belongings.torrent {
            let placed = crate::torrent::data_of(&self.core.shared, job, torrent)?;
            return Ok(Work::Torrent(TorrentWork::of(job, placed, data)));
        }
        let is_complete = job.state == State::Complete;
        let work = match (is_complete, data) {
            (true, Data::Delete) if !job.is_file_replaced => {
                Work::Trash(self.core.shared.target(job, &job.name)?)
            }
            (false, Data::KeepFinished | Data::Delete) => Work::Discard(self.part_of(job, belongings)?),
            _ => Work::Nothing,
        };
        Ok(work)
    }

    /// Where the job's part is, when it has a resource to have one for.
    fn part_of(&self, job: &JobRecord, belongings: &JobBelongings) -> Result<Option<TargetPath>, AppError> {
        let resource = belongings.resources.first();
        resource
            .map(|resource| self.core.shared.target(job, &resource.name))
            .transpose()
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

/// The writes that take `ids` off the list. The file work each job is owed
/// is stored with its deletion, so a start finishes what a crash or a stop
/// leaves undone, and work done that the store would not clear is cleared
/// first, so no start redoes it on a name a job removed since has.
fn owing(ids: &[JobId], taken: &Taken, uncleared: &[JobId]) -> Vec<StateWrite> {
    let cleared = uncleared.iter().map(|id| StateWrite::DeleteRemovalWork(*id));
    let deletes = ids.iter().map(|id| StateWrite::DeleteJob(*id));
    let owed = taken.iter().filter_map(|(id, work)| work.owed(*id));
    cleared
        .chain(deletes)
        .chain(owed.map(StateWrite::PutRemovalWork))
        .collect()
}
