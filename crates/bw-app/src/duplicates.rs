//! What `job.add` does with inputs an existing job already has, or that
//! repeat within one call.

use std::collections::{HashMap, HashSet};

use bw_core::api::add::OnDuplicate;
use bw_core::ids::JobId;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use bw_core::request_rules;
use bw_core::torrent::InfoHashes;

use crate::torrent::{hashes_of, is_same_input};
use crate::{AppError, Data, Engine};

/// What an add that does not repeat inputs (`OnDuplicate::Skip`, `Replace`,
/// or `Error`) makes of one input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Duplicate {
    /// No job has the input and no row before it does.
    Fresh,
    /// A job has it: the first by position, then id. The add skips the row
    /// for it, replaces every job that has it, or refuses the add.
    Existing(Box<JobRecord>),
    /// The row at this position, before this one, has it: the add keeps
    /// that row alone.
    Repeat(usize),
}

/// For each of `inputs`, the position of the first row with the same
/// input when that is an earlier row; torrents are the same when their
/// magnet links share a hash.
fn earlier_rows<'a>(inputs: impl IntoIterator<Item = &'a Locator>) -> Vec<Option<usize>> {
    let mut first: HashMap<&Locator, usize> = HashMap::new();
    let mut torrents: Vec<(InfoHashes, usize)> = Vec::new();
    let rows = inputs.into_iter().enumerate();
    rows.map(|(position, input)| match hashes_of(input) {
        Some(hashes) => earlier_torrent(&mut torrents, hashes, position),
        None => {
            let earlier = *first.entry(input).or_insert(position);
            (earlier != position).then_some(earlier)
        }
    })
    .collect()
}

fn earlier_torrent(
    seen: &mut Vec<(InfoHashes, usize)>,
    hashes: InfoHashes,
    position: usize,
) -> Option<usize> {
    let earlier = seen.iter().find(|(held, _)| held.shares_a_hash(&hashes));
    if let Some((_, earlier)) = earlier {
        return Some(*earlier);
    }
    seen.push((hashes, position));
    None
}

impl Engine {
    /// What an add of `inputs` that does not repeat inputs makes of each,
    /// by the rule `settle_duplicates` applies: links compare without the
    /// login either holds, and only the first row of a link is kept.
    pub async fn duplicates_of(&self, inputs: Vec<Locator>) -> Result<Vec<Duplicate>, AppError> {
        let links = inputs
            .into_iter()
            .map(|input| request_rules::take_login(input).map(|(link, _)| link))
            .collect::<Result<Vec<_>, _>>()
            .map_err(AppError::RequestOption)?;
        let existing = self.jobs_with_inputs(&links).await?;
        let earlier = earlier_rows(&links);
        Ok(links
            .iter()
            .zip(earlier)
            .map(|(link, earlier)| match (earlier, existing.get(link)) {
                (Some(position), _) => Duplicate::Repeat(position),
                (None, Some(jobs)) => Duplicate::Existing(Box::new(jobs[0].clone())),
                (None, None) => Duplicate::Fresh,
            })
            .collect())
    }

    /// The jobs that have each of `inputs`, in the store's order. A
    /// torrent's are found among every job, as a magnet link of one of its
    /// hashes is not the input of a job added with both.
    async fn jobs_with_inputs(
        &self,
        inputs: &[Locator],
    ) -> Result<HashMap<Locator, Vec<JobRecord>>, AppError> {
        let state = &self.core.shared.jobs.state;
        let (torrents, others): (Vec<&Locator>, Vec<&Locator>) =
            inputs.iter().partition(|input| hashes_of(input).is_some());
        let wanted: HashSet<&Locator> = others.iter().copied().collect();
        let others: Vec<Locator> = others.into_iter().cloned().collect();
        let mut existing: HashMap<Locator, Vec<JobRecord>> = HashMap::new();
        for job in state.jobs_with_inputs(&others).await? {
            if wanted.contains(&job.input) {
                existing.entry(job.input.clone()).or_default().push(job);
            }
        }
        if torrents.is_empty() {
            return Ok(existing);
        }
        for job in state.jobs(None).await? {
            for input in torrents.iter().filter(|input| is_same_input(input, &job.input)) {
                existing.entry((*input).clone()).or_default().push(job.clone());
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
