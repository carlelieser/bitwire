//! A job's last probe response, kept apart from its row so that reading
//! jobs never loads it.

use bw_core::ids::JobId;
use bw_core::response::ProbeResponse;
use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::codec::{Column, corrupt};

pub fn put(transaction: &Transaction<'_>, job: JobId, response: &ProbeResponse) -> rusqlite::Result<usize> {
    let text = serde_json::to_string(response).expect("a response serializes");
    transaction.execute(
        "INSERT INTO job_responses (job_id, response) VALUES (?1, ?2)
         ON CONFLICT (job_id) DO UPDATE SET response = excluded.response",
        params![job.to_string(), text],
    )
}

pub fn delete(transaction: &Transaction<'_>, job: JobId) -> rusqlite::Result<usize> {
    transaction.execute("DELETE FROM job_responses WHERE job_id = ?1", [job.to_string()])
}

pub fn get(connection: &Connection, job: JobId) -> rusqlite::Result<Option<ProbeResponse>> {
    let text: Option<String> = connection
        .query_row(
            "SELECT response FROM job_responses WHERE job_id = ?1",
            [job.to_string()],
            |row| row.get(0),
        )
        .optional()?;
    text.map(|text| {
        serde_json::from_str(&text).map_err(|_| {
            corrupt(
                Column::new("job_responses", "response", 0),
                Some(job),
                "it is not a response",
            )
        })
    })
    .transpose()
}
