//! What removing a torrent job does with its data (ARCHITECTURE §6.3,
//! §9.2): each finished file and part is dealt with on its own, so an
//! entry that is not the job's stays and the rest still goes (A-70).

use bw_core::job::State;
use bw_core::path::TargetPath;
use bw_core::ports::{Beneath, JobRecord, StorageErrorKind, StoragePort, Trashed};

use crate::remove::Data;
use crate::remove_data::{Dealt, discard_beneath, trash_file};
use crate::torrent::{PartPlace, TorrentData};

/// What a torrent job's removal does on disk: finished files go to the
/// Trash, then the parts that are there are deleted. Each entry is dealt
/// with on its own: one that is not the job's, as a link at its name is,
/// stays as it is and is reported kept, and the rest still goes (A-70).
pub(crate) struct TorrentWork {
    /// Each finished file, opened beneath the job's folder first, so a
    /// link at its name is never taken for it.
    pub trash: Vec<PartPlace>,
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
                trash: if is_trashed { placed.files } else { Vec::new() },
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

/// Moves a torrent's finished files to the Trash, then deletes the parts
/// it left, making none where there is none; an entry the disk refuses
/// stays, and the others still go.
pub(crate) async fn deal_with_torrent(
    storage: &dyn StoragePort,
    work: &TorrentWork,
) -> Result<Dealt, StorageErrorKind> {
    let mut kept = None;
    let mut trashed = Vec::with_capacity(work.trash.len());
    for (file, place) in &work.trash {
        match trash_own(storage, file, place).await {
            Ok(Some(went)) => trashed.push((file.clone(), went)),
            Ok(None) => {}
            Err(kind) => {
                kept.get_or_insert(kind);
            }
        }
    }
    for (target, place) in &work.discard {
        if let Err(kind) = discard_own(storage, target, place).await {
            kept.get_or_insert(kind);
        }
    }
    let dealt = match work.is_final {
        true => Dealt::Final,
        false => Dealt::RestorableFiles(trashed),
    };
    Ok(match kept {
        Some(kind) => Dealt::Kept(Box::new(dealt), kind),
        None => dealt,
    })
}

/// Moves the finished `file` to the Trash once it opens beneath the job's
/// folder as `place`, so a link or anything else at its name that is not
/// a file stays; one already gone needs nothing more.
async fn trash_own(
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
async fn discard_own(
    storage: &dyn StoragePort,
    target: &TargetPath,
    place: &Beneath,
) -> Result<(), StorageErrorKind> {
    match storage.part_size(target).await.map_err(|error| error.kind)? {
        Some(_) => discard_beneath(storage, place).await,
        None => Ok(()),
    }
}
