//! A [`JobOrder`] in SQL: each sort's column, then id, both in its
//! direction, and where a page after a cursor starts. Every column is in
//! an index that ends in id (schema v16).

use bw_core::ports::{Direction, JobCursor, JobOrder, SortBy, SortKey};
use rusqlite::types::Value;

use crate::codec::to_sql_int;

/// The column jobs sort by; an unknown size is -1 in `size_key`, and a
/// state its rank in `state_rank`.
pub fn column(by: SortBy) -> &'static str {
    match by {
        SortBy::Id => "id",
        SortBy::Added => "created_at",
        SortBy::Name => "name_key",
        SortBy::Size => "size_key",
        SortBy::State => "state_rank",
        SortBy::Checksum => "checksum_key",
    }
}

pub fn keyword(direction: Direction) -> &'static str {
    match direction {
        Direction::Ascending => "ASC",
        Direction::Descending => "DESC",
    }
}

pub fn order_by(order: JobOrder) -> String {
    let direction = keyword(order.direction);
    if order.by == SortBy::Id {
        return format!("ORDER BY id {direction}");
    }
    format!("ORDER BY {} {direction}, id {direction}", column(order.by))
}

/// Only jobs past `cursor`, whose key is of `order.by`.
pub fn after(order: JobOrder, cursor: &JobCursor) -> (String, Vec<Value>) {
    let past = match order.direction {
        Direction::Ascending => ">",
        Direction::Descending => "<",
    };
    let id = Value::from(cursor.id.to_string());
    let Some(key) = value(&cursor.key) else {
        return (format!("id {past} ?"), vec![id]);
    };
    let clause = format!("({}, id) {past} (?, ?)", column(order.by));
    (clause, vec![key, id])
}

fn value(key: &SortKey) -> Option<Value> {
    match key {
        SortKey::Id => None,
        SortKey::Added(at) => Some(Value::Integer(at.0)),
        SortKey::Name(name) => Some(Value::Text(name.clone())),
        SortKey::Size(size) => Some(Value::Integer(size.map_or(-1, to_sql_int))),
        SortKey::State(state) => Some(Value::Integer(i64::from(state.rank()))),
        SortKey::Checksum(rank) => Some(Value::Integer(i64::from(*rank))),
    }
}
