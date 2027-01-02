//! Sorting: FEATURES §5 "Sorting and order". A page ends early when its views
//! would pass the listing's bytes (ARCHITECTURE §9.2).

use bw_app::Engine;
use bw_core::api::job::{
    DEFAULT_PAGE, JobView, ListFields, ListParams, ListResult, ListSort, MAX_IDS, MAX_PAGE, SortDirection,
    SortField,
};
use bw_core::api::listing::Listing;
use bw_core::api::{ErrorData, ErrorField, ErrorKind, RpcError};
use bw_core::id_prefix::IdPrefix;
use bw_core::ids::JobId;
use bw_core::ports::{
    Direction, JobCursor, JobMatch, JobOrder, JobQuery, JobRecord, SizeRange, SortBy, TimeRange,
};
use bw_core::search::{QueryLimit, SearchText};
use bw_core::time::Timestamp;
use serde_json::Value;

use crate::cursor;
use crate::errors::{app_error, invalid_params};
use crate::jobs::job_view;
use crate::queues::queue_id;
use crate::{Outcome, parse, reply};

pub async fn list(engine: &Engine, params: Value, listing: Listing) -> Outcome {
    let params: ListParams = parse(params)?;
    let limit = page_limit(params.limit)?;
    let order = params.sort.map(job_order).unwrap_or_default();
    let after = params
        .cursor
        .as_deref()
        .map(|text| cursor::decode(text, order))
        .transpose()?;
    let fields = params.fields;
    let requested_ids = params.ids.clone().unwrap_or_default();
    let filter = job_match(engine, params).await?;
    let query = JobQuery {
        filter,
        order,
        after,
        limit,
    };
    if fields == Some(ListFields::Ids) {
        return reply(&ids_page(engine, &query, &requested_ids).await?);
    }
    let shown = Shown {
        listing,
        has_prefix: fields == Some(ListFields::WithPrefix),
        requested_ids,
    };
    jobs_page(engine, query, shown).await
}

struct Shown {
    listing: Listing,
    has_prefix: bool,
    requested_ids: Vec<String>,
}

async fn views_of(engine: &Engine, jobs: &[JobRecord], has_prefix: bool) -> Result<Vec<JobView>, RpcError> {
    let mut views: Vec<JobView> = jobs.iter().map(|job| job_view(engine, job)).collect();
    if has_prefix {
        let ids: Vec<JobId> = jobs.iter().map(|job| job.id).collect();
        let lengths = engine.id_prefix_lengths(&ids).await.map_err(app_error)?;
        for (view, length) in views.iter_mut().zip(lengths) {
            view.id_prefix_length = Some(u32::try_from(length).expect("an id is 26 characters"));
        }
    }
    Ok(views)
}

/// A page cut short is read again for as many jobs as fitted, so its cursor is
/// the store's own; the jobs may have changed in between, so it is measured
/// again, and each read asks for fewer. A page lists at least one job, which a
/// view's bound lets a message hold.
async fn jobs_page(engine: &Engine, mut query: JobQuery, shown: Shown) -> Outcome {
    loop {
        let page = engine.list_jobs(&query).await.map_err(app_error)?;
        let views = views_of(engine, &page.items, shown.has_prefix).await?;
        let mut listed = shown.listing.first(&views).map_err(encoding)?;
        if listed.len() < page.items.len() && query.limit > 1 {
            query.limit = listed.len().max(1);
            continue;
        }
        if listed.is_empty() {
            listed = views
                .iter()
                .map(serde_json::to_value)
                .collect::<Result<_, _>>()
                .map_err(encoding)?;
        }
        let next = next_cursor(page.next.as_ref(), &query);
        let listed_ids: Vec<String> = listed
            .iter()
            .filter_map(|value| value.get("id").and_then(Value::as_str).map(str::to_owned))
            .collect();
        let unlisted = unlisted(&shown.requested_ids, next.is_some(), &listed_ids);
        let result = ListResult {
            jobs: Vec::new(),
            ids: None,
            next_cursor: next,
            total: page.total,
            unlisted,
        };
        let mut result = reply(&result)?;
        result["jobs"] = Value::Array(listed);
        return Ok(result);
    }
}

