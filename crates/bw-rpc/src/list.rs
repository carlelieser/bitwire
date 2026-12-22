//! `job.list`: jobs oldest first or in a sort, a page at a time, and the
//! ones its search and filters match, with their total on the first page
//! (FEATURES F-3.4, §5 "Sorting and order").

use bw_app::Engine;
use bw_core::api::job::{DEFAULT_PAGE, ListParams, ListResult, ListSort, MAX_PAGE, SortDirection, SortField};
use bw_core::api::{ErrorData, ErrorField, ErrorKind, RpcError};
use bw_core::ports::{Direction, JobMatch, JobOrder, JobQuery, SizeRange, SortBy, TimeRange};
use bw_core::search::{QueryLimit, SearchText};
use bw_core::time::Timestamp;
use serde_json::Value;

use crate::cursor;
use crate::errors::{app_error, invalid_params};
use crate::jobs::job_view;
use crate::queues::queue_id;
use crate::{Outcome, parse, reply};

pub async fn list(engine: &Engine, params: Value) -> Outcome {
    let params: ListParams = parse(params)?;
    let limit = page_limit(params.limit)?;
    let order = params.sort.map(job_order).unwrap_or_default();
    let after = params
        .cursor
        .as_deref()
        .map(|text| cursor::decode(text, order))
        .transpose()?;
    let filter = job_match(engine, params).await?;
    let total = match after {
        None => Some(engine.count_jobs(&filter).await.map_err(app_error)?),
        Some(_) => None,
    };
    let query = JobQuery {
        filter,
        order,
        after,
        limit: limit + 1,
    };
    let jobs = engine.find_jobs(&query).await.map_err(app_error)?;
    let has_more = jobs.len() > limit;
    let page = &jobs[..jobs.len().min(limit)];
    let next_cursor = has_more
        .then(|| page.last().map(|job| cursor::encode(job, order)))
        .flatten();
    reply(&ListResult {
        jobs: page.iter().map(|job| job_view(engine, job)).collect(),
        next_cursor,
        total,
    })
}

fn job_order(sort: ListSort) -> JobOrder {
    let by = match sort.by {
        SortField::Added => SortBy::Added,
        SortField::Name => SortBy::Name,
        SortField::Size => SortBy::Size,
        SortField::State => SortBy::State,
        SortField::Checksum => SortBy::Checksum,
    };
    let direction = match sort.direction {
        SortDirection::Ascending => Direction::Ascending,
        SortDirection::Descending => Direction::Descending,
    };
    JobOrder { by, direction }
}

fn page_limit(limit: Option<u32>) -> Result<usize, RpcError> {
    let limit = limit.unwrap_or(DEFAULT_PAGE);
    if !(1..=MAX_PAGE).contains(&limit) {
        return Err(invalid_params(format!("limit must be 1 to {MAX_PAGE}")));
    }
    Ok(limit as usize)
}

/// The filters of `params`; a queue and a category must exist, as in a
/// command's filter.
async fn job_match(engine: &Engine, params: ListParams) -> Result<JobMatch, RpcError> {
    if params.states.as_ref().is_some_and(Vec::is_empty) {
        return Err(invalid_params("states must name at least one state"));
    }
    let text = params.query.as_deref().map(search_text).transpose()?;
    let states = params.states.unwrap_or_default();
    let queue = params.queue.as_deref().map(queue_id).transpose()?;
    if let Some(queue) = queue {
        engine.queue(queue).await.map_err(app_error)?;
    }
    if let Some(category) = &params.category {
        engine.check_category(category).map_err(app_error)?;
    }
    Ok(JobMatch {
        text,
        states,
        queue,
        added: TimeRange {
            since: params.added_since.map(Timestamp),
            before: params.added_before.map(Timestamp),
        },
        size: SizeRange {
            min: params.min_size,
            max: params.max_size,
        },
        category: params.category,
    })
}

/// The query's words; a query past a limit is refused with the limit, so
/// one search cannot hold the store for long.
fn search_text(query: &str) -> Result<SearchText, RpcError> {
    SearchText::parse(query).map_err(|limit| {
        let message = match limit {
            QueryLimit::TooLong { max_bytes } => format!("query is longer than {max_bytes} bytes"),
            QueryLimit::TooManyWords { max } => format!("query has more than {max} words"),
        };
        let mut data = ErrorData::of(ErrorKind::InvalidParams);
        data.field = Some(ErrorField::Query);
        data.query_limit = Some(limit);
        RpcError::with_data(data, message)
    })
}
