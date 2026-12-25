//! A [`JobOrder`] in SQL: each sort's column, then id, both in its
//! direction, and where a page after a cursor starts. Every column is in
//! an index that ends in id (schema v18); a page read by sorting writes
//! each as `+column`, so SQLite cannot walk that index instead.

use bw_core::job::JobState;
use bw_core::ports::{Direction, JobCursor, JobMatch, JobOrder, SizeRange, SortBy, SortKey, TimeRange};
use bw_core::time::Timestamp;
use rusqlite::Row;
use rusqlite::types::Value;

use crate::codec::{Column, corrupt, from_sql_int, to_sql_int};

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
        SortBy::Position => "position",
    }
}

/// Whether a page is read in its order from the order's index, or read
/// from the filters' own indexes and sorted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reading {
    #[default]
    Indexed,
    Sorted,
}

impl Reading {
    fn column(self, by: SortBy) -> String {
        self.written(column(by))
    }

    fn written(self, column: &str) -> String {
        match self {
            Self::Indexed => column.to_owned(),
            Self::Sorted => format!("+{column}"),
        }
    }
}

pub fn keyword(direction: Direction) -> &'static str {
    match direction {
        Direction::Ascending => "ASC",
        Direction::Descending => "DESC",
    }
}

pub fn order_by(order: JobOrder, reading: Reading) -> String {
    let direction = keyword(order.direction);
    let id = reading.written("id");
    if order.by == SortBy::Id {
        return format!("ORDER BY {id} {direction}");
    }
    format!(
        "ORDER BY {} {direction}, {id} {direction}",
        reading.column(order.by)
    )
}

/// How a read of the filters' own index, sorting what it keeps, writes the
/// cursor: plainly where the order's column is one that index can hold
/// (id after equalities, or a column the filter tests), so it starts at the
/// cursor; as `+column` otherwise, so it cannot swap the filters' index for
/// one it would walk from the start.
pub fn seeking(order: JobOrder, filter: &JobMatch) -> Reading {
    let is_tested = match order.by {
        SortBy::Id => true,
        SortBy::Added => filter.added != TimeRange::default(),
        SortBy::Size => filter.size != SizeRange::default(),
        _ => false,
    };
    if is_tested {
        Reading::Indexed
    } else {
        Reading::Sorted
    }
}

/// Only jobs past `cursor`, whose key is of `order.by`.
pub fn after(order: JobOrder, cursor: &JobCursor, reading: Reading) -> (String, Vec<Value>) {
    let past = match order.direction {
        Direction::Ascending => ">",
        Direction::Descending => "<",
    };
    let id = Value::from(cursor.id.to_string());
    let written_id = reading.written("id");
    let Some(key) = value(&cursor.key) else {
        return (format!("{written_id} {past} ?"), vec![id]);
    };
    let clause = format!("({}, {written_id}) {past} (?, ?)", reading.column(order.by));
    (clause, vec![key, id])
}

/// A job's place in an order, as its index holds it: its key and id.
pub type Edge = (Value, Value);

/// Only jobs up to and with the one at `edge` in `order`.
pub fn through(order: JobOrder, edge: Edge) -> (String, Vec<Value>) {
    let within = match order.direction {
        Direction::Ascending => "<=",
        Direction::Descending => ">=",
    };
    compared(order, within, edge)
}

/// Only jobs past the one at `edge` in `order`.
pub fn beyond(order: JobOrder, edge: Edge) -> (String, Vec<Value>) {
    let past = match order.direction {
        Direction::Ascending => ">",
        Direction::Descending => "<",
    };
    compared(order, past, edge)
}

fn compared(order: JobOrder, operator: &str, (key, id): Edge) -> (String, Vec<Value>) {
    if order.by == SortBy::Id {
        return (format!("id {operator} ?"), vec![id]);
    }
    let clause = format!("({}, id) {operator} (?, ?)", column(order.by));
    (clause, vec![key, id])
}

/// The key a job sorted at by `by`, as the store keeps it, from column
/// `at` of its row.
pub fn key(by: SortBy, row: &Row<'_>, at: usize) -> rusqlite::Result<SortKey> {
    Ok(match by {
        SortBy::Id => SortKey::Id,
        SortBy::Added => SortKey::Added(Timestamp(row.get(at)?)),
        SortBy::Name => SortKey::Name(row.get(at)?),
        SortBy::Size => SortKey::Size(
            Some(row.get::<_, i64>(at)?)
                .filter(|&size| size >= 0)
                .map(from_sql_int),
        ),
        SortBy::State => {
            // A state that names none ranks NULL in the generated column.
            let rank: Option<u8> = row.get(at)?;
            let state = rank
                .and_then(JobState::from_rank)
                .ok_or_else(|| corrupt(Column::new("jobs", "state", at), None, "it ranks no state"))?;
            SortKey::State(state)
        }
        SortBy::Checksum => SortKey::Checksum(row.get(at)?),
        SortBy::Position => SortKey::Position(row.get(at)?),
    })
}

fn value(key: &SortKey) -> Option<Value> {
    match key {
        SortKey::Id => None,
        SortKey::Added(at) => Some(Value::Integer(at.0)),
        SortKey::Name(name) => Some(Value::Text(name.clone())),
        SortKey::Size(size) => Some(Value::Integer(size.map_or(-1, to_sql_int))),
        SortKey::State(state) => Some(Value::Integer(i64::from(state.rank()))),
        SortKey::Checksum(rank) => Some(Value::Integer(i64::from(*rank))),
        SortKey::Position(position) => Some(Value::Integer(*position)),
    }
}