fn encoding(error: serde_json::Error) -> RpcError {
    RpcError::new(
        ErrorKind::Internal,
        format!("a job's view could not be encoded: {error}"),
    )
}

async fn ids_page(
    engine: &Engine,
    query: &JobQuery,
    requested_ids: &[String],
) -> Result<ListResult, RpcError> {
    let page = engine.list_job_ids(query).await.map_err(app_error)?;
    let ids: Vec<String> = page.items.iter().map(|cursor| cursor.id.to_string()).collect();
    let next = next_cursor(page.next.as_ref(), query);
    let unlisted = unlisted(requested_ids, next.is_some(), &ids);
    Ok(ListResult {
        jobs: Vec::new(),
        ids: Some(ids),
        next_cursor: next,
        total: page.total,
        unlisted,
    })
}

/// The requested ids this page did not list, only when the page is cut
/// short (`nextCursor` present). A request without `ids`, and a whole
/// page, carry no `unlisted`.
fn unlisted(requested: &[String], cut: bool, listed: &[String]) -> Option<Vec<String>> {
    if !cut || requested.is_empty() {
        return None;
    }
    let unlisted: Vec<String> = requested
        .iter()
        .filter(|id| !listed.contains(id))
        .cloned()
        .collect();
    if unlisted.is_empty() { None } else { Some(unlisted) }
}

fn next_cursor(next: Option<&JobCursor>, query: &JobQuery) -> Option<String> {
    next.map(|next| cursor::encode(next, query.order))
}

fn job_order(sort: ListSort) -> JobOrder {
    let by = match sort.by {
        SortField::Added => SortBy::Added,
        SortField::Name => SortBy::Name,
        SortField::Size => SortBy::Size,
        SortField::State => SortBy::State,
        SortField::Checksum => SortBy::Checksum,
        SortField::Position => SortBy::Position,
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

/// A queue and a category must exist, as in a command's filter.
async fn job_match(engine: &Engine, params: ListParams) -> Result<JobMatch, RpcError> {
    if params.states.as_ref().is_some_and(Vec::is_empty) {
        return Err(invalid_params("states must name at least one state"));
    }
    let text = params.query.as_deref().map(search_text).transpose()?;
    let states = params.states.unwrap_or_default();
    let ids = params
        .ids
        .as_deref()
        .map(job_ids)
        .transpose()?
        .unwrap_or_default();
    let id_prefix = params.id_prefix.as_deref().map(id_prefix).transpose()?;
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
        ids,
        id_prefix,
    })
}

fn id_prefix(text: &str) -> Result<IdPrefix, RpcError> {
    IdPrefix::parse(text).map_err(|refused| {
        let mut data = ErrorData::of(ErrorKind::InvalidParams);
        data.field = Some(ErrorField::IdPrefix);
        RpcError::with_data(data, refused.to_string())
    })
}

/// Capped at [`MAX_IDS`] so a client re-checks a few jobs at a time.
fn job_ids(texts: &[String]) -> Result<Vec<JobId>, RpcError> {
    let refused = |message: String| {
        let mut data = ErrorData::of(ErrorKind::InvalidParams);
        data.field = Some(ErrorField::Ids);
        RpcError::with_data(data, message)
    };
    if !(1..=MAX_IDS).contains(&texts.len()) {
        return Err(refused(format!("ids must name 1 to {MAX_IDS} jobs")));
    }
    let parsed = texts.iter().map(|text| {
        text.parse()
            .map_err(|_| refused(format!("{text:?} is not a job id")))
    });
    parsed.collect()
}

/// A query past a limit is refused, so one search cannot hold the store for long.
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
