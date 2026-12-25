//! What a batch of `job.remove` does with the data of the jobs it took
//! off the list: files to the Trash, parts deleted (ARCHITECTURE §9.2).
//! Past a stop's bound no more of it begins: a job whose data needed
//! work is reported as kept and stays restorable; one whose move was
//! under way is in neither count, since the move may still finish, and
//! Undo no longer holds it. The work of both stays owed in the store, and
//! the next start finishes it.

use std::collections::{HashMap, HashSet};

use bw_core::ids::{JobId, RemovalId};
use bw_core::path::{PartHandle, TargetPath};
use bw_core::ports::{
    Beneath, FileWork, Preallocate, RemovalWork, StateWrite, StorageError, StorageErrorKind, StoragePort,
    Trashed,
};

use crate::Engine;
use crate::remove_batch::BatchRemoved;
use crate::remove_torrent::TorrentWork;

/// What a removed job's data needs once the job is off the list.
pub(crate) enum Work {
    Nothing,
    /// Its finished file goes to the Trash.
    Trash(TargetPath),
    /// Its part, when it has one, is deleted, which makes the removal final.
    Discard(Option<TargetPath>),
    /// A torrent's files and parts (ARCHITECTURE §6.3).
    Torrent(TorrentWork),
}

impl Work {
    /// Whether the data needs a call to the disk.
    fn is_on_disk(&self) -> bool {
        match self {
            Self::Trash(_) | Self::Discard(Some(_)) => true,
            Self::Torrent(work) => !work.entries.is_empty(),
            Self::Nothing | Self::Discard(None) => false,
        }
    }

    /// The row that keeps this work owed in the store until it is done.
    pub(crate) fn owed(&self, job: JobId) -> Option<RemovalWork> {
        let work = match self {
            Self::Trash(file) => FileWork::Trash(file.as_path().to_path_buf()),
            Self::Discard(Some(target)) => FileWork::Discard(target.as_path().to_path_buf()),
            Self::Torrent(work) if self.is_on_disk() => work.owed(),
            Self::Nothing | Self::Discard(None) | Self::Torrent(_) => return None,
        };
        Some(RemovalWork { job, work })
    }
}

/// Why a removed job's data stayed where it was.
enum Stayed {
    /// The disk refused.
    Refused(StorageErrorKind),
    /// A stop's bound passed before the work began.
    Unbegun,
}

/// How a removed job's data was dealt with.
pub(crate) enum Dealt {
    /// Undo can bring the job back, with its file from the Trash if it went.
    Restorable(Option<Trashed>),
    /// Undo can bring the torrent back, with the files that went to the Trash.
    RestorableFiles(Vec<(TargetPath, Trashed)>),
    /// Dealt with as the first says, but for entries the disk refused, which
    /// stay where they are, the first refusal's kind.
    Kept(Box<Dealt>, StorageErrorKind),
    /// Its part is gone, so the removal is final.
    Final,
    /// A stop's bound passed while its data moved: where it is is unknown.
    Unknown,
    /// Dealt with as it says, but the store missed how far a file got, so
    /// the work stays owed and the next start finds it done (A-113).
    Unrecorded(Box<Dealt>),
}

impl Dealt {
    /// This, with the first refusal's kind when entries stayed.
    pub(crate) fn kept_for(self, kept: Option<StorageErrorKind>) -> Self {
        match kept {
            Some(kind) => Self::Kept(Box::new(self), kind),
            None => self,
        }
    }
}

impl Engine {
    /// Moves files to the Trash and deletes parts for the jobs a batch
    /// removed, and keeps in `undo` those that can come back.
    pub(crate) async fn deal_with_data(&self, taken: &[(JobId, Work)], undo: RemovalId) -> BatchRemoved {
        let mut removed = BatchRemoved::default();
        let mut dealt = HashMap::with_capacity(taken.len());
        let mut owed = Vec::new();
        for (id, work) in taken {
            let outcome = match self.deal_with_until_stop(*id, work).await {
                Ok(Dealt::Unrecorded(one)) => {
                    owed.push(*id);
                    Ok(*one)
                }
                outcome => outcome,
            };
            match outcome {
                Ok(Dealt::Kept(one, kind)) => {
                    removed.data_kept.push((*id, kind));
                    removed.trashed += usize::from(one.has_trashed());
                    dealt.insert(*id, *one);
                }
                Ok(one) => {
                    removed.trashed += usize::from(one.has_trashed());
                    owed.extend(matches!(one, Dealt::Unknown).then_some(*id));
                    dealt.insert(*id, one);
                }
                Err(Stayed::Refused(kind)) => removed.data_kept.push((*id, kind)),
                Err(Stayed::Unbegun) => {
                    removed.data_kept.push((*id, StorageErrorKind::Other));
                    owed.push(*id);
                }
            }
        }
        self.clear_owed(taken, &owed).await;
        let ids = taken.iter().map(|(id, _)| *id).collect();
        self.settle_undo(undo, &ids, dealt);
        removed
    }

