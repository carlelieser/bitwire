//! `job.list`'s cursor. In the default order it is the last job's id;
//! sorted, it is `<by>.<direction>.<id>.<key>`, the key being what the
//! last job sorted at, so the next page starts where the last ended even
//! if that job changed or went. A cursor of another order, or a malformed
//! one, is refused with `data.field` `cursor` rather than read as this one.

use bw_core::api::{ErrorData, ErrorField, ErrorKind, RpcError};
use bw_core::job::JobState;
use bw_core::ports::{Direction, JobCursor, JobOrder, SortBy, SortKey};
use bw_core::time::Timestamp;

use crate::jobs::job_id;

/// The cursor of a page that ends at `last`, whose key is of `order.by`.
pub fn encode(last: &JobCursor, order: JobOrder) -> String {
    let key = match &last.key {
        SortKey::Id => return last.id.to_string(),
        SortKey::Added(at) => at.0.to_string(),
        SortKey::Name(name) => name.clone(),
        SortKey::Size(size) => size.map(|size| size.to_string()).unwrap_or_default(),
        SortKey::State(state) => state.name().to_owned(),
        SortKey::Checksum(rank) => rank.to_string(),
        SortKey::Position(position) => position.to_string(),
    };
    format!("{}.{}.{key}", prefix(order), last.id)
}

/// The cursor `text` names in `order`. Its key is of `order.by` and its
/// direction `order.direction`, so the store never finds it of another
/// order; text of another order is refused here instead.
pub fn decode(text: &str, order: JobOrder) -> Result<JobCursor, RpcError> {
    let sorted: Vec<&str> = text.splitn(4, '.').collect();
    let [by, direction, id, key] = sorted[..] else {
        return default_order(text, order);
    };
    if format!("{by}.{direction}") != prefix(order) {
        return Err(refused("cursor is from a list in another order"));
    }
    let foreign = || refused("cursor is not one job.list sent");
    let key = sort_key(order.by, key).ok_or_else(foreign)?;
    let id = job_id(id).map_err(|_| foreign())?;
    Ok(JobCursor {
        id,
        key,
        direction: order.direction,
    })
}

fn default_order(text: &str, order: JobOrder) -> Result<JobCursor, RpcError> {
    if order != JobOrder::default() {
        return Err(refused("cursor is from a list in another order"));
    }
    let id = job_id(text).map_err(|_| refused("cursor is not one job.list sent"))?;
    Ok(JobCursor {
        id,
        key: SortKey::Id,
        direction: Direction::Ascending,
    })
}

fn prefix(order: JobOrder) -> String {
    let by = match order.by {
        SortBy::Id => "id",
        SortBy::Added => "added",
        SortBy::Name => "name",
        SortBy::Size => "size",
        SortBy::State => "state",
        SortBy::Checksum => "checksum",
        SortBy::Position => "position",
    };
    let direction = match order.direction {
        Direction::Ascending => "asc",
        Direction::Descending => "desc",
    };
    format!("{by}.{direction}")
}

fn sort_key(by: SortBy, key: &str) -> Option<SortKey> {
    match by {
        SortBy::Id => None,
        SortBy::Added => key.parse().ok().map(|at| SortKey::Added(Timestamp(at))),
        SortBy::Name => Some(SortKey::Name(key.to_owned())),
        SortBy::Size if key.is_empty() => Some(SortKey::Size(None)),
        SortBy::Size => key.parse().ok().map(|size| SortKey::Size(Some(size))),
        SortBy::State => state(key).map(SortKey::State),
        SortBy::Checksum => key.parse().ok().filter(|rank| *rank <= 3).map(SortKey::Checksum),
        SortBy::Position => key.parse().ok().map(SortKey::Position),
    }
}

fn state(name: &str) -> Option<JobState> {
    serde_json::from_value(serde_json::Value::String(name.to_owned())).ok()
}

fn refused(message: &str) -> RpcError {
    let mut data = ErrorData::of(ErrorKind::InvalidParams);
    data.field = Some(ErrorField::Cursor);
    RpcError::with_data(data, message)
}
