//! What a batch of `job.remove` does with the data of the jobs it took
//! off the list: files to the Trash, parts deleted (ARCHITECTURE §9.2).
//! Past a stop's bound no more of it begins: a job whose data needed
//! work is reported as kept and stays restorable; one whose move was
//! under way is in neither count, since the move may still finish, and
//! Undo no longer holds it. The work of both stays owed in the store, and
//! the next start finishes it.

use std::collections::HashMap;

use bw_core::ids::{JobId, RemovalId};
use bw_core::job::State;
use bw_core::path::{PartHandle, TargetPath};
use bw_core::ports::{
    Beneath, FileWork, JobRecord, Preallocate, RemovalWork, StateWrite, StorageError, StorageErrorKind,
    StoragePort, Trashed,
};

use crate::Engine;
use crate::remove::Data;
use crate::remove_batch::BatchRemoved;
use crate::torrent::{PartPlace, TorrentData};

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

/// What a torrent job's removal does on disk: finished files go to the
/// Trash, then the parts that are there are deleted.
pub(crate) struct TorrentWork {
    pub trash: Vec<TargetPath>,
    /// Each part opens beneath the job's folder, never through a link
    /// that leads out of it.
    pub discard: Vec<PartPlace>,
    /// Whether deleting the parts makes the removal final, as it does for
    /// a torrent that had not finished.
    pub is_final: bool,
}

impl TorrentWork {
    /// What removing `job` does with its torrent's data (ARCHITECTURE
    /// §9.2): a finished one's part store goes with it, and its selected
    /// files go to the Trash when asked and no other job took them; an
    /// unfinished one's parts are deleted unless they are kept.
    pub fn of(job: &JobRecord, placed: TorrentData, data: Data) -> Self {
        if job.state == State::Complete {
            let is_trashed = data == Data::Delete && !job.is_file_replaced;
            return Self {
                trash: match is_trashed {
                    true => placed.files.into_iter().map(|(file, _)| file).collect(),
                    false => Vec::new(),
                },
                discard: placed.skipped.into_iter().chain(placed.store).collect(),
                is_final: false,
            };
        }
        let discard = match data {
            Data::Keep => Vec::new(),
            Data::KeepFinished | Data::Delete => {
                let parts = placed.files.into_iter().chain(placed.skipped);
                parts.chain(placed.store).collect()
            }
        };
        Self {
            trash: Vec::new(),
            is_final: !discard.is_empty(),
            discard,
        }
    }
}

impl Work {
    /// Whether the data needs a call to the disk.
    fn is_on_disk(&self) -> bool {
        match self {
            Self::Trash(_) | Self::Discard(Some(_)) => true,
            Self::Torrent(work) => !(work.trash.is_empty() && work.discard.is_empty()),
            Self::Nothing | Self::Discard(None) => false,
        }
    }

    /// The row that keeps this work owed in the store until it is done.
    pub(crate) fn owed(&self, job: JobId) -> Option<RemovalWork> {
        let work = match self {
            Self::Trash(file) => FileWork::Trash(file.as_path().to_path_buf()),
            Self::Discard(Some(target)) => FileWork::Discard(target.as_path().to_path_buf()),
            // A torrent's work is not kept owed yet: a crash part-way
            // leaves the rest of its files where they are.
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
enum Dealt {
    /// Undo can bring the job back, with its file from the Trash if it went.
    Restorable(Option<Trashed>),
    /// Undo can bring the torrent back, with the files that went to the Trash.
    RestorableFiles(Vec<(TargetPath, Trashed)>),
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
        let mut owed = Vec::new();
        for (id, work) in taken {
            match self.deal_with_until_stop(work).await {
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
        let removals = &self.core.shared.removals;
        let ids = taken.iter().map(|(id, _)| *id).collect();
        removals.settle(undo, &ids, |removed| match dealt.remove(&removed.job.id) {
            Some(Dealt::Final | Dealt::Unknown) => false,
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
        removed
    }

    /// [`Engine::deal_with`] within a stop's bound: work on disk not begun
    /// by then leaves the data where it is, and the job is reported as kept.
    async fn deal_with_until_stop(&self, work: &Work) -> Result<Dealt, Stayed> {
        if !work.is_on_disk() {
            return self.deal_with(work).await.map_err(Stayed::Refused);
        }
        if self.is_past_stop_bound() {
            return Err(Stayed::Unbegun);
        }
        let dealt = self.until_stop(self.deal_with(work)).await;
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

    async fn deal_with(&self, work: &Work) -> Result<Dealt, StorageErrorKind> {
        let storage = &*self.core.shared.storage;
        match work {
            Work::Nothing => Ok(Dealt::Restorable(None)),
            Work::Trash(file) => trash_file(storage, file).await.map(Dealt::Restorable),
            Work::Discard(None) => Ok(Dealt::Final),
            Work::Discard(Some(target)) => discard_part(storage, target).await.map(|()| Dealt::Final),
            Work::Torrent(work) => deal_with_torrent(storage, work).await,
        }
    }
}

impl Dealt {
    fn has_trashed(&self) -> bool {
        match self {
            Self::Restorable(trashed) => trashed.is_some(),
            Self::RestorableFiles(files) => !files.is_empty(),
            Self::Final | Self::Unknown => false,
        }
    }
}

/// Moves a torrent's finished files to the Trash, then deletes the parts
/// it left, making none where there is none.
async fn deal_with_torrent(storage: &dyn StoragePort, work: &TorrentWork) -> Result<Dealt, StorageErrorKind> {
    let mut trashed = Vec::with_capacity(work.trash.len());
    for file in &work.trash {
        if let Some(went) = trash_file(storage, file).await? {
            trashed.push((file.clone(), went));
        }
    }
    for (target, place) in &work.discard {
        let size = storage.part_size(target).await.map_err(|error| error.kind)?;
        if size.is_some() {
            discard_beneath(storage, place).await?;
        }
    }
    match work.is_final {
        true => Ok(Dealt::Final),
        false => Ok(Dealt::RestorableFiles(trashed)),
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
async fn discard_beneath(storage: &dyn StoragePort, place: &Beneath) -> Result<(), StorageErrorKind> {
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
