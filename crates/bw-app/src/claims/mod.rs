//! File names that jobs hold in their folders, finished or not, compared
//! as each folder's volume compares names (ARCHITECTURE §7.5); a torrent
//! job holds its whole folder and its part store (§6.3).

#[cfg(test)]
mod tests;

use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::path::{ConflictPolicy, NameFolding, TargetPath, numbered};
use bw_core::ports::{JobRecord, ResourceRecord};

use crate::engine::Shared;
use crate::{AppError, Engine, category};

mod set;

pub(crate) use set::{Claim, Claims, claims_at, is_torrent, part_store_of, placed_at};

/// The refusal for a name that is already in the folder.
pub(crate) fn taken(target: &TargetPath) -> AppError {
    let name = target.as_path().file_name().unwrap_or_default();
    AppError::NameTaken(name.to_string_lossy().into_owned())
}

impl Engine {
    /// Refuses `target` when a job other than `id` has it as its own.
    pub(crate) async fn refuse_claimed(&self, id: JobId, target: &TargetPath) -> Result<(), AppError> {
        let shared = &self.core.shared;
        let folding = shared.folding(target).await?;
        let wanted = [Claim::File(target.clone())];
        let mut claimed = shared.claimed_targets(Some(id)).await?;
        if claimed.holds(&wanted, folding) {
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
        let free = self.first_free(record, wanted.clone(), claims).await?;
        claims.insert(claims_at(&free, record)?);
        Ok(Settled { wanted, free })
    }

    /// The first of `name`, `name (1).ext`, ... that no job other than
    /// `job` holds in `job`'s folder, nor a file under `Rename`.
    pub(crate) async fn free_target(&self, job: &JobRecord, name: &str) -> Result<TargetPath, AppError> {
        let mut claimed = self.claimed_targets(Some(job.id)).await?;
        self.first_free(job, self.target(job, name)?, &mut claimed).await
    }

    /// How the volume of `target`'s folder compares names.
    async fn folding(&self, target: &TargetPath) -> Result<NameFolding, AppError> {
        let folder = target.as_path().parent().unwrap_or(target.as_path());
        self.storage.name_folding(folder).await.map_err(AppError::Storage)
    }

    /// The first name at `wanted` free for `job`. The policy decides only
    /// whether a file at `wanted` itself counts: a numbered name never
    /// replaces or stops at a file, under any policy. A folder inside a
    /// torrent job's folder has no free name.
    async fn first_free(
        &self,
        job: &JobRecord,
        wanted: TargetPath,
        claimed: &mut Claims,
    ) -> Result<TargetPath, AppError> {
        let folding = self.folding(&wanted).await?;
        let folder = wanted.as_path().parent().unwrap_or(wanted.as_path());
        if let Some(root) = claimed.tree_over(folder, folding) {
            return Err(taken(root));
        }
        let mut candidate = wanted.clone();
        let mut attempt = 0;
        let mut is_file_ignored = job.conflict.policy != ConflictPolicy::Rename;
        loop {
            let claims = claims_at(&candidate, job)?;
            let is_held = claimed.holds(&claims, folding);
            if !is_held && !self.has_any_file(&claims, is_file_ignored).await? {
                return Ok(candidate);
            }
            is_file_ignored = false;
            attempt += 1;
            candidate = TargetPath::new(numbered(wanted.as_path(), attempt)).map_err(AppError::from)?;
        }
    }

    async fn has_any_file(&self, claims: &[Claim], is_file_ignored: bool) -> Result<bool, AppError> {
        for claim in claims {
            if self.has_file(claim.path(), is_file_ignored).await? {
                return Ok(true);
            }
        }
        Ok(false)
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
            if job.id != except && is_owner && self.is_owner(&job, target, folding).await? {
                owners.push(job.id);
            }
        }
        Ok(owners)
    }

    /// Whether `job`'s file, or one of a torrent job's selected files, is
    /// at `target`.
    async fn is_owner(
        &self,
        job: &JobRecord,
        target: &TargetPath,
        folding: NameFolding,
    ) -> Result<bool, AppError> {
        if !is_torrent(job) {
            let file = self.target(job, &job.name)?;
            return Ok(folding.is_same(file.as_path(), target.as_path()));
        }
        let Some(torrent) = self.jobs.state.torrent(job.id).await? else {
            return Ok(false);
        };
        let settings = self.settings.get();
        let folder = job.directory.as_ref().unwrap_or(&settings.default_dir);
        let selected = torrent.placed.iter().zip(&torrent.priorities);
        for (placed, priority) in selected {
            if !priority.is_selected() || placed.is_empty() {
                continue;
            }
            if folding.is_same(placed_at(folder, placed)?.as_path(), target.as_path()) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The targets of every job that holds its name, except job `except`,
    /// and of removed jobs while Undo can bring them back.
    async fn claimed_targets(&self, except: Option<JobId>) -> Result<Claims, AppError> {
        let mut claims = Claims::default();
        claims.insert(self.removals.held_claims(self.jobs.clock.now())?);
        for job in self.jobs.state.jobs(None).await? {
            if Some(job.id) != except && holds_name(&job) {
                let target = self.claimed_target(&job).await?;
                claims.insert(claims_at(&target, &job)?);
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

/// A finished job's file is on disk, which the storage check covers, or
/// gone; a torrent job holds its folder and part store while it exists,
/// finished or not, as it seeds from them.
fn holds_name(job: &JobRecord) -> bool {
    job.state != State::Complete || is_torrent(job)
}
