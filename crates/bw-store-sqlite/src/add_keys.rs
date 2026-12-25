//! The add keys jobs hold (schema v25), in their own columns of `jobs`,
//! which only the add's own write sets.

use std::collections::BTreeSet;

use bw_core::add_key::{AddKey, Fingerprint, HeldKey};
use bw_core::ids::JobId;
use rusqlite::{Connection, Row, Transaction, params};

use crate::codec::{Column, corrupt};

pub fn put(
    transaction: &Transaction<'_>,
    job: JobId,
    key: &AddKey,
    fingerprint: Fingerprint,
) -> rusqlite::Result<usize> {
    let updated = transaction.execute(
        "UPDATE jobs SET add_key = ?2, add_fingerprint = ?3 WHERE id = ?1",
        params![job.to_string(), key.as_str(), fingerprint.0.as_slice()],
    )?;
    if updated == 0 {
        let code = rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY);
        return Err(rusqlite::Error::SqliteFailure(
            code,
            Some("no such job".to_owned()),
        ));
    }
    Ok(updated)
}

/// The keys of `keys` a job holds.
pub fn held(connection: &Connection, keys: &[AddKey]) -> rusqlite::Result<Vec<HeldKey>> {
    let distinct: BTreeSet<&AddKey> = keys.iter().collect();
    let mut statement =
        connection.prepare_cached("SELECT add_key, id, add_fingerprint FROM jobs WHERE add_key = ?1")?;
    let mut found = Vec::new();
    for key in distinct {
        let rows = statement.query_map([key.as_str()], decode)?;
        found.extend(rows.collect::<rusqlite::Result<Vec<_>>>()?);
    }
    Ok(found)
}

fn decode(row: &Row<'_>) -> rusqlite::Result<HeldKey> {
    let (key, job, fingerprint): (String, String, Vec<u8>) = (row.get(0)?, row.get(1)?, row.get(2)?);
    let job: JobId = job
        .parse()
        .map_err(|_| corrupt(Column::new("jobs", "id", 1), None, "it is not a job id"))?;
    let key = AddKey::parse(&key).ok_or_else(|| {
        corrupt(
            Column::new("jobs", "add_key", 0),
            Some(job),
            "it is not an add key",
        )
    })?;
    let fingerprint = fingerprint.try_into().map_err(|_: Vec<u8>| {
        corrupt(
            Column::new("jobs", "add_fingerprint", 2),
            Some(job),
            "it is not a fingerprint",
        )
    })?;
    Ok(HeldKey {
        key,
        job,
        fingerprint: Fingerprint(fingerprint),
    })
}
