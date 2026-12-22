//! `job.list`: jobs oldest first, a page at a time, and the ones its
//! search matches (FEATURES F-3.4).

use bw_app::Engine;
use bw_core::api::RpcError;
use bw_core::api::job::{DEFAULT_PAGE, JobView, ListParams, ListResult, MAX_PAGE};
use bw_core::ports::{JobMatch, JobQuery};
use serde_json::Value;

use crate::jobs::{app_error, invalid_params, job_id, job_view};
use crate::{Outcome, parse, reply};

pub async fn list(engine: &Engine, params: Value) -> Outcome {
    let params: ListParams = parse(params)?;
    let limit = page_limit(params.limit)?;
    let query = JobQuery {
        after: params.cursor.as_deref().map(job_id).transpose()?,
        filter: JobMatch {
            text: params.query,
            ..JobMatch::default()
        },
        limit: limit + 1,
    };
    let jobs = engine.find_jobs(&query).await.map_err(app_error)?;
    let has_more = jobs.len() > limit;
    let page: Vec<JobView> = jobs.iter().take(limit).map(|job| job_view(engine, job)).collect();
    let next_cursor = has_more.then(|| page.last().map(|job| job.id.clone())).flatten();
    reply(&ListResult {
        jobs: page,
        next_cursor,
    })
}

fn page_limit(limit: Option<u32>) -> Result<usize, RpcError> {
    let limit = limit.unwrap_or(DEFAULT_PAGE);
    if !(1..=MAX_PAGE).contains(&limit) {
        return Err(invalid_params(format!("limit must be 1 to {MAX_PAGE}")));
    }
    Ok(limit as usize)
}
