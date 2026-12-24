//! File names that jobs hold in their folders, finished or not, compared
//! as each folder's volume compares names (ARCHITECTURE §7.5).

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::path::{ConflictPolicy, NameFolding, TargetPath, numbered};
use bw_core::ports::{JobRecord, ResourceRecord};

use crate::engine::Shared;
use crate::{AppError, Engine, category};

/// The refusal for a name that is already in the folder.
pub(crate) fn taken(target: &TargetPath) -> AppError {
    let name = target.as_path().file_name().unwrap_or_default();
    AppError::NameTaken(name.to_string_lossy().into_owned())
}

/// The targets jobs hold. A target holds its part file's name too, so no
/// job's file lands on another's part, nor its part on another's file.
#[derive(Default)]
pub(crate) struct Claims {
    targets: Vec<TargetPath>,
    /// The targets' names as each folding asked about compares them, so a
    /// look-up does not compare against every target.
    indexes: HashMap<NameFolding, Folded>,
}

/// A name as one folding compares it: its folder and its folded name.
type FoldedName = (Option<PathBuf>, Option<String>);

fn folded(path: &Path, folding: NameFolding) -> FoldedName {
    let name = path.file_name().map(|name| folding.key(&name.to_string_lossy()));
    (path.parent().map(Path::to_path_buf), name)
}

/// The held targets' names, and their parts' names, under one folding,
/// each with how many targets have it.
#[derive(Default)]
struct Folded {
    names: HashMap<FoldedName, usize>,
    parts: HashMap<FoldedName, usize>,
}

impl Folded {
    fn of(targets: &[TargetPath], folding: NameFolding) -> Self {
        let mut folded = Self::default();
        for target in targets {
            folded.insert(target, folding);
        }
        folded
    }

    fn insert(&mut self, target: &TargetPath, folding: NameFolding) {
        *self.names.entry(folded(target.as_path(), folding)).or_default() += 1;
        *self
            .parts
            .entry(folded(&target.part_path(), folding))
            .or_default() += 1;
    }

    fn remove(&mut self, target: &TargetPath, folding: NameFolding) {
        forget(&mut self.names, folded(target.as_path(), folding));
        forget(&mut self.parts, folded(&target.part_path(), folding));
    }
}

fn forget(names: &mut HashMap<FoldedName, usize>, name: FoldedName) {
    if let Some(count) = names.get_mut(&name) {
        *count -= 1;
        if *count == 0 {
            names.remove(&name);
        }
    }
}

impl Claims {
    fn insert(&mut self, target: TargetPath) {
        for (folding, index) in &mut self.indexes {
            index.insert(&target, *folding);
        }
        self.targets.push(target);
    }

    /// Gives up one claim on `target`, as a job does once its plan names
    /// its file anew.
    pub(crate) fn release(&mut self, target: &TargetPath) {
        if let Some(index) = self.targets.iter().position(|held| held == target) {
            let held = self.targets.swap_remove(index);
            for (folding, index) in &mut self.indexes {
                index.remove(&held, *folding);
            }
        }
    }

    /// Whether `target`, or its part, is a name a held target or its part
    /// has, as `folding` compares names.
    fn holds(&mut self, target: &TargetPath, folding: NameFolding) -> bool {
        let targets = &self.targets;
        let index = self
            .indexes
            .entry(folding)
            .or_insert_with(|| Folded::of(targets, folding));
        let own = folded(target.as_path(), folding);
        let is_held = index.names.contains_key(&own) || index.parts.contains_key(&own);
        is_held || index.names.contains_key(&folded(&target.part_path(), folding))
    }
}

impl Engine {
    /// Refuses `target` when a job other than `id` has it as its own.
    pub(crate) async fn refuse_claimed(&self, id: JobId, target: &TargetPath) -> Result<(), AppError> {
        let shared = &self.core.shared;
        let folding = shared.folding(target).await?;
        let mut claimed = shared.claimed_targets(Some(id)).await?;
        if claimed.holds(target, folding) {
            return Err(taken(target));
        }
        Ok(())
    }

    /// Gives each record the first name, from its own and then `name (1).ext`
    /// on, that no other job holds in its folder, nor a file under `Rename`.
    pub(crate) async fn number_taken(&self, records: &mut [JobRecord]) -> Result<(), AppError> {
        let shared = &self.core.shared;
        let mut claimed = shared.claimed_targets(None).await?;
        for record in records {
            let settled = shared.settle_name(&mut claimed, record).await?;
            if let Some(name) = settled.free.as_path().file_name() {
                record.name = name.to_string_lossy().into_owned();
            }
        }
        Ok(())
    }
}

/// A new job's name as the add settles it.
pub(crate) struct Settled {
    /// Where the name it asked for would put the file.
    pub wanted: TargetPath,
    /// Where it goes: `wanted`, or the first numbered name free of claims.
    pub free: TargetPath,
}

