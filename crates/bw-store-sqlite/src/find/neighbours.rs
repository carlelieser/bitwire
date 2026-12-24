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

#[cfg(test)]
mod tests {
    use rusqlite::types::Value;

    use super::{AFTER, BEFORE};
    use crate::SqliteStore;
    use crate::find::plan_tests::plan;

    /// Each probe is one search of the primary key: no scan of the ids and
    /// no sort, so a job costs two index probes however many jobs there are.
    #[test]
    fn each_probe_searches_the_primary_key_and_scans_nothing() {
        let store = SqliteStore::in_memory().expect("open");
        let connection = store.connection.lock().expect("connection");
        let id = Value::from("01HF8Q2K3M0000000000000001".to_owned());

        for sql in [BEFORE, AFTER] {
            let lines = plan(&connection, sql, vec![id.clone()]);

            let details: Vec<&str> = lines.iter().map(|(detail, _)| detail.as_str()).collect();
            assert_eq!(details.len(), 1, "{sql}: {details:?}");
            assert!(
                details[0].starts_with("SEARCH jobs USING INDEX sqlite_autoindex_jobs_1")
                    || details[0].starts_with("SEARCH jobs USING PRIMARY KEY"),
                "{sql}: {details:?}"
            );
        }
    }
}
