//! The index holds the words `bw_core::search` gives, so SQLite's own
//! Unicode tables decide nothing.

use bw_core::locator::Locator;
use bw_core::search::{job_words, sort_name};
use rusqlite::Connection;
use rusqlite::functions::{Context, FunctionFlags};

pub fn register(connection: &Connection) -> rusqlite::Result<()> {
    let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
    connection.create_scalar_function("bw_search_words", 2, flags, indexed_words)?;
    connection.create_scalar_function("bw_sort_name", 1, flags, |context| {
        Ok(sort_name(&context.get::<String>(0)?))
    })
}

fn indexed_words(context: &mut Context<'_>) -> rusqlite::Result<String> {
    let name: String = context.get(0)?;
    let input: String = context.get(1)?;
    // A fixed text: the link is a job's, and SQLite returns this as the
    // statement's error.
    let locator = Locator::parse(&input).map_err(|_| {
        rusqlite::Error::UserFunctionError("stored jobs.input does not decode: it is not a locator".into())
    })?;
    Ok(job_words(&name, &locator).join(" "))
}

/// A contentless index only marks a deleted row, and FTS5's
/// `secure-delete` leaves its words until such a merge.
pub fn merge(connection: &Connection) -> rusqlite::Result<()> {
    connection
        .execute("INSERT INTO jobs_fts (jobs_fts) VALUES ('optimize')", [])
        .map(drop)
}
