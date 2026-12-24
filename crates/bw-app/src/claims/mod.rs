//! File names that jobs hold in their folders, finished or not, compared
//! as the strictest volume would compare every folder of their paths
//! (ARCHITECTURE §7.5); a torrent job holds its whole folder and its part
//! store (§6.3). Files already on disk are compared by their own volume.

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::path::{ConflictPolicy, NameFolding, TargetPath, numbered};
use bw_core::ports::{JobRecord, ResourceRecord};

use crate::engine::Shared;
use crate::{AppError, Engine, category};

mod placed;
mod set;

pub(crate) use placed::{file_claims, finished_files, placed_at, placed_where, torrent_folder};
pub(crate) use set::{Claim, Claims, claims_at, is_torrent, part_store_of};

/// The most numbered names tried for one name before it is refused as
/// taken.
const MOST_NUMBERED: u32 = 9_999;

/// The refusal for a name that is already in the folder.
pub(crate) fn taken(target: &TargetPath) -> AppError {
    AppError::NameTaken(file_name_of(target))
}

fn file_name_of(target: &TargetPath) -> String {
    let name = target.as_path().file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

impl Engine {
    /// Refuses `target` when a job other than `id` has it as its own.
    pub(crate) async fn refuse_claimed(&self, id: JobId, target: &TargetPath) -> Result<(), AppError> {
        let shared = &self.core.shared;
        let wanted = [Claim::File(target.clone())];
        if shared.claimed_targets(Some(id)).await?.holds(&wanted) {
            return Err(taken(target));
        }
        Ok(())
    }

    /// Gives each record the first name, from its own and then `name (1).ext`
    /// on, that no other job holds in its folder, nor a file under `Rename`.
    /// A refusal names the row at the record's place in `positions`.
    pub(crate) async fn number_taken(
        &self,
        records: &mut [JobRecord],
        positions: &HashMap<JobId, usize>,
    ) -> Result<(), AppError> {
        let shared = &self.core.shared;
        let mut claimed = shared.claimed_targets(None).await?;
        for record in records {
            let row = |error: AppError| match positions.get(&record.id) {
                Some(row) => error.at_row(*row),
                None => error,
            };
            let settled = shared.settle_name(&mut claimed, record).await.map_err(row)?;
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
        claims.insert(record.id, claims_at(&free, record)?);
        Ok(Settled { wanted, free })
    }

    /// The first of `name`, `name (1).ext`, ... that no job other than
    /// `job` holds in `job`'s folder, nor a file under `Rename`.
    pub(crate) async fn free_target(&self, job: &JobRecord, name: &str) -> Result<TargetPath, AppError> {
        let claimed = self.claimed_targets(Some(job.id)).await?;
        self.first_free(job, self.target(job, name)?, &claimed).await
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
        claimed: &Claims,
    ) -> Result<TargetPath, AppError> {
        let folder = wanted.as_path().parent().unwrap_or(wanted.as_path());
        if let Some(torrent) = claimed.tree_over(folder) {
            return Err(AppError::FolderClaimed {
                torrent,
                row: None,
                is_by_category: job.is_folder_by_category,
            });
        }
        let is_file_ignored = job.conflict.policy != ConflictPolicy::Rename;
        if self
            .is_free(claimed, &claims_at(&wanted, job)?, is_file_ignored)
            .await?
        {
            return Ok(wanted);
        }
        for attempt in 1..=MOST_NUMBERED {
            let candidate = TargetPath::new(numbered(wanted.as_path(), attempt)).map_err(AppError::from)?;
            if self.is_free(claimed, &claims_at(&candidate, job)?, false).await? {
                return Ok(candidate);
            }
        }
        Err(AppError::NamesExhausted(file_name_of(&wanted)))
    }

    /// Whether no job holds `claims` and no file is in their way.
    async fn is_free(
        &self,
        claimed: &Claims,
        claims: &[Claim],
        is_file_ignored: bool,
    ) -> Result<bool, AppError> {
        Ok(!claimed.holds(claims) && !self.has_any_file(claims, is_file_ignored).await?)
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
        let is_at = |file: &TargetPath| folding.is_same(file.as_path(), target.as_path());
        if !is_torrent(job) {
            return Ok(is_at(&self.target(job, &job.name)?));
        }
        let files = finished_files(self, job).await?.unwrap_or_default();
        Ok(files.iter().any(is_at))
    }

    /// The targets of every job that holds its name, except job `except`,
    /// and of removed jobs while Undo can bring them back.
    async fn claimed_targets(&self, except: Option<JobId>) -> Result<Claims, AppError> {
        let mut claims = Claims::default();
        for (owner, held) in self.removals.held_claims(self.jobs.clock.now())? {
            claims.insert(owner, held);
        }
        for job in self.jobs.state.jobs(None).await? {
            if Some(job.id) != except && holds_name(&job) {
                let target = self.claimed_target(&job).await?;
                claims.insert(job.id, claims_at(&target, &job)?);
                claims.insert(job.id, self.placed_claims(&job).await?);
            }
        }
        Ok(claims)
    }

    /// The files a torrent job placed, wherever they went; none for any
    /// other job.
    async fn placed_claims(&self, job: &JobRecord) -> Result<Vec<Claim>, AppError> {
        if !is_torrent(job) {
            return Ok(Vec::new());
        }
        let Some(torrent) = self.jobs.state.torrent(job.id).await? else {
            return Ok(Vec::new());
        };
        file_claims(&torrent_folder(job, &self.settings.get()), &torrent)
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
