//! Finding the jobs a command's `ids` or `filter` selects.

use std::collections::HashSet;

use bw_app::{Engine, Refused, Skip, Skipped};
use bw_core::api::job::JobState;
use bw_core::api::select::{
    JobFilter, MAX_COMMAND_IDS, MAX_LISTED, RefusedBy, Selection, SkipReason, SkippedJob, Skips,
};
use bw_core::api::{ErrorData, ErrorField, ErrorKind, RpcError};
use bw_core::ids::{JobId, QueueId};
use bw_core::ports::JobRecord;

use crate::errors::{app_error, invalid_params};
use crate::jobs::job_id;
use crate::queues::queue_id;
use crate::request::app_error_within;

pub struct Selected {
    pub ids: Vec<JobId>,
    is_filtered: bool,
}

impl Selected {
    /// The selected jobs. Ids are only parsed: one of no job is the
    /// command's to skip (ARCHITECTURE §9.2).
    pub async fn find(engine: &Engine, selection: &Selection) -> Result<Self, RpcError> {
        match (&selection.ids, &selection.filter) {
            (Some(ids), None) => Ok(Self {
                ids: parsed(ids)?,
                is_filtered: false,
            }),
            (None, Some(filter)) => Ok(Self {
                ids: matching(engine, filter).await?,
                is_filtered: true,
            }),
            _ => Err(invalid_params("give ids or filter, and not both")),
        }
    }

    /// What a result says of the jobs a command skipped: the first
    /// [`MAX_LISTED`] and their count, or nothing for a filter, which
    /// passes over them.
    pub fn skips(&self, skipped: &[Skipped]) -> Skips {
        if self.is_filtered {
            return Skips::default();
        }
        skips(skipped)
    }
}

/// The first [`MAX_LISTED`] jobs a command skipped, and their count.
pub fn skips(skipped: &[Skipped]) -> Skips {
    let listed = skipped.iter().take(MAX_LISTED).map(|skip| SkippedJob {
        id: skip.job.to_string(),
        reason: reason(skip.reason),
        refused: refused(skip.reason),
    });
    Skips {
        skipped_count: count(skipped.len()),
        skipped: listed.collect(),
    }
}

/// A count as the wire carries it.
pub fn count(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

fn reason(skip: Skip) -> SkipReason {
    match skip {
        Skip::Gone => SkipReason::Gone,
        Skip::NotAllowed => SkipReason::NotAllowed,
        Skip::StateChanged => SkipReason::StateChanged,
        Skip::Failed(_) => SkipReason::Failed,
    }
}

fn refused(skip: Skip) -> Option<RefusedBy> {
    match skip {
        Skip::Failed(Refused::Store) => Some(RefusedBy::Store),
        Skip::Failed(Refused::Disk) => Some(RefusedBy::Disk),
        Skip::Failed(Refused::Engine) => Some(RefusedBy::Engine),
        _ => None,
    }
}

/// At most [`MAX_COMMAND_IDS`] ids, all well formed, each once: a repeat
/// is dropped where it repeats, so no job is decided twice.
fn parsed(ids: &[String]) -> Result<Vec<JobId>, RpcError> {
    if ids.len() > MAX_COMMAND_IDS {
        let mut data = ErrorData::of(ErrorKind::InvalidParams);
        data.field = Some(ErrorField::Ids);
        let message = format!("ids must name at most {MAX_COMMAND_IDS} jobs");
        return Err(RpcError::with_data(data, message));
    }
    let mut seen = HashSet::with_capacity(ids.len());
    let mut parsed = Vec::with_capacity(ids.len());
    for id in ids {
        let id = job_id(id)?;
        if seen.insert(id) {
            parsed.push(id);
        }
    }
    Ok(parsed)
}

async fn matching(engine: &Engine, filter: &JobFilter) -> Result<Vec<JobId>, RpcError> {
    let queue = filter.queue.as_deref().map(queue_id).transpose()?;
    if let Some(queue) = queue {
        engine.queue(queue).await.map_err(app_error)?;
    }
    if let Some(category) = &filter.category {
        engine
            .check_category(category)
            .map_err(|error| app_error_within("filter", error))?;
    }
    if *filter == JobFilter::default() {
        return Err(invalid_params("filter needs a state, a queue, or a category"));
    }
    let jobs = engine.jobs().await.map_err(app_error)?;
    let picked = jobs.iter().filter(|job| matches(job, queue, filter));
    Ok(picked.map(|job| job.id).collect())
}

fn matches(job: &JobRecord, queue: Option<QueueId>, filter: &JobFilter) -> bool {
    let is_in_category = filter
        .category
        .as_ref()
        .is_none_or(|category| job.category == *category);
    let is_in_state = filter
        .state
        .is_none_or(|state| JobState::from(job.state) == state);
    queue.is_none_or(|queue| job.queue == queue) && is_in_state && is_in_category
}
