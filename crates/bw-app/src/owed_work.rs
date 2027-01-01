//! A row whose path a listed job has is skipped and goes: a later job took
//! that name. A row whose path no job can have goes with its data untouched,
//! since what cannot be named is never deleted. Refused rows wait behind rows
//! tried fewer times, and rows past `MAX_STARTUP_WORK` wait too, so a start's
//! cost is bounded and every row is reached in turn.

mod torrent;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use bw_core::ids::JobId;
use bw_core::path::{NameFolding, TargetPath};
use bw_core::ports::{FileWork, MAX_STARTUP_WORK, RemovalWork, StateWrite, StoragePort};

use crate::jobs::Jobs;
use crate::remove_data::{discard_part, trash_file};
use crate::{AppError, Engine, Settings, category};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OwedAtStart {
    pub done: usize,
    pub left: usize,
    pub skipped: usize,
    pub invalid: usize,
    pub has_more: bool,
}

impl OwedAtStart {
    pub fn warning(&self) -> Option<String> {
        let is_finished = self.left == 0 && self.invalid == 0 && !self.has_more;
        if is_finished {
            return None;
        }
        let bound = match self.has_more {
            true => format!(", more past the {}-row bound", grouped(MAX_STARTUP_WORK)),
            false => String::new(),
        };
        Some(format!(
            "removal work at start: {} done, {} left (the disk refused it), {} skipped \
             (another job now has the path), {} could not be named; their data is kept{bound}; \
             what is left runs again at the next start",
            self.done, self.left, self.skipped, self.invalid
        ))
    }

    fn count(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Done => self.done += 1,
            Outcome::Left => self.left += 1,
            Outcome::Skipped => self.skipped += 1,
            Outcome::Invalid => self.invalid += 1,
        }
    }
}

fn grouped(count: usize) -> String {
    let digits: Vec<char> = count.to_string().chars().collect();
    let groups: Vec<String> = digits
        .rchunks(3)
        .rev()
        .map(|group| group.iter().collect())
        .collect();
    groups.join(",")
}

impl Engine {
    pub fn owed_at_start(&self) -> OwedAtStart {
        self.core.shared.owed_at_start
    }
}

pub(crate) struct StartWork {
    pub(crate) owed: OwedAtStart,
    pub(crate) warnings: Vec<String>,
}

#[derive(Clone, Copy)]
pub(crate) enum Outcome {
    Done,
    Left,
    Skipped,
    Invalid,
}

pub(crate) async fn finish_owed_work(
    jobs: &Jobs,
    storage: &dyn StoragePort,
    settings: &Settings,
) -> Result<StartWork, AppError> {
    let rows = jobs.state.removal_work(MAX_STARTUP_WORK + 1).await?;
    let mut owed = OwedAtStart {
        has_more: rows.len() > MAX_STARTUP_WORK,
        ..OwedAtStart::default()
    };
    if rows.is_empty() {
        return Ok(StartWork {
            owed,
            warnings: Vec::new(),
        });
    }
    let mut pass = Pass {
        jobs,
        storage,
        listed: listed(jobs, settings).await?,
    };
    let mut writes = Vec::new();
    for row in rows.iter().take(MAX_STARTUP_WORK) {
        let outcome = pass.outcome(row).await;
        owed.count(outcome);
        writes.push(match outcome {
            Outcome::Left => StateWrite::RefuseRemovalWork(row.job),
            _ => StateWrite::DeleteRemovalWork(row.job),
        });
    }
    if !writes.is_empty() {
        jobs.commit(writes).await?;
    }
    let warnings = pass.listed.folding_failure.into_iter().chain(owed.warning());
    Ok(StartWork {
        owed,
        warnings: warnings.collect(),
    })
}

pub(crate) struct Pass<'a> {
    pub(crate) jobs: &'a Jobs,
    pub(crate) storage: &'a dyn StoragePort,
    pub(crate) listed: Listed,
}

impl Pass<'_> {
    async fn outcome(&mut self, row: &RemovalWork) -> Outcome {
        let Ok(target) = TargetPath::new(row.work.path().to_path_buf()) else {
            return Outcome::Invalid;
        };
        if let FileWork::Torrent { folder, files } = &row.work {
            return self.torrent(row.job, folder, files).await;
        }
        let is_held = self.listed.has_path(self.storage, row.work.path()).await;
        if self.listed.ids.contains(&row.job) || is_held {
            return Outcome::Skipped;
        }
        match work_through(self.storage, &row.work, &target).await {
            Ok(()) => Outcome::Done,
            Err(()) => Outcome::Left,
        }
    }
}

pub(crate) struct Listed {
    pub(crate) ids: HashSet<JobId>,
    targets: Vec<TargetPath>,
    foldings: HashMap<PathBuf, NameFolding>,
    folding_failure: Option<String>,
}

async fn listed(jobs: &Jobs, settings: &Settings) -> Result<Listed, AppError> {
    let all = jobs.state.jobs(None).await?;
    let targets = all.iter().filter_map(|job| {
        let mut placed = job.clone();
        category::place_or_keep(&mut placed, settings);
        let folder = placed
            .placement
            .directory
            .as_ref()
            .unwrap_or(&settings.default_dir);
        TargetPath::new(folder.join(&placed.source.name)).ok()
    });
    Ok(Listed {
        ids: all.iter().map(|job| job.id).collect(),
        targets: targets.collect(),
        foldings: HashMap::new(),
        folding_failure: None,
    })
}

impl Listed {
    pub(crate) async fn has_path(&mut self, storage: &dyn StoragePort, path: &Path) -> bool {
        let folding = self.folding(storage, path).await;
        let part = TargetPath::new(path.to_path_buf()).map(|target| target.part_path());
        let is_held = |target: &TargetPath| {
            let is_part = part
                .as_ref()
                .is_ok_and(|part| folding.is_same(target.as_path(), part));
            folding.is_same(target.as_path(), path) || folding.is_same(&target.part_path(), path) || is_part
        };
        self.targets.iter().any(is_held)
    }

    /// When the volume will not say, the strictest folding, which leaves the
    /// most alone.
    async fn folding(&mut self, storage: &dyn StoragePort, path: &Path) -> NameFolding {
        let folder = path.parent().unwrap_or(path).to_path_buf();
        if let Some(folding) = self.foldings.get(&folder) {
            return *folding;
        }
        let folding = match storage.name_folding(&folder).await {
            Ok(folding) => folding,
            Err(error) => {
                self.folding_failure.get_or_insert_with(|| {
                    format!(
                        "removal work at start: how a job's folder compares names is unknown ({}); \
                         its names are compared as the strictest volume does",
                        error.kind.name()
                    )
                });
                NameFolding::STRICTEST
            }
        };
        self.foldings.insert(folder, folding);
        folding
    }
}

async fn work_through(storage: &dyn StoragePort, work: &FileWork, target: &TargetPath) -> Result<(), ()> {
    match work {
        FileWork::Trash(_) => trash_file(storage, target).await.map(drop).map_err(drop),
        FileWork::Discard(_) => discard_part(storage, target).await.map_err(drop),
        // A torrent's files are worked through one by one (`Pass::torrent`).
        FileWork::Torrent { .. } => Err(()),
    }
}