    /// Keeps in `undo` the jobs whose files can come back, as `dealt` says.
    fn settle_undo(&self, undo: RemovalId, ids: &HashSet<JobId>, mut dealt: HashMap<JobId, Dealt>) {
        let removals = &self.core.shared.removals;
        removals.settle(undo, ids, |removed| match dealt.remove(&removed.job.id) {
            Some(Dealt::Final | Dealt::Unknown | Dealt::Kept(..) | Dealt::Unrecorded(_)) => false,
            Some(Dealt::Restorable(trashed)) => {
                removed.trashed = trashed;
                true
            }
            Some(Dealt::RestorableFiles(files)) => {
                removed.files = files;
                true
            }
            None => true,
        });
    }

    /// [`Engine::deal_with`] within a stop's bound: work on disk not begun
    /// by then leaves the data where it is, and the job is reported as kept.
    async fn deal_with_until_stop(&self, id: JobId, work: &Work) -> Result<Dealt, Stayed> {
        if !work.is_on_disk() {
            return self.deal_with(id, work).await.map_err(Stayed::Refused);
        }
        if self.is_past_stop_bound() {
            return Err(Stayed::Unbegun);
        }
        let dealt = self.until_stop(self.deal_with(id, work)).await;
        dealt.unwrap_or(Ok(Dealt::Unknown)).map_err(Stayed::Refused)
    }

    /// Takes off the store the owed work of the jobs of `taken` that need
    /// no more: all but `owed`. Rows the store will not clear now, the next
    /// removal's commit clears, or the next start works through again,
    /// where work already done finds nothing to do.
    async fn clear_owed(&self, taken: &[(JobId, Work)], owed: &[JobId]) {
        let is_done = |(id, work): &&(JobId, Work)| work.is_on_disk() && !owed.contains(id);
        let done: Vec<JobId> = taken.iter().filter(is_done).map(|(id, _)| *id).collect();
        if done.is_empty() {
            return;
        }
        let writes = done.iter().map(|id| StateWrite::DeleteRemovalWork(*id)).collect();
        if self.core.shared.jobs.commit(writes).await.is_err() {
            self.core.shared.removals.clear_later(done);
        }
    }

    async fn deal_with(&self, id: JobId, work: &Work) -> Result<Dealt, StorageErrorKind> {
        let storage = &*self.core.shared.storage;
        match work {
            Work::Nothing => Ok(Dealt::Restorable(None)),
            Work::Trash(file) => trash_file(storage, file).await.map(Dealt::Restorable),
            Work::Discard(None) => Ok(Dealt::Final),
            Work::Discard(Some(target)) => discard_part(storage, target).await.map(|()| Dealt::Final),
            Work::Torrent(work) => Ok(self.deal_with_torrent(id, work).await),
        }
    }
}

impl Dealt {
    fn has_trashed(&self) -> bool {
        match self {
            Self::Restorable(trashed) => trashed.is_some(),
            Self::RestorableFiles(files) => !files.is_empty(),
            Self::Kept(dealt, _) | Self::Unrecorded(dealt) => dealt.has_trashed(),
            Self::Final | Self::Unknown => false,
        }
    }
}

/// Moves `file` to the Trash; one someone already moved or deleted needs
/// nothing more.
pub(crate) async fn trash_file(
    storage: &dyn StoragePort,
    file: &TargetPath,
) -> Result<Option<Trashed>, StorageErrorKind> {
    match storage.trash(file).await {
        Ok(trashed) => Ok(Some(trashed)),
        Err(error) if error.kind == StorageErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.kind),
    }
}

/// [`discard_part`] for a part opened beneath its folder.
pub(crate) async fn discard_beneath(
    storage: &dyn StoragePort,
    place: &Beneath,
) -> Result<(), StorageErrorKind> {
    let part = storage.prepare_beneath(place, None, Preallocate::None).await;
    discard_opened(storage, part).await
}

/// Deletes the part of the file at `target`; a part already gone leaves
/// nothing to do.
pub(crate) async fn discard_part(
    storage: &dyn StoragePort,
    target: &TargetPath,
) -> Result<(), StorageErrorKind> {
    let part = storage.prepare(target, None, Preallocate::Auto).await;
    discard_opened(storage, part).await
}

/// Deletes `part` once it opened; one already gone needs nothing more.
async fn discard_opened(
    storage: &dyn StoragePort,
    part: Result<PartHandle, StorageError>,
) -> Result<(), StorageErrorKind> {
    let discarded = match part {
        Ok(part) => storage.discard(part).await,
        Err(error) => Err(error),
    };
    match discarded {
        Err(error) if error.kind != StorageErrorKind::NotFound => Err(error.kind),
        _ => Ok(()),
    }
}
