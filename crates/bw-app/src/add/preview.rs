//! What `job.add` would do to a row's name, asked before the add.

use bw_core::api::names::NamePreview;
use bw_core::filename::sanitize;
use bw_core::path::ConflictPolicy;
use bw_core::ports::JobRecord;

use super::NewJob;
use crate::claims::{Claims, Settled};
use crate::edit::valid_name;
use crate::engine::Shared;
use crate::{AppError, Engine};

/// One row of a preview: the job the add would make, and the name the
/// server suggested for it when it has no name of its own.
pub struct PreviewRow {
    pub job: NewJob,
    pub suggested_name: Option<String>,
}

impl Engine {
    /// What an add of `rows` would do to each name now, by the rule the add
    /// applies. It reserves nothing and changes nothing, and a file can
    /// appear before the add, which decides again. A row is numbered around
    /// the rows before it that the add would keep.
    pub async fn preview_names(&self, rows: Vec<PreviewRow>) -> Result<Vec<NamePreview>, AppError> {
        let shared = &self.core.shared;
        let mut claims = shared.all_claims().await?;
        let mut previews = Vec::with_capacity(rows.len());
        for row in rows {
            previews.push(self.preview_row(row, &mut claims).await?);
        }
        Ok(previews)
    }

    async fn preview_row(&self, row: PreviewRow, claims: &mut Claims) -> Result<NamePreview, AppError> {
        let (new, is_chosen) = match named(row) {
            Ok(named) => named,
            Err(unnamed) => return Ok(unnamed),
        };
        let (record, _) = self.record(new).await?;
        let shared = &self.core.shared;
        if shared.is_left_out(&record, is_chosen).await? {
            return Ok(NamePreview::LeftOut);
        }
        let settled = shared.settle_name(claims, &record).await?;
        shared.name_outcome(&record, &settled).await
    }
}

/// The job with the name the preview tries, and whether the person chose
/// it; or the answer for a row with no name to try.
fn named(row: PreviewRow) -> Result<(NewJob, bool), NamePreview> {
    let mut new = row.job;
    if let Some(typed) = &new.name {
        new.name = Some(valid_name(typed).map_err(|_| NamePreview::InvalidName)?);
        return Ok((new, true));
    }
    let suggested = row.suggested_name.as_deref().map(|name| sanitize(name.trim()));
    new.name = suggested.filter(|name| !name.is_empty());
    if new.name.is_none() {
        return Err(NamePreview::Unnamed);
    }
    Ok((new, false))
}

impl Shared {
    /// What the add does to `record`, whose name settled as `settled`.
    async fn name_outcome(&self, record: &JobRecord, settled: &Settled) -> Result<NamePreview, AppError> {
        let name = settled
            .free
            .as_path()
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if settled.free != settled.wanted {
            return Ok(NamePreview::SaveAs { name, numbered: true });
        }
        let policy = record.conflict.policy;
        let is_taken = policy != ConflictPolicy::Rename
            && self
                .storage
                .exists(&settled.wanted)
                .await
                .map_err(AppError::Storage)?;
        if !is_taken {
            return Ok(NamePreview::SaveAs {
                name,
                numbered: false,
            });
        }
        if policy != ConflictPolicy::Overwrite {
            return Ok(NamePreview::WillFail { policy });
        }
        if self
            .storage
            .is_folder(&settled.wanted)
            .await
            .map_err(AppError::Storage)?
        {
            return Ok(NamePreview::FolderInTheWay);
        }
        Ok(NamePreview::Replace { name })
    }
}
