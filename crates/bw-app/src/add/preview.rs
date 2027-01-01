use bw_core::api::names::NamePreview;
use bw_core::category::FolderKept;
use bw_core::path::ConflictPolicy;
use bw_core::ports::{JobRecord, Probe};

use super::NewJob;
use crate::claims::{Claims, Settled};
use crate::edit::valid_name;
use crate::engine::Shared;
use crate::plan::name_to_settle;
use crate::{AppError, Engine};

pub struct PreviewRow {
    pub job: NewJob,
    pub suggested_name: Option<String>,
    pub media_type: Option<String>,
}

#[derive(Debug)]
pub struct RowAnswer {
    pub name: Result<NamePreview, AppError>,
    pub folder_kept: Option<FolderKept>,
}

impl PartialEq<NamePreview> for RowAnswer {
    fn eq(&self, name: &NamePreview) -> bool {
        self.folder_kept.is_none() && self.name.as_ref().is_ok_and(|own| own == name)
    }
}

impl From<NamePreview> for RowAnswer {
    fn from(name: NamePreview) -> Self {
        Self {
            name: Ok(name),
            folder_kept: None,
        }
    }
}

enum Named {
    Answered(RowAnswer),
    Added {
        record: Box<JobRecord>,
        settled: Settled,
        is_chosen: bool,
        probe: Option<Box<Probe>>,
    },
}

impl Engine {
    /// Reserves nothing: a file can still appear before the add, which decides
    /// again. Assumes each plan names its file in row order.
    pub async fn preview_names(&self, rows: Vec<PreviewRow>) -> Result<Vec<RowAnswer>, AppError> {
        let shared = &self.core.shared;
        let mut claims = shared.all_claims().await?;
        let mut named = Vec::with_capacity(rows.len());
        for row in rows {
            named.push(self.name_at_add(row, &mut claims).await?);
        }
        let mut previews = Vec::with_capacity(named.len());
        for row in named {
            previews.push(shared.name_after_probe(row, &mut claims).await?);
        }
        Ok(previews)
    }

    async fn name_at_add(&self, row: PreviewRow, claims: &mut Claims) -> Result<Named, AppError> {
        let is_chosen = row.job.name.is_some();
        if let Some(typed) = &row.job.name
            && valid_name(typed).is_err()
        {
            return Ok(Named::Answered(NamePreview::InvalidName.into()));
        }
        let mut job = row.job;
        let torrent = crate::torrent::magnet_row(&mut job)?;
        let suggested = torrent.as_ref().map(|torrent| torrent.name.as_str());
        let mut record = match self.record(job, suggested).await {
            Ok((record, _)) => record,
            Err(error @ AppError::PathTooLong { .. }) => return Ok(Named::refused(error)),
            Err(error) => return Err(error),
        };
        let shared = &self.core.shared;
        if shared.is_left_out(&record, is_chosen).await? {
            return Ok(Named::Answered(NamePreview::LeftOut.into()));
        }
        let settled = shared.settle_name(claims, &record).await?;
        record.source.name = file_name(&settled);
        let probe = (is_chosen || row.suggested_name.is_some()).then(|| {
            Box::new(Probe {
                suggested_name: row.suggested_name,
                mime: row.media_type.and_then(|media_type| media_type.parse().ok()),
                ..Probe::default()
            })
        });
        Ok(Named::Added {
            record: Box::new(record),
            settled,
            is_chosen,
            probe,
        })
    }
}

impl Named {
    fn refused(error: AppError) -> Self {
        Self::Answered(RowAnswer {
            name: Err(error),
            folder_kept: None,
        })
    }
}

fn kept(name: NamePreview, job: &JobRecord) -> RowAnswer {
    RowAnswer {
        name: Ok(name),
        folder_kept: job.placement.folder_kept.clone(),
    }
}

fn file_name(settled: &Settled) -> String {
    let name = settled.free.as_path().file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

impl Shared {
    async fn name_after_probe(&self, row: Named, claims: &mut Claims) -> Result<RowAnswer, AppError> {
        let (record, settled, is_chosen, probe) = match row {
            Named::Answered(answer) => return Ok(answer),
            Named::Added {
                probe: None, record, ..
            } => {
                return Ok(kept(NamePreview::Unnamed, &record));
            }
            Named::Added {
                record,
                settled,
                is_chosen,
                probe: Some(probe),
            } => (record, settled, is_chosen, probe),
        };
        let stored = is_chosen.then_some(record.source.name.as_str());
        let Some(wanted) = name_to_settle(&record, stored, &probe) else {
            let name = self.name_outcome(&record, &settled).await?;
            return Ok(kept(name, &record));
        };
        claims.release(&settled.free);
        let mut placed = self.placed(&record, &wanted, &probe);
        placed.source.name = wanted;
        let settled = self.settle_name(claims, &placed).await?;
        let name = self.name_outcome(&placed, &settled).await?;
        Ok(kept(name, &placed))
    }

    async fn name_outcome(&self, record: &JobRecord, settled: &Settled) -> Result<NamePreview, AppError> {
        let name = file_name(settled);
        if settled.free != settled.wanted {
            return Ok(NamePreview::SaveAs { name, numbered: true });
        }
        let policy = record.placement.conflict.policy;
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
