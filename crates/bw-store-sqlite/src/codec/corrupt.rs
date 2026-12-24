//! The error a read fails with when a stored value no longer decodes. It
//! names where the value is stored and why it does not decode, never the
//! value, which can hold a header, a sign-in name, or a file's name
//! (FEATURES F-7.3).

use std::fmt;

use bw_core::ids::JobId;
use rusqlite::Row;
use rusqlite::types::Type;

/// A stored column: its table, its name, and its place in the row a query reads.
#[derive(Clone, Copy, Debug)]
pub struct Column {
    pub table: &'static str,
    pub name: &'static str,
    pub index: usize,
}

impl Column {
    pub const fn new(table: &'static str, name: &'static str, index: usize) -> Self {
        Self { table, name, index }
    }
}

#[derive(Debug)]
struct Corrupt {
    table: &'static str,
    column: &'static str,
    id: Option<JobId>,
    reason: &'static str,
}

impl fmt::Display for Corrupt {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "stored {}.{}", self.table, self.column)?;
        if let Some(id) = self.id {
            write!(formatter, " of job {id}")?;
        }
        write!(formatter, " does not decode: {}", self.reason)
    }
}

impl std::error::Error for Corrupt {}

/// A conversion error for a value of `table.column`, of job `id` where the
/// row has one, that does not decode for `reason`. It takes no value, so
/// none can reach a message; the message names the column, so the error
/// keeps no column index.
pub fn corrupt(
    table: &'static str,
    column: &'static str,
    id: Option<JobId>,
    reason: &'static str,
) -> rusqlite::Error {
    let corrupt = Corrupt {
        table,
        column,
        id,
        reason,
    };
    rusqlite::Error::FromSqlConversionFailure(0, Type::Text, Box::new(corrupt))
}

/// Parses the text of `column` with `parse`.
pub fn parsed<T>(
    row: &Row<'_>,
    column: Column,
    parse: impl FnOnce(&str) -> Option<T>,
) -> rusqlite::Result<T> {
    let text: String = row.get(column.index)?;
    parse(&text).ok_or_else(|| corrupt(column.table, column.name, None, "it does not parse"))
}
