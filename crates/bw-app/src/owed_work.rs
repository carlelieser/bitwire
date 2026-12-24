//! What a start does first with the file work removals still owe
//! (ARCHITECTURE §9.2): a crash between a batch's commit and its file
//! work, or a stop that cut the work short, leaves rows in the store,
//! and the start moves those files to the Trash and deletes those parts
//! before any job runs. A row whose path a listed job has, as the volume
//! compares names, is left undone: a later job took that name once a
//! row outlived its work. A start works through at most
//! `MAX_STARTUP_WORK` rows and clears the rest unworked, so its cost is
//! bounded.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use bw_core::ids::JobId;
use bw_core::path::{NameFolding, TargetPath};
use bw_core::ports::{FileWork, MAX_STARTUP_WORK, RemovalWork, StateWrite, StoragePort};

use crate::jobs::Jobs;
use crate::remove_data::{discard_part, trash_file};
use crate::{AppError, Engine, Settings, category};

/// What a start did with the file work removals owed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OwedAtStart {
    /// Rows whose file went to the Trash or whose part was deleted, or had
    /// gone already.
    pub done: usize,
    /// Rows the disk refused, whose path is not one a job can have, or
    /// whose path a listed job has; the data stays where it is.
    pub left: usize,
    /// Whether rows past `MAX_STARTUP_WORK` were cleared unworked.
    pub has_more: bool,
}

impl Engine {
    /// What this start did with the file work removals still owed.
    pub fn owed_at_start(&self) -> OwedAtStart {
        self.owed_at_start
    }
}

/// The paths of the listed jobs' files and parts, and how each folder
/// compares names.
struct Listed {
    ids: HashSet<JobId>,
    targets: Vec<TargetPath>,
    foldings: HashMap<PathBuf, NameFolding>,
}

/// Works through the owed file work, then takes it off the store.
pub(crate) async fn finish_owed_work(
    jobs: &Jobs,
    storage: &dyn StoragePort,
    settings: &Settings,
) -> Result<OwedAtStart, AppError> {
    let rows = jobs.state.removal_work(MAX_STARTUP_WORK + 1).await?;
    if rows.is_empty() {
        return Ok(OwedAtStart::default());
    }
    let mut owed = OwedAtStart {
        has_more: rows.len() > MAX_STARTUP_WORK,
        ..OwedAtStart::default()
    };
    let worked = &rows[..rows.len().min(MAX_STARTUP_WORK)];
    let mut listed = listed(jobs, settings).await?;
    for row in worked {
        let is_done = !listed.has(storage, row).await && work_through(storage, row).await.is_ok();
        owed.done += usize::from(is_done);
        owed.left += usize::from(!is_done);
    }
    let clear = match owed.has_more {
        true => vec![StateWrite::ClearRemovalWork],
        false => worked
            .iter()
            .map(|row| StateWrite::DeleteRemovalWork(row.job))
            .collect(),
    };
    jobs.commit(clear).await?;
    Ok(owed)
}

async fn listed(jobs: &Jobs, settings: &Settings) -> Result<Listed, AppError> {
    let all = jobs.state.jobs(None).await?;
    let targets = all.iter().filter_map(|job| {
        let mut placed = job.clone();
        category::place(&mut placed, settings);
        let folder = placed.directory.as_ref().unwrap_or(&settings.default_dir);
        TargetPath::new(folder.join(&placed.name)).ok()
    });
    Ok(Listed {
        ids: all.iter().map(|job| job.id).collect(),
        targets: targets.collect(),
        foldings: HashMap::new(),
    })
}

impl Listed {
    /// Whether a listed job has `row`'s job or its path.
    async fn has(&mut self, storage: &dyn StoragePort, row: &RemovalWork) -> bool {
        let path = row.work.path();
        let folding = self.folding(storage, path).await;
        let part = TargetPath::new(path.to_path_buf()).map(|target| target.part_path());
        let is_held = |target: &TargetPath| {
            let is_part = part
                .as_ref()
                .is_ok_and(|part| folding.is_same(target.as_path(), part));
            folding.is_same(target.as_path(), path) || folding.is_same(&target.part_path(), path) || is_part
        };
        self.ids.contains(&row.job) || self.targets.iter().any(is_held)
    }

    /// How the folder of `path` compares names; when the volume will not
    /// say, as one that folds both case and normalization, which leaves
    /// the most alone.
    async fn folding(&mut self, storage: &dyn StoragePort, path: &Path) -> NameFolding {
        let folder = path.parent().unwrap_or(path).to_path_buf();
        if let Some(folding) = self.foldings.get(&folder) {
            return *folding;
        }
        let widest = NameFolding {
            is_case_insensitive: true,
            is_normalization_insensitive: true,
        };
        let folding = storage.name_folding(&folder).await.unwrap_or(widest);
        self.foldings.insert(folder, folding);
        folding
    }
}

async fn work_through(storage: &dyn StoragePort, row: &RemovalWork) -> Result<(), ()> {
    let target = TargetPath::new(row.work.path().to_path_buf()).map_err(drop)?;
    match &row.work {
        FileWork::Trash(_) => trash_file(storage, &target).await.map(drop).map_err(drop),
        FileWork::Discard(_) => discard_part(storage, &target).await.map_err(drop),
    }
}
