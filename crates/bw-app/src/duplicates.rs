//! What `job.add` does with inputs an existing job already has, or that
//! repeat within one call.

use std::collections::{HashMap, HashSet};

use bw_core::api::add::OnDuplicate;
use bw_core::ids::JobId;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;

use crate::{AppError, Data, Engine};

/// For each of `inputs`, the position of the first row with the same
/// input when that is an earlier row.
fn earlier_rows<'a>(inputs: impl IntoIterator<Item = &'a Locator>) -> Vec<Option<usize>> {
    let mut first: HashMap<&Locator, usize> = HashMap::new();
    let rows = inputs.into_iter().enumerate();
    rows.map(|(position, input)| {
        let earlier = *first.entry(input).or_insert(position);
        (earlier != position).then_some(earlier)
    })
    .collect()
}

impl Engine {
    /// The jobs that have each of `inputs`, in the store's order.
    async fn jobs_with_inputs(
        &self,
        inputs: &[Locator],
    ) -> Result<HashMap<Locator, Vec<JobRecord>>, AppError> {
        let wanted: HashSet<&Locator> = inputs.iter().collect();
        let mut existing: HashMap<Locator, Vec<JobRecord>> = HashMap::new();
        for job in self.core.shared.jobs.state.jobs_with_inputs(inputs).await? {
            if wanted.contains(&job.input) {
                existing.entry(job.input.clone()).or_default().push(job);
            }
        }
        Ok(existing)
    }

    /// Drops repeats within `records`, then refuses, skips, or replaces
    /// those an existing job has; returns the jobs skipped for.
    pub(crate) async fn settle_duplicates(
        &self,
        records: &mut Vec<JobRecord>,
        on_duplicate: OnDuplicate,
    ) -> Result<Vec<JobRecord>, AppError> {
        let mut earlier = earlier_rows(records.iter().map(|record| &record.input)).into_iter();
        records.retain(|_| earlier.next().is_some_and(|row| row.is_none()));
        let inputs: Vec<Locator> = records.iter().map(|record| record.input.clone()).collect();
        let existing = self.jobs_with_inputs(&inputs).await?;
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
