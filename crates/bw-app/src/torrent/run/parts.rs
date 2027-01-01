use std::path::{Path, PathBuf};

use bw_core::path::{PartHandle, TargetPath};
use bw_core::ports::{
    Beneath, JobRecord, Preallocate, StateError, StateErrorKind, StorageError, StorageErrorKind, StoragePort,
};
use bw_core::torrent::{FilePriority, Metainfo, PartStoreLayout, TorrentRecord};

use crate::AppError;
use crate::claims::{part_store_of, placed_at, placed_where, torrent_folder};
use crate::engine::Shared;

/// The first component is the job's name, so a name the add numbered moves
/// every file with it.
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

/// A selected file with no place is a damaged record, never a default path.
pub(crate) fn placed_target(folder: &Path, placed: &[String], index: usize) -> Result<TargetPath, AppError> {
    placed_at(folder, &placed_beneath(folder, placed, index)?.placed)
}

fn placed_beneath(folder: &Path, placed: &[String], index: usize) -> Result<Beneath, AppError> {
    match placed.get(index).filter(|path| !path.is_empty()) {
        Some(path) => Ok(Beneath::new(folder, path.as_str())),
        None => Err(AppError::State(StateError::new(
            StateErrorKind::Corrupt,
            format!("the torrent's file {index} has no place"),
        ))),
    }
}

pub(crate) fn store_target(folder: &Path, job: &JobRecord) -> Result<TargetPath, AppError> {
    part_store_of(&placed_at(folder, &job.source.name)?)
}

pub(crate) fn store_beneath(folder: &Path, job: &JobRecord) -> Result<Beneath, AppError> {
    let store = store_target(folder, job)?;
    let name = store.as_path().file_name().unwrap_or_default();
    Ok(Beneath::new(folder, name.to_string_lossy().into_owned()))
}

#[derive(Debug, Default)]
pub(crate) struct Parts {
    pub files: Vec<Option<PartHandle>>,
    pub store: Option<PartHandle>,
}

impl Parts {
    pub fn all(&self) -> impl Iterator<Item = PartHandle> + '_ {
        self.files.iter().flatten().chain(&self.store).copied()
    }

    pub async fn flush(&self, storage: &dyn StoragePort) -> Result<(), StorageError> {
        for part in self.all() {
            storage.flush(&part).await?;
        }
        Ok(())
    }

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

pub(crate) struct Opening<'a> {
    pub torrent: &'a Metainfo,
    pub placed: &'a [String],
    pub priorities: &'a [FilePriority],
    pub folder: &'a Path,
    pub preallocate: Preallocate,
}

/// A skipped file that has a part already keeps its bytes there rather than
/// in the part store.
pub(crate) async fn prepare(
    storage: &dyn StoragePort,
    opening: Opening<'_>,
) -> Result<Parts, (Parts, PrepareError)> {
    let mut parts = Parts::default();
    for index in 0..opening.torrent.files().len() {
        match open_file(storage, &opening, index).await {
            Ok(part) => parts.files.push(part),
            Err(error) => return Err((parts, error)),
        }
    }
    Ok(parts)
}

async fn open_file(
    storage: &dyn StoragePort,
    opening: &Opening<'_>,
    index: usize,
) -> Result<Option<PartHandle>, PrepareError> {
    let file = &opening.torrent.files()[index];
    let is_selected = opening
        .priorities
        .get(index)
        .is_some_and(|priority| priority.is_selected());
    if !file.is_written() {
        return Ok(None);
    }
    let place = match placed_beneath(opening.folder, opening.placed, index) {
        Ok(place) => place,
        Err(error) if is_selected => return Err(PrepareError::Target(error)),
        // A skipped file with no place never had a part.
        Err(_) => return Ok(None),
    };
    if !is_selected {
        let target = placed_at(opening.folder, &place.placed).map_err(PrepareError::Target)?;
        let size = storage.part_size(&target).await.map_err(PrepareError::Storage)?;
        if size.is_none() {
            return Ok(None);
        }
    }
    let part = storage
        .prepare_beneath(&place, Some(file.size), opening.preallocate)
        .await;
    match part {
        // A link at a skipped file's part is not the torrent's, so it is
        // left as it is, never followed, and the file's bytes go to the
        // part store instead.
        Err(error) if !is_selected && error.kind == StorageErrorKind::PermissionDenied => Ok(None),
        part => part.map(Some).map_err(PrepareError::Storage),
    }
}

pub(crate) enum PrepareError {
    Target(AppError),
    Storage(StorageError),
}

pub(crate) fn needs_store(torrent: &Metainfo, parts: &Parts) -> bool {
    let layout = PartStoreLayout::of(torrent);
    let files = torrent.files();
    let is_left_out = |index: usize| {
        let has_part = parts.files.get(index).is_some_and(Option::is_some);
        files[index].is_written() && !has_part
    };
    let has_left_out = (0..files.len()).any(is_left_out);
    has_left_out && !layout.is_empty()
}

/// Opened beneath the job's folder, so a link there never leads outside it.
pub(crate) type PartPlace = (TargetPath, Beneath);

pub(crate) struct TorrentData {
    pub folder: PathBuf,
    pub files: Vec<PartPlace>,
    pub skipped: Vec<PartPlace>,
    pub store: Option<PartPlace>,
}

/// One that never laid its files out opened no part, so nothing on disk is
/// its own, even where another job's part has its names now.
pub(crate) fn data_of(
    shared: &Shared,
    job: &JobRecord,
    torrent: &TorrentRecord,
) -> Result<TorrentData, AppError> {
    let folder = torrent_folder(job, &shared.settings.get());
    if torrent.placed.is_empty() {
        return Ok(TorrentData {
            folder,
            files: Vec::new(),
            skipped: Vec::new(),
            store: None,
        });
    }
    Ok(TorrentData {
        files: places_where(&folder, torrent, |priority| priority.is_selected())?,
        skipped: places_where(&folder, torrent, |priority| !priority.is_selected())?,
        store: Some((store_target(&folder, job)?, store_beneath(&folder, job)?)),
        folder,
    })
}

fn places_where(
    folder: &Path,
    torrent: &TorrentRecord,
    is_wanted: impl Fn(&FilePriority) -> bool,
) -> Result<Vec<PartPlace>, AppError> {
    let files = placed_where(folder, torrent, &is_wanted)?;
    let wanted = torrent.placed.iter().zip(&torrent.priorities);
    let names = wanted.filter(|(placed, priority)| is_wanted(priority) && !placed.is_empty());
    let beneath = names.map(|(placed, _)| Beneath::new(folder, placed.as_str()));
    Ok(files.into_iter().zip(beneath).collect())
}
