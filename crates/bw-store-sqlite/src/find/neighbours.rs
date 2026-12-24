//! How much of a job id tells it apart from every other job: its two
//! neighbours in the primary key's order, one probe each, never a walk.

use bw_core::id_prefix::distinguishing_length;
use bw_core::ids::JobId;
use rusqlite::{Connection, OptionalExtension};

const BEFORE: &str = "SELECT id FROM jobs WHERE id < ?1 ORDER BY id DESC LIMIT 1";
const AFTER: &str = "SELECT id FROM jobs WHERE id > ?1 ORDER BY id LIMIT 1";

pub fn id_prefix_lengths(connection: &Connection, ids: &[JobId]) -> rusqlite::Result<Vec<usize>> {
    ids.iter().map(|id| length(connection, &id.to_string())).collect()
}

fn length(connection: &Connection, id: &str) -> rusqlite::Result<usize> {
    let before = neighbour(connection, BEFORE, id)?;
    let after = neighbour(connection, AFTER, id)?;
    Ok(distinguishing_length(id, [before.as_deref(), after.as_deref()]))
}

fn neighbour(connection: &Connection, sql: &str, id: &str) -> rusqlite::Result<Option<String>> {
    connection
        .prepare_cached(sql)?
        .query_row([id], |row| row.get(0))
        .optional()
}
