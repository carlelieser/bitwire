use std::collections::{HashMap, HashSet};

use bw_core::api::add::OnDuplicate;
use bw_core::ids::JobId;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use bw_core::request_rules;
use bw_core::torrent::InfoHashes;

use crate::torrent::{TorrentRefusal, hashes_of, is_same_input};
use crate::{AppError, Engine};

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
pub(crate) fn earlier_rows<'a>(inputs: impl IntoIterator<Item = &'a Locator>) -> Vec<Option<usize>> {
    let mut first: HashMap<&Locator, usize> = HashMap::new();
    let mut torrents = SeenTorrents::default();
    let rows = inputs.into_iter().enumerate();
    rows.map(|(position, input)| match hashes_of(input) {
        Some(hashes) => torrents.earlier(hashes, position),
        None => {
            let earlier = *first.entry(input).or_insert(position);
            (earlier != position).then_some(earlier)
        }
    })
    .collect()
}

#[derive(Default)]
struct SeenTorrents {
    v1: HashMap<[u8; 20], usize>,
    v2: HashMap<[u8; 32], usize>,
}

impl SeenTorrents {
    /// The first earlier row that shares a hash with `hashes`; otherwise
    /// `position` becomes the first row of each of its hashes.
    fn earlier(&mut self, hashes: InfoHashes, position: usize) -> Option<usize> {
        let by_v1 = hashes.v1().and_then(|hash| self.v1.get(&hash).copied());
        let by_v2 = hashes.v2().and_then(|hash| self.v2.get(&hash).copied());
        let earlier = by_v1.into_iter().chain(by_v2).min();
        if earlier.is_none() {
            self.v1.extend(hashes.v1().map(|hash| (hash, position)));
            self.v2.extend(hashes.v2().map(|hash| (hash, position)));
        }
        earlier
    }
}

/// Whether two of `jobs`, all found for one input, are of different
/// torrents: their links share no hash, as a link that took one hash from
/// each of two torrents finds both.
fn are_two_torrents(jobs: &[JobRecord]) -> bool {
    let hashes: Vec<InfoHashes> = jobs
        .iter()
        .filter_map(|job| hashes_of(&job.source.input))
        .collect();
    let is_apart = |one: &InfoHashes| hashes.iter().any(|other| !one.shares_a_hash(other));
    hashes.iter().any(is_apart)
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

    /// Removes every job that has the input of one of `records`, but for a
    /// row whose input a job in `answered` has: that row is left out and
    /// skipped for it. Returns the jobs skipped for.
    async fn replace_existing(
        &self,
        records: &mut Vec<JobRecord>,
        existing: &HashMap<Locator, Vec<JobRecord>>,
        answered: &HashSet<JobId>,
    ) -> Result<Vec<JobRecord>, AppError> {
        let held = |record: &JobRecord| {
            let jobs = existing.get(&record.source.input)?;
            jobs.iter().find(|job| answered.contains(&job.id)).cloned()
        };
        let skipped: Vec<JobRecord> = records.iter().filter_map(held).collect();
        records.retain(|record| held(record).is_none());
        let replaced = records
            .iter()
            .filter_map(|record| existing.get(&record.source.input));
        let replaced: Vec<JobId> = replaced.flatten().map(|job| job.id).collect();
        for id in replaced {
            self.remove_for_good(id).await?;
        }
        Ok(skipped)
    }

    /// The jobs that have each of `inputs`, in the store's order. A
    /// torrent's are found by the store's index of hashes, as a magnet link
    /// of one of its hashes is not the input of a job added with both; a
    /// link whose hashes find jobs of two torrents is refused, so no add
    /// skips for or replaces both.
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
            if wanted.contains(&job.source.input) {
                existing.entry(job.source.input.clone()).or_default().push(job);
            }
        }
        if torrents.is_empty() {
            return Ok(existing);
        }
        let hashes: Vec<InfoHashes> = torrents.iter().filter_map(|input| hashes_of(input)).collect();
        for job in state.jobs_sharing_hashes(&hashes).await? {
            for input in torrents
                .iter()
                .filter(|input| is_same_input(input, &job.source.input))
            {
                existing.entry((*input).clone()).or_default().push(job.clone());
            }
        }
        if existing.values().any(|jobs| are_two_torrents(jobs)) {
            return Err(AppError::Torrent(TorrentRefusal::TwoTorrents));
        }
        Ok(existing)
    }

    /// Drops repeats within `records`, then refuses, skips, or replaces
    /// those an existing job has; returns the jobs skipped for. `replace`
    /// never takes a job in `answered`, which the same call answers as the
    /// same add: a row with its input is skipped for it.
    pub(crate) async fn settle_duplicates(
        &self,
        records: &mut Vec<JobRecord>,
        on_duplicate: OnDuplicate,
        answered: &HashSet<JobId>,
    ) -> Result<Vec<JobRecord>, AppError> {
        let mut earlier = earlier_rows(records.iter().map(|record| &record.source.input)).into_iter();
        records.retain(|_| earlier.next().is_some_and(|row| row.is_none()));
        let inputs: Vec<Locator> = records.iter().map(|record| record.source.input.clone()).collect();
        let existing = self.jobs_with_inputs(&inputs).await?;
        let matches = records
            .iter()
            .filter_map(|record| existing.get(&record.source.input));
        let first = matches.clone().next().and_then(|jobs| jobs.first());
        match (on_duplicate, first) {
            (OnDuplicate::Error, Some(job)) => Err(AppError::Duplicate(job.id)),
            (OnDuplicate::Skip, Some(_)) => {
                let skipped = matches.filter_map(|jobs| jobs.first().cloned()).collect();
                records.retain(|record| !existing.contains_key(&record.source.input));
                Ok(skipped)
            }
            (OnDuplicate::Replace, Some(_)) => self.replace_existing(records, &existing, answered).await,
            _ => Ok(Vec::new()),
        }
    }
}
