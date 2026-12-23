//! What a batch of `job.remove` does with the data of the jobs it took
//! off the list: files to the Trash, parts deleted (ARCHITECTURE §9.2).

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

/// How a removed job's data was dealt with.
enum Dealt {
    /// Undo can bring the job back, with its file from the Trash if it went.
    Restorable(Option<Trashed>),
    /// Its part is gone, so the removal is final.
    Final,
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
            Some(Dealt::Final) => false,
            Some(Dealt::Restorable(trashed)) => {
                removed.trashed = trashed;
                true
            }
            None => true,
        });
        removed
    }

    /// [`Engine::deal_with`], unless a stop's bound passed first: past it
    /// the data stays where it is, and the job is reported as kept.
    async fn deal_with_until_stop(&self, work: &Work) -> Result<Dealt, StorageErrorKind> {
        tokio::select! {
            biased;
            () = self.until_stop_bound() => Err(StorageErrorKind::Other),
            dealt = self.deal_with(work) => dealt,
        }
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
