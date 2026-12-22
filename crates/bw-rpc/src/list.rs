//! `job.list`: jobs oldest first, a page at a time.

use std::collections::HashSet;

use bw_app::Engine;
use bw_core::api::job::{DEFAULT_PAGE, JobView, ListParams, ListResult, MAX_PAGE};
use serde_json::Value;

use crate::jobs::{app_error, invalid_params, job_id, job_view};
use crate::{Outcome, parse, reply};

pub async fn list(engine: &Engine, params: Value) -> Outcome {
    let params: ListParams = parse(params)?;
    let limit = params.limit.unwrap_or(DEFAULT_PAGE);
    if !(1..=MAX_PAGE).contains(&limit) {
        return Err(invalid_params(format!("limit must be 1 to {MAX_PAGE}")));
    }
    let after = params.cursor.as_deref().map(job_id).transpose()?;
    let matches = match params.query.as_deref() {
        Some(query) => Some(
            engine
                .search(query)
                .await
                .map_err(app_error)?
                .into_iter()
                .collect::<HashSet<_>>(),
        ),
        None => None,
    };
    let mut jobs = engine.jobs().await.map_err(app_error)?;
    jobs.sort_by_key(|job| job.id);
    let mut page: Vec<JobView> = jobs
        .iter()
        .filter(|job| after.is_none_or(|cursor| job.id > cursor))
        .filter(|job| matches.as_ref().is_none_or(|ids| ids.contains(&job.id)))
        .take(limit as usize + 1)
        .map(|job| job_view(engine, job))
        .collect();
    let has_more = page.len() > limit as usize;
    page.truncate(limit as usize);
    let next_cursor = has_more.then(|| page.last().map(|job| job.id.clone())).flatten();
    reply(&ListResult {
        jobs: page,
        next_cursor,
    })
}
