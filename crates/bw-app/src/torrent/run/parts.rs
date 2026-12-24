//! Where a torrent job's bytes go: one part per selected file at the path
//! it was placed at below the job's folder, and the part store for the
//! bytes of skipped files that share a piece with a selected one
//! (ARCHITECTURE §6.3, "Part store").

use std::path::Path;

use bw_core::path::{PartHandle, TargetPath};
use bw_core::ports::{
    Beneath, JobRecord, Preallocate, StateError, StateErrorKind, StorageError, StoragePort,
};
use bw_core::torrent::{FilePriority, Metainfo, PartStoreLayout, TorrentRecord};

use crate::AppError;
use crate::claims::{part_store_of, placed_at};
use crate::engine::Shared;

/// Where each file of `torrent` goes below the job's folder, its first
/// component the job's name, so a name the add numbered moves every file
/// with it; empty for a file that is never written.
pub(crate) fn placements(torrent: &Metainfo, root: &str) -> Vec<String> {
    let place = |index: usize| {
        let path = torrent.path(index);
        let Some((_, below)) = path.split_first() else {
            return String::new();
        };
        let rooted: Vec<&str> = std::iter::once(root).chain(below.iter().copied()).collect();
        rooted.join("/")
    };
    (0..torrent.files().len()).map(place).collect()
}

/// Where file `index` was placed below `folder`; a selected file with no
/// place is a damaged record, never a default path.
pub(crate) fn placed_target(folder: &Path, placed: &[String], index: usize) -> Result<TargetPath, AppError> {
    placed_at(folder, &placed_beneath(folder, placed, index)?.placed)
}

/// [`placed_target`] as the place beneath `folder` its part opens at.
fn placed_beneath(folder: &Path, placed: &[String], index: usize) -> Result<Beneath, AppError> {
    match placed.get(index).filter(|path| !path.is_empty()) {
        Some(path) => Ok(Beneath::new(folder, path.as_str())),
        None => Err(AppError::State(StateError::new(
            StateErrorKind::Corrupt,
            format!("the torrent's file {index} has no place"),
        ))),
    }
}

/// The part store's target: beside the job's files, named after the job.
pub(crate) fn store_target(folder: &Path, job: &JobRecord) -> Result<TargetPath, AppError> {
    part_store_of(&placed_at(folder, &job.name)?)
}

/// [`store_target`] as the place beneath `folder` its part opens at.
pub(crate) fn store_beneath(folder: &Path, job: &JobRecord) -> Result<Beneath, AppError> {
    let store = store_target(folder, job)?;
    let name = store.as_path().file_name().unwrap_or_default();
    Ok(Beneath::new(folder, name.to_string_lossy().into_owned()))
}

/// The parts a session joins with.
#[derive(Debug, Default)]
pub(crate) struct Parts {
    pub files: Vec<Option<PartHandle>>,
    pub store: Option<PartHandle>,
}

impl Parts {
    pub fn all(&self) -> impl Iterator<Item = PartHandle> + '_ {
        self.files.iter().flatten().chain(&self.store).copied()
    }

    /// Flushes every part, so the pieces written so far survive a crash.
    pub async fn flush(&self, storage: &dyn StoragePort) -> Result<(), StorageError> {
        for part in self.all() {
            storage.flush(&part).await?;
        }
        Ok(())
    }

    /// Closes every part, keeping its bytes for the next attempt.
    pub async fn close(&mut self, storage: &dyn StoragePort) -> Result<(), StorageError> {
        let parts: Vec<PartHandle> = self.take();
        let mut outcome = Ok(());
        for part in parts {
            let closed = storage.close(part).await;
            outcome = outcome.and(closed);
        }
        outcome
    }

    fn take(&mut self) -> Vec<PartHandle> {
        let parts = self.all().collect();
        *self = Self::default();
        parts
    }
}

/// What `prepare` opens parts for.
pub(crate) struct Opening<'a> {
    pub torrent: &'a Metainfo,
    pub placed: &'a [String],
    pub priorities: &'a [FilePriority],
    pub folder: &'a Path,
    pub store: Beneath,
}

/// Opens a part for each selected file and, when a skipped file shares a
/// piece with one, the part store, each beneath the job's folder. A part
/// already there keeps its bytes.
pub(crate) async fn prepare(
    storage: &dyn StoragePort,
    opening: Opening<'_>,
    preallocate: Preallocate,
) -> Result<Parts, (Parts, PrepareError)> {
    let mut parts = Parts::default();
    for (index, file) in opening.torrent.files().iter().enumerate() {
        let is_selected = opening
            .priorities
            .get(index)
            .is_some_and(|priority| priority.is_selected());
        if !(is_selected && file.is_written()) {
            parts.files.push(None);
            continue;
        }
        let opened = match placed_beneath(opening.folder, opening.placed, index) {
            Ok(place) => {
                storage
                    .prepare_beneath(&place, Some(file.size), preallocate)
                    .await
            }
            Err(error) => return Err((parts, PrepareError::Target(error))),
        };
        match opened {
            Ok(part) => parts.files.push(Some(part)),
            Err(error) => return Err((parts, PrepareError::Storage(error))),
        }
    }
    if needs_store(opening.torrent, &parts) {
        match storage
            .prepare_beneath(&opening.store, None, Preallocate::None)
            .await
        {
            Ok(store) => parts.store = Some(store),
            Err(error) => return Err((parts, PrepareError::Storage(error))),
        }
    }
    Ok(parts)
}

/// Why parts could not be opened.
pub(crate) enum PrepareError {
    Target(AppError),
    Storage(StorageError),
}

/// Whether some written file without a part shares a piece with a file
/// that has one, so its bytes there need the part store.
fn needs_store(torrent: &Metainfo, parts: &Parts) -> bool {
    let layout = PartStoreLayout::of(torrent);
    let files = torrent.files();
    let is_left_out = |index: usize| {
        let has_part = parts.files.get(index).is_some_and(Option::is_some);
        files[index].is_written() && !has_part
    };
    let has_left_out = (0..files.len()).any(is_left_out);
    has_left_out && !layout.is_empty()
}

/// A part's place: its target, and the place beneath the job's folder
/// it opens at, so a link there never leads outside it.
pub(crate) type PartPlace = (TargetPath, Beneath);

/// Where a torrent job's data is.
pub(crate) struct TorrentData {
    /// Each selected file's place below the job's folder.
    pub files: Vec<PartPlace>,
    pub store: PartPlace,
}

/// Where the data of `job`, whose torrent is `torrent`, is.
pub(crate) fn data_of(
    shared: &Shared,
    job: &JobRecord,
    torrent: &TorrentRecord,
) -> Result<TorrentData, AppError> {
    let folder = folder_of(shared, job);
    let store = store_beneath(&folder, job)?;
    Ok(TorrentData {
        files: selected_places(&folder, torrent)?,
        store: (store_target(&folder, job)?, store),
    })
}

fn folder_of(shared: &Shared, job: &JobRecord) -> std::path::PathBuf {
    job.directory
        .clone()
        .unwrap_or_else(|| shared.settings.get().default_dir.clone())
}

/// Where each selected file of the torrent was placed below `folder`.
fn selected_places(folder: &Path, torrent: &TorrentRecord) -> Result<Vec<PartPlace>, AppError> {
    let selected = torrent.placed.iter().zip(torrent.priorities.iter().copied());
    let mut files = Vec::new();
    for (placed, priority) in selected {
        if priority.is_selected() && !placed.is_empty() {
            files.push((placed_at(folder, placed)?, Beneath::new(folder, placed.as_str())));
        }
    }
    Ok(files)
}
