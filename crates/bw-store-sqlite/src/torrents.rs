//! A torrent job's torrent and progress, kept apart from its row so that
//! reading jobs never loads them (schema v20).

use std::sync::Arc;
use std::time::Duration;

use bw_core::ids::JobId;
use bw_core::torrent::{FilePriority, PieceSet, StoredMetainfo, TorrentProgress, TorrentRecord};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use crate::codec::{corrupt, from_sql_int, to_sql_int};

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
        "INSERT INTO torrents (job_id, kind, metainfo, magnet, placed) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (job_id) DO UPDATE SET kind = excluded.kind, metainfo = excluded.metainfo,
             magnet = excluded.magnet, placed = excluded.placed",
        params![job.to_string(), kind, bytes, torrent.magnet, placed.as_bytes()],
    )
}

pub fn get(connection: &mut Connection, job: JobId) -> rusqlite::Result<Option<TorrentRecord>> {
    connection
        .query_row(
            "SELECT kind, metainfo, magnet, placed FROM torrents WHERE job_id = ?1",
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
        (kind, _) => return Err(corrupt(0, "torrent kind", kind.unwrap_or_default())),
    };
    let placed: Vec<u8> = row.get(3)?;
    let placed =
        String::from_utf8(placed).map_err(|_| corrupt(3, "placed paths", "bytes that are not text"))?;
    Ok(TorrentRecord {
        metainfo,
        magnet: row.get(2)?,
        placed: split_placed(&placed),
    })
}

pub fn put_progress(
    transaction: &Transaction<'_>,
    job: JobId,
    progress: &TorrentProgress,
) -> rusqlite::Result<usize> {
    let priorities: Vec<u8> = progress
        .priorities
        .iter()
        .map(|&priority| rank(priority))
        .collect();
    transaction.execute(
        "INSERT INTO torrent_progress (job_id, priorities, pieces, have, uploaded, downloaded, seeded_for_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (job_id) DO UPDATE SET priorities = excluded.priorities, pieces = excluded.pieces,
             have = excluded.have, uploaded = excluded.uploaded, downloaded = excluded.downloaded,
             seeded_for_ms = excluded.seeded_for_ms",
        params![
            job.to_string(),
            priorities,
            progress.have.len(),
            progress.have.bitfield(),
            to_sql_int(progress.uploaded),
            to_sql_int(progress.downloaded),
            to_sql_int(u64::try_from(progress.seeded_for.as_millis()).unwrap_or(u64::MAX)),
        ],
    )
}

pub fn get_progress(connection: &mut Connection, job: JobId) -> rusqlite::Result<Option<TorrentProgress>> {
    connection
        .query_row(
            "SELECT priorities, pieces, have, uploaded, downloaded, seeded_for_ms
             FROM torrent_progress WHERE job_id = ?1",
            [job.to_string()],
            progress_from_row,
        )
        .optional()
}

fn progress_from_row(row: &Row<'_>) -> rusqlite::Result<TorrentProgress> {
    let ranks: Vec<u8> = row.get(0)?;
    let priorities: Option<Vec<FilePriority>> = ranks.iter().map(|&byte| priority(byte)).collect();
    let priorities = priorities.ok_or_else(|| corrupt(0, "file priorities", "a byte past high"))?;
    let (pieces, bitfield): (u32, Vec<u8>) = (row.get(1)?, row.get(2)?);
    let have = PieceSet::from_bitfield(&bitfield, pieces)
        .ok_or_else(|| corrupt(2, "piece bitfield", &format!("{} bytes", bitfield.len())))?;
    Ok(TorrentProgress {
        priorities,
        have,
        uploaded: from_sql_int(row.get(3)?),
        downloaded: from_sql_int(row.get(4)?),
        seeded_for: Duration::from_millis(from_sql_int(row.get(5)?)),
    })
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
