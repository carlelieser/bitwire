//! Where a torrent job's files are: the one folder rule, and the files it
//! placed below that folder (ARCHITECTURE §6.3).

use std::path::{Path, PathBuf};

use bw_core::path::TargetPath;
use bw_core::ports::JobRecord;
use bw_core::torrent::{FilePriority, TorrentRecord};

use super::Claim;
use crate::engine::Shared;
use crate::{AppError, Settings, category};

/// The folder a torrent job's files go in: its category's while it follows
/// one, as a job not laid out yet does, else its own or the default.
pub(crate) fn torrent_folder(job: &JobRecord, settings: &Settings) -> PathBuf {
    let mut placed = job.clone();
    category::place_or_keep(&mut placed, settings);
    placed
        .directory
        .unwrap_or_else(|| settings.default_dir.clone())
}

/// The target of a torrent's file placed at `placed`, a `/`-joined path
/// below `folder`.
pub(crate) fn placed_at(folder: &Path, placed: &str) -> Result<TargetPath, AppError> {
    let path = placed
        .split('/')
        .fold(folder.to_path_buf(), |path, part| path.join(part));
    TargetPath::new(path).map_err(AppError::from)
}

/// Where `torrent`'s selected files were placed below `folder`.
pub(crate) fn selected_files(folder: &Path, torrent: &TorrentRecord) -> Result<Vec<TargetPath>, AppError> {
    placed_where(folder, torrent, |priority| priority.is_selected())
}

/// Where each file of `torrent` whose priority `is_wanted` was placed
/// below `folder`; a file not placed yet has no place.
pub(crate) fn placed_where(
    folder: &Path,
    torrent: &TorrentRecord,
    is_wanted: impl Fn(&FilePriority) -> bool,
) -> Result<Vec<TargetPath>, AppError> {
    let mut files = Vec::new();
    for (placed, priority) in torrent.placed.iter().zip(&torrent.priorities) {
        if is_wanted(priority) && !placed.is_empty() {
            files.push(placed_at(folder, placed)?);
        }
    }
    Ok(files)
}

/// `torrent`'s selected files below `folder` as claims, so a file placed
/// outside its root, as a renamed single file is, stays its own.
pub(crate) fn file_claims(folder: &Path, torrent: &TorrentRecord) -> Result<Vec<Claim>, AppError> {
    let files = selected_files(folder, torrent)?;
    Ok(files.into_iter().map(Claim::File).collect())
}

/// Where a torrent job's files are, one per selected file it placed;
/// `None` for a job that is not a torrent's.
pub(crate) async fn finished_files(
    shared: &Shared,
    job: &JobRecord,
) -> Result<Option<Vec<TargetPath>>, AppError> {
    let Some(torrent) = shared.jobs.state.torrent(job.id).await? else {
        return Ok(None);
    };
    let folder = torrent_folder(job, &shared.settings.get());
    selected_files(&folder, &torrent).map(Some)
}
