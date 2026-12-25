//! A torrent job's torrent and progress, kept apart from its row so that
//! reading jobs never loads them (schema v24).

use std::sync::Arc;
use std::time::Duration;

use bw_core::ids::JobId;
use bw_core::torrent::{FilePriority, PieceSet, StoredMetainfo, TorrentProgress, TorrentRecord};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use crate::codec::{Column, corrupt, from_sql_int, to_sql_int};

const TORRENT: &str = "torrent";
const INFO: &str = "info";

pub fn put(transaction: &Transaction<'_>, job: JobId, torrent: &TorrentRecord) -> rusqlite::Result<usize> {
    let (kind, bytes) = match &torrent.metainfo {
        Some(StoredMetainfo::Torrent(bytes)) => (Some(TORRENT), Some(bytes.as_slice())),
        Some(StoredMetainfo::Info(bytes)) => (Some(INFO), Some(bytes.as_slice())),
        None => (None, None),
    };
    let placed: String = torrent.placed.iter().map(|path| format!("{path}\0")).collect();
    transaction.execute(
        "INSERT INTO torrents (job_id, kind, metainfo, magnet, placed, priorities)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (job_id) DO UPDATE SET kind = excluded.kind, metainfo = excluded.metainfo,
             magnet = excluded.magnet, placed = excluded.placed",
        params![
            job.to_string(),
            kind,
            bytes,
            torrent.magnet,
            placed.as_bytes(),
            ranks(&torrent.priorities)
        ],
    )
}

/// Rewrites the priorities alone; a job without a stored torrent fails as
/// a missing parent, as a row whose job is missing does.
pub fn put_priorities(
    transaction: &Transaction<'_>,
    job: JobId,
    priorities: &[FilePriority],
) -> rusqlite::Result<usize> {
    let updated = transaction.execute(
        "UPDATE torrents SET priorities = ?2 WHERE job_id = ?1",
        params![job.to_string(), ranks(priorities)],
    )?;
    if updated == 0 {
        let code = rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY);
        return Err(rusqlite::Error::SqliteFailure(
            code,
            Some("the job has no torrent".to_owned()),
        ));
    }
    Ok(updated)
}

pub fn get(connection: &Connection, job: JobId) -> rusqlite::Result<Option<TorrentRecord>> {
    connection
        .query_row(
            "SELECT kind, metainfo, magnet, placed, priorities FROM torrents WHERE job_id = ?1",
            [job.to_string()],
            torrent_from_row,
        )
        .optional()
}

fn torrent_from_row(row: &Row<'_>) -> rusqlite::Result<TorrentRecord> {
    let kind: Option<String> = row.get(0)?;
    let bytes: Option<Vec<u8>> = row.get(1)?;
    let metainfo = match (kind.as_deref(), bytes) {
        (Some(TORRENT), Some(bytes)) => Some(StoredMetainfo::Torrent(Arc::new(bytes))),
        (Some(INFO), Some(bytes)) => Some(StoredMetainfo::Info(Arc::new(bytes))),
        (None, None) => None,
        _ => {
            return Err(corrupt(
                Column::new("torrents", "kind", 0),
                None,
                "it names no metainfo kind",
            ));
        }
    };
    let placed: Vec<u8> = row.get(3)?;
    let placed = String::from_utf8(placed)
        .map_err(|_| corrupt(Column::new("torrents", "placed", 3), None, "it is not text"))?;
    Ok(TorrentRecord {
        metainfo,
        magnet: row.get(2)?,
        placed: split_placed(&placed),
        priorities: priorities(row, 4)?,
    })
}

pub fn put_progress(
    transaction: &Transaction<'_>,
    job: JobId,
    progress: &TorrentProgress,
) -> rusqlite::Result<usize> {
    transaction.execute(
        "INSERT INTO torrent_progress (job_id, pieces, have, uploaded, downloaded, seeded_for_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (job_id) DO UPDATE SET pieces = excluded.pieces,
             have = excluded.have, uploaded = excluded.uploaded, downloaded = excluded.downloaded,
             seeded_for_ms = excluded.seeded_for_ms",
        params![
            job.to_string(),
            progress.have.len(),
            progress.have.bitfield(),
            to_sql_int(progress.uploaded),
            to_sql_int(progress.downloaded),
            to_sql_int(u64::try_from(progress.seeded_for.as_millis()).unwrap_or(u64::MAX)),
        ],
    )
}

pub fn get_progress(connection: &Connection, job: JobId) -> rusqlite::Result<Option<TorrentProgress>> {
    connection
        .query_row(
            "SELECT pieces, have, uploaded, downloaded, seeded_for_ms
             FROM torrent_progress WHERE job_id = ?1",
            [job.to_string()],
            progress_from_row,
        )
        .optional()
}

fn progress_from_row(row: &Row<'_>) -> rusqlite::Result<TorrentProgress> {
    let (pieces, bitfield): (u32, Vec<u8>) = (row.get(0)?, row.get(1)?);
    let have = PieceSet::from_bitfield(&bitfield, pieces).ok_or_else(|| {
        corrupt(
            Column::new("torrent_progress", "have", 1),
            None,
            "it does not hold its pieces",
        )
    })?;
    Ok(TorrentProgress {
        have,
        uploaded: from_sql_int(row.get(2)?),
        downloaded: from_sql_int(row.get(3)?),
        seeded_for: Duration::from_millis(from_sql_int(row.get(4)?)),
    })
}

fn priorities(row: &Row<'_>, column: usize) -> rusqlite::Result<Vec<FilePriority>> {
    let ranks: Vec<u8> = row.get(column)?;
    let priorities: Option<Vec<FilePriority>> = ranks.iter().map(|&byte| priority(byte)).collect();
    priorities.ok_or_else(|| {
        corrupt(
            Column::new("torrents", "priorities", column),
            None,
            "it holds a byte past high",
        )
    })
}

fn ranks(priorities: &[FilePriority]) -> Vec<u8> {
    priorities.iter().map(|&priority| rank(priority)).collect()
}

/// The paths, each ended by a NUL, which no cleaned path holds.
fn split_placed(joined: &str) -> Vec<String> {
    let mut paths: Vec<String> = joined.split('\0').map(str::to_owned).collect();
    paths.pop();
    paths
}

fn rank(priority: FilePriority) -> u8 {
    match priority {
        FilePriority::Skip => 0,
        FilePriority::Low => 1,
        FilePriority::Normal => 2,
        FilePriority::High => 3,
    }
}

fn priority(rank: u8) -> Option<FilePriority> {
    FilePriority::ALL.get(usize::from(rank)).copied()
}