impl Shared {
    /// The targets every job and every removal Undo can undo holds.
    pub(crate) async fn all_claims(&self) -> Result<Claims, AppError> {
        self.claimed_targets(None).await
    }

    /// Settles the name of `record`, a job about to be added, against
    /// `claims` and the folder's files, and adds the name to `claims` so the
    /// next job of the add numbers around it. The one rule that decides
    /// what an add names a file, and what a preview of it says.
    pub(crate) async fn settle_name(
        &self,
        claims: &mut Claims,
        record: &JobRecord,
    ) -> Result<Settled, AppError> {
        let wanted = self.target(record, &record.name)?;
        let free = self
            .first_free(wanted.clone(), claims, record.conflict.policy)
            .await?;
        claims.insert(free.clone());
        Ok(Settled { wanted, free })
    }

    /// The first of `name`, `name (1).ext`, ... that no job other than
    /// `job` holds in `job`'s folder, nor a file under `Rename`.
    pub(crate) async fn free_target(&self, job: &JobRecord, name: &str) -> Result<TargetPath, AppError> {
        let mut claimed = self.claimed_targets(Some(job.id)).await?;
        self.first_free(self.target(job, name)?, &mut claimed, job.conflict.policy)
            .await
    }

    /// How the volume of `target`'s folder compares names.
    async fn folding(&self, target: &TargetPath) -> Result<NameFolding, AppError> {
        let folder = target.as_path().parent().unwrap_or(target.as_path());
        self.storage.name_folding(folder).await.map_err(AppError::Storage)
    }

    /// The policy decides only whether a file at `wanted` itself counts: a
    /// numbered name never replaces or stops at a file, under any policy.
    async fn first_free(
        &self,
        wanted: TargetPath,
        claimed: &mut Claims,
        policy: ConflictPolicy,
    ) -> Result<TargetPath, AppError> {
        let folding = self.folding(&wanted).await?;
        let mut candidate = wanted.clone();
        let mut attempt = 0;
        let mut is_file_ignored = policy != ConflictPolicy::Rename;
        while claimed.holds(&candidate, folding) || self.has_file(&candidate, is_file_ignored).await? {
            is_file_ignored = false;
            attempt += 1;
            candidate = TargetPath::new(numbered(wanted.as_path(), attempt)).map_err(AppError::from)?;
        }
        Ok(candidate)
    }

    /// Whether a file has `target`, unless `is_file_ignored`, or its part's
    /// name, which a new job would take as its own part.
    async fn has_file(&self, target: &TargetPath, is_file_ignored: bool) -> Result<bool, AppError> {
        let part = TargetPath::new(target.part_path()).map_err(AppError::from)?;
        let storage = &self.storage;
        if storage.exists(&part).await.map_err(AppError::Storage)? {
            return Ok(true);
        }
        if is_file_ignored {
            return Ok(false);
        }
        storage.exists(target).await.map_err(AppError::Storage)
    }

    /// The finished jobs other than `except` whose file is at `target`, as
    /// its volume compares names, and still theirs.
    pub(crate) async fn owners(&self, target: &TargetPath, except: JobId) -> Result<Vec<JobId>, AppError> {
        let folding = self.folding(target).await?;
        let mut owners = Vec::new();
        for job in self.jobs.state.jobs(None).await? {
            let is_owner = job.state == State::Complete && !job.is_file_replaced;
            if job.id != except
                && is_owner
                && folding.is_same(self.target(&job, &job.name)?.as_path(), target.as_path())
            {
                owners.push(job.id);
            }
        }
        Ok(owners)
    }

    /// The targets of every job that holds its name, except job `except`,
    /// and of removed jobs while Undo can bring them back.
    async fn claimed_targets(&self, except: Option<JobId>) -> Result<Claims, AppError> {
        let mut claims = Claims::default();
        for target in self.removals.held_targets(self.jobs.clock.now()) {
            claims.insert(target);
        }
        for job in self.jobs.state.jobs(None).await? {
            if Some(job.id) != except && holds_name(&job) {
                claims.insert(self.claimed_target(&job).await?);
            }
        }
        Ok(claims)
    }

    /// Where `job`'s file is or will be: its stored name, else its job
    /// name, in the folder its category has now while it follows it.
    pub(crate) async fn claimed_target(&self, job: &JobRecord) -> Result<TargetPath, AppError> {
        let resources = self.jobs.state.resources(job.id).await?;
        self.target_of(job, &resources)
    }

    /// [`Shared::claimed_target`] of a job whose resources are `resources`.
    pub(crate) fn target_of(
        &self,
        job: &JobRecord,
        resources: &[ResourceRecord],
    ) -> Result<TargetPath, AppError> {
        let name = resources.first().map_or(&job.name, |resource| &resource.name);
        let mut placed = job.clone();
        category::place_or_keep(&mut placed, &self.settings.get());
        self.target(&placed, name)
    }
}

/// A finished job's file is on disk, which the storage check covers, or gone.
fn holds_name(job: &JobRecord) -> bool {
    job.state != State::Complete
}
