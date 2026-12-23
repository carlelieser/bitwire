//! What `job.add` would do to a row's name, asked before the add.

use bw_core::api::names::NamePreview;
use bw_core::path::ConflictPolicy;
use bw_core::ports::{JobRecord, Probe};

use super::NewJob;
use crate::claims::{Claims, Settled};
use crate::edit::valid_name;
use crate::engine::Shared;
use crate::plan::name_to_settle;
use crate::{AppError, Engine};

/// One row of a preview: the job the add would make, the name the server
/// suggested for it when it has no name of its own, and the media type the
/// server reported.
pub struct PreviewRow {
    pub job: NewJob,
    pub suggested_name: Option<String>,
    pub media_type: Option<String>,
}

/// A row once the add has named it, before its probe.
enum Named {
    /// What the preview says without a probe: no name to try, a name the
    /// add refuses, or a row the add leaves out, which holds nothing.
    Answered(NamePreview),
    Added {
        record: Box<JobRecord>,
        settled: Settled,
        is_chosen: bool,
        probe: Option<Box<Probe>>,
    },
}

impl Engine {
    /// What an add of `rows` would do to each name now, by the rules the
    /// add and then each job's plan apply. It reserves nothing and changes
    /// nothing, and a file can appear before the add, which decides again.
    /// The add names every row in order, by its chosen name or its link's;
    /// each plan then names its file again from its probe around the other
    /// rows' names, which this takes to happen in row order.
    pub async fn preview_names(&self, rows: Vec<PreviewRow>) -> Result<Vec<NamePreview>, AppError> {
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

    /// The row as `add_all` names it, its name claimed as `number_taken`
    /// claims it.
    async fn name_at_add(&self, row: PreviewRow, claims: &mut Claims) -> Result<Named, AppError> {
        let is_chosen = row.job.name.is_some();
        if let Some(typed) = &row.job.name
            && valid_name(typed).is_err()
        {
            return Ok(Named::Answered(NamePreview::InvalidName));
        }
        let mut job = row.job;
        let torrent = crate::torrent::magnet_row(&mut job)?;
        let suggested = torrent.as_ref().map(|torrent| torrent.name.as_str());
        let (mut record, _) = self.record(job, suggested).await?;
        let shared = &self.core.shared;
        if shared.is_left_out(&record, is_chosen).await? {
            return Ok(Named::Answered(NamePreview::LeftOut));
        }
        let settled = shared.settle_name(claims, &record).await?;
        record.name = file_name(&settled);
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

/// The name a settled target gives its file.
fn file_name(settled: &Settled) -> String {
    let name = settled.free.as_path().file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

impl Shared {
    /// What the row's job ends up named once its plan has named the file,
    /// giving up the claim it had from the add for the one its plan makes.
    async fn name_after_probe(&self, row: Named, claims: &mut Claims) -> Result<NamePreview, AppError> {
        let (record, settled, is_chosen, probe) = match row {
            Named::Answered(answer) => return Ok(answer),
            Named::Added { probe: None, .. } => return Ok(NamePreview::Unnamed),
            Named::Added {
                record,
                settled,
                is_chosen,
                probe: Some(probe),
            } => (record, settled, is_chosen, probe),
        };
        let stored = is_chosen.then_some(record.name.as_str());
        let Some(wanted) = name_to_settle(&record, stored, &probe) else {
            return self.name_outcome(&record, &settled).await;
        };
        claims.release(&settled.free);
        let mut placed = self.placed(&record, &wanted, &probe);
        placed.name = wanted;
        let settled = self.settle_name(claims, &placed).await?;
        self.name_outcome(&placed, &settled).await
    }

    /// What the add does to `record`, whose name settled as `settled`.
    async fn name_outcome(&self, record: &JobRecord, settled: &Settled) -> Result<NamePreview, AppError> {
        let name = file_name(settled);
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
