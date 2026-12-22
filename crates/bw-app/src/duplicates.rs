//! What `job.add` does with inputs an existing job already has, or that
//! repeat within one call.

use std::collections::{HashMap, HashSet};

use bw_core::api::add::OnDuplicate;
use bw_core::ids::JobId;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;

use crate::{AppError, Data, Engine};

impl Engine {
    /// Drops repeats within `records`, then refuses, skips, or replaces
    /// those an existing job has; returns the jobs skipped for.
    pub(crate) async fn settle_duplicates(
        &self,
        records: &mut Vec<JobRecord>,
        on_duplicate: OnDuplicate,
    ) -> Result<Vec<JobRecord>, AppError> {
        let mut seen = HashSet::new();
        records.retain(|record| seen.insert(record.input.clone()));
        let mut existing: HashMap<Locator, Vec<JobRecord>> = HashMap::new();
        for job in self.core.shared.jobs.state.jobs(None).await? {
            if seen.contains(&job.input) {
                existing.entry(job.input.clone()).or_default().push(job);
            }
        }
        let matches = records.iter().filter_map(|record| existing.get(&record.input));
        let first = matches.clone().next().and_then(|jobs| jobs.first());
        match (on_duplicate, first) {
            (OnDuplicate::Error, Some(job)) => Err(AppError::Duplicate(job.id)),
            (OnDuplicate::Skip, Some(_)) => {
                let skipped = matches.filter_map(|jobs| jobs.first().cloned()).collect();
                records.retain(|record| !existing.contains_key(&record.input));
                Ok(skipped)
            }
            (OnDuplicate::Replace, Some(_)) => {
                let replaced: Vec<JobId> = matches.flatten().map(|job| job.id).collect();
                for id in replaced {
                    self.remove(id, Data::KeepFinished).await?;
                }
                Ok(Vec::new())
            }
            _ => Ok(Vec::new()),
        }
    }
}
