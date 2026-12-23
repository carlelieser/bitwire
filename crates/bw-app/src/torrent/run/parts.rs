//! Where a torrent job's bytes go: one part per selected file at the path
//! it was placed at below the job's folder, and the part store for the
//! bytes of skipped files that share a piece with a selected one
//! (ARCHITECTURE §6.3, "Part store").

use std::path::Path;

use bw_core::path::{PartHandle, TargetPath};
use bw_core::ports::{
    Beneath, JobRecord, Preallocate, StateError, StateErrorKind, StorageError, StoragePort,
};
use bw_core::torrent::{FilePriority, Layout, Metainfo, PartStoreLayout, TorrentFile};

use crate::AppError;
use crate::claims::{part_store_of, placed_at};
use crate::engine::Shared;

/// Where each file of `torrent` goes below the job's folder, its first
/// component the job's name, so a name the add numbered moves every file
/// with it; empty for a file that is never written.
pub(crate) fn placements(torrent: &Metainfo, root: &str) -> Vec<String> {
    let mut layout = Layout::default();
    let mut place = |file: &TorrentFile| {
        let Some((_, below)) = file.path.split_first() else {
            return String::new();
        };
        let rooted: Vec<String> = std::iter::once(root.to_owned())
            .chain(below.iter().cloned())
            .collect();
        layout.place(&rooted).join("/")
    };
    torrent.files().iter().map(&mut place).collect()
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

    /// Deletes every part, as a removal does.
    pub async fn discard(&mut self, storage: &dyn StoragePort) -> Result<(), StorageError> {
        let parts: Vec<PartHandle> = self.take();
        let mut outcome = Ok(());
        for part in parts {
            let discarded = storage.discard(part).await;
            outcome = outcome.and(discarded);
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

/// Deletes the parts a torrent job that is not running left on disk: its
/// selected files' and its part store.
pub(crate) async fn discard_stored(shared: &Shared, job: &JobRecord) -> Result<(), AppError> {
    let Some(torrent) = shared.jobs.state.torrent(job.id).await? else {
        return Ok(());
    };
    let folder = folder_of(shared, job);
    let selected = torrent.placed.iter().zip(torrent.priorities.iter().copied());
    let mut places = Vec::new();
    for (placed, priority) in selected {
        if priority.is_selected() && !placed.is_empty() {
            places.push(Beneath::new(&folder, placed.as_str()));
        }
    }
    places.push(store_beneath(&folder, job)?);
    discard_parts(shared.storage.as_ref(), places).await
}

/// Deletes the part store of a torrent job; nothing for any other job.
pub(crate) async fn discard_store(shared: &Shared, job: &JobRecord) -> Result<(), AppError> {
    if shared.jobs.state.torrent(job.id).await?.is_none() {
        return Ok(());
    }
    let store = store_beneath(&folder_of(shared, job), job)?;
    discard_parts(shared.storage.as_ref(), vec![store]).await
}

/// Deletes the part of each place that has one, opened beneath its
/// folder, and makes none for a place that has none.
async fn discard_parts(storage: &dyn StoragePort, places: Vec<Beneath>) -> Result<(), AppError> {
    for place in places {
        let target = placed_at(&place.folder, &place.placed)?;
        if storage
            .part_size(&target)
            .await
            .map_err(AppError::Storage)?
            .is_none()
        {
            continue;
        }
        let part = storage.prepare_beneath(&place, None, Preallocate::None).await;
        let part = part.map_err(AppError::Storage)?;
        storage.discard(part).await.map_err(AppError::Storage)?;
    }
    Ok(())
}

fn folder_of(shared: &Shared, job: &JobRecord) -> std::path::PathBuf {
    job.directory
        .clone()
        .unwrap_or_else(|| shared.settings.get().default_dir.clone())
}

/// Where a complete torrent job's files are, one per selected file; `None`
/// for a job that is not a torrent's.
pub(crate) async fn finished_files(
    shared: &Shared,
    job: &JobRecord,
) -> Result<Option<Vec<TargetPath>>, AppError> {
    let state = &shared.jobs.state;
    let Some(torrent) = state.torrent(job.id).await? else {
        return Ok(None);
    };
    let folder = job
        .directory
        .clone()
        .unwrap_or_else(|| shared.settings.get().default_dir.clone());
    let selected = torrent.placed.iter().zip(torrent.priorities.iter().copied());
    let mut files = Vec::new();
    for (placed, priority) in selected {
        if priority.is_selected() && !placed.is_empty() {
            files.push(placed_at(&folder, placed)?);
        }
    }
    Ok(Some(files))
}
