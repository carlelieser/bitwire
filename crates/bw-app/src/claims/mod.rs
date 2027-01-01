//! Names jobs hold are compared as the strictest volume would compare
//! them; files already on disk are compared by their own volume.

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

const MOST_NUMBERED: u32 = 9_999;

pub(crate) fn taken(target: &TargetPath) -> AppError {
    AppError::NameTaken(file_name_of(target))
}

fn file_name_of(target: &TargetPath) -> String {
    let name = target.as_path().file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

impl Engine {
    pub(crate) async fn refuse_claimed(&self, id: JobId, target: &TargetPath) -> Result<(), AppError> {
        let shared = &self.core.shared;
        let wanted = [Claim::File(target.clone())];
        if shared.claimed_targets(Some(id)).await?.holds(&wanted) {
            return Err(taken(target));
        }
        Ok(())
    }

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
                record.source.name = name.to_string_lossy().into_owned();
            }
        }
        Ok(())
    }
}

pub(crate) struct Settled {
    pub wanted: TargetPath,
    pub free: TargetPath,
}

impl Shared {
    pub(crate) async fn all_claims(&self) -> Result<Claims, AppError> {
        self.claimed_targets(None).await
    }

    /// The one rule that decides what an add names a file, and what a
    /// preview of it says.
    pub(crate) async fn settle_name(
        &self,
        claims: &mut Claims,
        record: &JobRecord,
    ) -> Result<Settled, AppError> {
        let wanted = self.target(record, &record.source.name)?;
        let free = self.first_free(record, wanted.clone(), claims).await?;
        claims.insert(record.id, claims_at(&free, record)?);
        Ok(Settled { wanted, free })
    }

    pub(crate) async fn free_target(&self, job: &JobRecord, name: &str) -> Result<TargetPath, AppError> {
        let claimed = self.claimed_targets(Some(job.id)).await?;
        self.first_free(job, self.target(job, name)?, &claimed).await
    }

    async fn folding(&self, target: &TargetPath) -> Result<NameFolding, AppError> {
        let folder = target.as_path().parent().unwrap_or(target.as_path());
        self.storage.name_folding(folder).await.map_err(AppError::Storage)
    }

    /// A numbered name never replaces or stops at a file, under any policy.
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
                is_by_category: job.placement.is_folder_by_category,
            });
        }
        let is_file_ignored = job.placement.conflict.policy != ConflictPolicy::Rename;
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

    /// A file at the part's name counts: a new job would take it as its own
    /// part.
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

    pub(crate) async fn owners(&self, target: &TargetPath, except: JobId) -> Result<Vec<JobId>, AppError> {
        let folding = self.folding(target).await?;
        let mut owners = Vec::new();
        for job in self.jobs.state.jobs(None).await? {
            let is_owner = job.status.state == State::Complete && !job.placement.is_file_replaced;
            if job.id != except && is_owner && self.is_owner(&job, target, folding).await? {
                owners.push(job.id);
            }
        }
        Ok(owners)
    }

    async fn is_owner(
        &self,
        job: &JobRecord,
        target: &TargetPath,
        folding: NameFolding,
    ) -> Result<bool, AppError> {
        let is_at = |file: &TargetPath| folding.is_same(file.as_path(), target.as_path());
        if !is_torrent(job) {
            return Ok(is_at(&self.target(job, &job.source.name)?));
        }
        let files = finished_files(self, job).await?.unwrap_or_default();
        Ok(files.iter().any(is_at))
    }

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

    async fn placed_claims(&self, job: &JobRecord) -> Result<Vec<Claim>, AppError> {
        if !is_torrent(job) {
            return Ok(Vec::new());
        }
        let Some(torrent) = self.jobs.state.torrent(job.id).await? else {
            return Ok(Vec::new());
        };
        file_claims(&torrent_folder(job, &self.settings.get()), &torrent)
    }

    pub(crate) async fn claimed_target(&self, job: &JobRecord) -> Result<TargetPath, AppError> {
        let resources = self.jobs.state.resources(job.id).await?;
        self.target_of(job, &resources)
    }

    pub(crate) fn target_of(
        &self,
        job: &JobRecord,
        resources: &[ResourceRecord],
    ) -> Result<TargetPath, AppError> {
        let name = resources
            .first()
            .map_or(&job.source.name, |resource| &resource.name);
        let mut placed = job.clone();
        category::place_or_keep(&mut placed, &self.settings.get());
        self.target(&placed, name)
    }
}

/// A torrent job holds its folder and part store while it exists, finished
/// or not, as it seeds from them.
fn holds_name(job: &JobRecord) -> bool {
    job.status.state != State::Complete || is_torrent(job)
}
