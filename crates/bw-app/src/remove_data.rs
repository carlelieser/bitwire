//! What a batch of `job.remove` does with the data of the jobs it took
//! off the list: files to the Trash, parts deleted (ARCHITECTURE §9.2).
//! Past a stop's bound no more of it begins: a job whose data needed
//! work is reported as kept and stays restorable; one whose move was
//! under way is in neither count, since the move may still finish, and
//! Undo no longer holds it.

use std::collections::HashMap;

use bw_core::ids::{JobId, RemovalId};
use bw_core::path::TargetPath;
use bw_core::ports::{Preallocate, StorageErrorKind, Trashed};

use crate::Engine;
use crate::remove_batch::BatchRemoved;

/// What a removed job's data needs once the job is off the list.
pub(crate) enum Work {
    Nothing,
    /// Its finished file goes to the Trash.
    Trash(TargetPath),
    /// Its part, when it has one, is deleted, which makes the removal final.
    Discard(Option<TargetPath>),
}

impl Work {
    /// Whether the data needs a call to the disk.
    fn is_on_disk(&self) -> bool {
        matches!(self, Self::Trash(_) | Self::Discard(Some(_)))
    }
}

/// How a removed job's data was dealt with.
enum Dealt {
    /// Undo can bring the job back, with its file from the Trash if it went.
    Restorable(Option<Trashed>),
    /// Its part is gone, so the removal is final.
    Final,
    /// A stop's bound passed while its data moved: where it is is unknown.
    Unknown,
}

impl Engine {
    /// Moves files to the Trash and deletes parts for the jobs a batch
    /// removed, and keeps in `undo` those that can come back.
    pub(crate) async fn deal_with_data(&self, taken: &[(JobId, Work)], undo: RemovalId) -> BatchRemoved {
        let mut removed = BatchRemoved::default();
        let mut dealt = HashMap::with_capacity(taken.len());
        for (id, work) in taken {
            match self.deal_with_until_stop(work).await {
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
            Some(Dealt::Final | Dealt::Unknown) => false,
            Some(Dealt::Restorable(trashed)) => {
                removed.trashed = trashed;
                true
            }
            None => true,
        });
        removed
    }

    /// [`Engine::deal_with`] within a stop's bound: work on disk not begun
    /// by then leaves the data where it is, and the job is reported as kept.
    async fn deal_with_until_stop(&self, work: &Work) -> Result<Dealt, StorageErrorKind> {
        if !work.is_on_disk() {
            return self.deal_with(work).await;
        }
        if self.is_past_stop_bound() {
            return Err(StorageErrorKind::Other);
        }
        self.until_stop(self.deal_with(work))
            .await
            .unwrap_or(Ok(Dealt::Unknown))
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
                match discarded {
                    // A part already gone leaves nothing to keep.
                    Err(error) if error.kind != StorageErrorKind::NotFound => Err(error.kind),
                    _ => Ok(Dealt::Final),
                }
            }
        }
    }
}
