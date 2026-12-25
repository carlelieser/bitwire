//! What removing a torrent job does with its data (ARCHITECTURE §6.3,
//! §9.2): each finished file and part is dealt with on its own, so an
//! entry that is not the job's stays and the rest still goes (A-70), and
//! each is journaled in the store as it goes, so a start finishes what a
//! crash cut short (A-113).

pub(crate) mod journal;

use std::path::PathBuf;

use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::path::TargetPath;
use bw_core::ports::{
    Beneath, FileAction, FileWork, JobRecord, StateWrite, StorageErrorKind, StoragePort, Trashed,
};

use crate::Engine;
use crate::jobs::Jobs;
use crate::remove::Data;
use crate::remove_data::{Dealt, discard_beneath, trash_file};
use crate::torrent::{PartPlace, TorrentData};
use journal::{Entry, remove_folders, state_of, work_on};

/// What a torrent job's removal does on disk: finished files go to the
/// Trash, then the parts that are there are deleted. Each entry is dealt
/// with on its own: one that is not the job's, as a link at its name is,
/// stays as it is and is reported kept, and the rest still goes (A-70).
pub(crate) struct TorrentWork {
    /// The job's folder, which every entry is beneath.
    pub folder: PathBuf,
    /// Finished files to the Trash first, then parts deleted, each opened
    /// beneath the job's folder, so a link at its name is never taken.
    pub entries: Vec<Entry>,
    /// Whether deleting the parts makes the removal final, as it does for
    /// a torrent that had not finished.
    pub is_final: bool,
    /// Whether every file the torrent placed goes, so its folders go too.
    pub is_emptied: bool,
}

impl TorrentWork {
    /// What removing `job` does with its torrent's data (ARCHITECTURE
    /// §9.2): a finished one's part store goes with it, and its selected
    /// files go to the Trash when asked and no other job took them; an
    /// unfinished one's parts are deleted unless they are kept.
    pub fn of(job: &JobRecord, placed: TorrentData, data: Data) -> Self {
        let folder = placed.folder;
        if job.state == State::Complete {
            let is_trashed = data == Data::Delete && !job.is_file_replaced;
            let trash = if is_trashed { placed.files } else { Vec::new() };
            let discard = placed.skipped.into_iter().chain(placed.store);
            let mut entries = entries_of(FileAction::Trash, trash.into_iter());
            entries.extend(entries_of(FileAction::Delete, discard));
            return Self {
                folder,
                entries,
                is_final: false,
                is_emptied: is_trashed,
            };
        }
        let entries = match data {
            Data::Keep => Vec::new(),
            Data::KeepFinished | Data::Delete => {
                let parts = placed.files.into_iter().chain(placed.skipped);
                entries_of(FileAction::Delete, parts.chain(placed.store))
            }
        };
        let is_on_disk = !entries.is_empty();
        Self {
            folder,
            entries,
            is_final: is_on_disk,
            is_emptied: is_on_disk,
        }
    }

    /// The work the store keeps owed until it is done: every file pending.
    pub fn owed(&self) -> FileWork {
        FileWork::Torrent {
            folder: self.folder.clone(),
            files: self.entries.iter().map(Entry::row).collect(),
        }
    }
}

fn entries_of(action: FileAction, places: impl Iterator<Item = PartPlace>) -> Vec<Entry> {
    let entry = |(target, place)| Entry {
        action,
        target,
        place,
    };
    places.map(entry).collect()
}

impl Engine {
    /// Moves a torrent's finished files to the Trash, then deletes the parts
    /// it left, making none where there is none, recording each in the
    /// store as it returns; then its folders, once empty. An entry the disk
    /// refuses stays, and the others still go.
    pub(crate) async fn deal_with_torrent(&self, job: JobId, work: &TorrentWork) -> Dealt {
        let storage = &*self.core.shared.storage;
        let jobs = &self.core.shared.jobs;
        let mut kept = None;
        let mut is_recorded = true;
        let mut trashed = Vec::with_capacity(work.entries.len());
        for (ordinal, entry) in (0_u32..).zip(&work.entries) {
            match work_on(storage, entry).await {
                Ok(went) => {
                    let state = state_of(went.as_ref());
                    is_recorded &= record(jobs, StateWrite::SetRemovalFile { job, ordinal, state }).await;
                    trashed.extend(went.map(|went| (entry.target.clone(), went)));
                }
                Err(kind) => {
                    kept.get_or_insert(kind);
                }
            }
        }
        if work.is_emptied {
            let paths = work.entries.iter().map(|entry| entry.target.as_path());
            let refused = remove_folders(storage, &work.folder, paths).await;
            kept = kept.or(refused);
        }
        let dealt = match work.is_final {
            true => Dealt::Final,
            false => Dealt::RestorableFiles(trashed),
        };
        let dealt = dealt.kept_for(kept);
        match is_recorded {
            true => dealt,
            false => Dealt::Unrecorded(Box::new(dealt)),
        }
    }
}

/// Records in the store, in a transaction of its own, how far a file of a
/// job's owed work got, as `write` sets it; whether the store took it.
pub(crate) async fn record(jobs: &Jobs, write: StateWrite) -> bool {
    jobs.commit(vec![write]).await.is_ok()
}

/// Moves the finished `file` to the Trash once it opens beneath the job's
/// folder as `place`, so a link or anything else at its name that is not
/// a file stays; one already gone needs nothing more.
pub(crate) async fn trash_own(
    storage: &dyn StoragePort,
    file: &TargetPath,
    place: &Beneath,
) -> Result<Option<Trashed>, StorageErrorKind> {
    if !storage.exists(file).await.map_err(|error| error.kind)? {
        return Ok(None);
    }
    match storage.open_finished(&place.folder, &place.placed).await {
        Ok(opened) => drop(storage.close(opened.handle).await),
        // The name is there, so a refusal is of what it is, never that it
        // is gone.
        Err(error) if error.kind == StorageErrorKind::NotFound => {
            return Err(StorageErrorKind::PermissionDenied);
        }
        Err(error) => return Err(error.kind),
    }
    trash_file(storage, file).await
}

/// Deletes the part at `target` when one is there, opened beneath the
/// job's folder as `place`, so a link at its name stays.
pub(crate) async fn discard_own(
    storage: &dyn StoragePort,
    target: &TargetPath,
    place: &Beneath,
) -> Result<(), StorageErrorKind> {
    match storage.part_size(target).await.map_err(|error| error.kind)? {
        Some(_) => discard_beneath(storage, place).await,
        None => Ok(()),
    }
}
