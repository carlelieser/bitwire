//! Rows of `plugin_kv`: each plugin's private key-value store, with the
//! plugin's running total in `plugins.kv_bytes`. A write drops the
//! plugin's expired keys, checks the quota against the total, and keeps
//! the total in the same transaction, so two instances writing at once
//! cannot overrun it and no write reads the plugin's other rows; the
//! expired keys stay dropped when the write is refused.

use bw_core::plugin::PluginId;
use bw_core::ports::{KvKey, KvListing, KvSet, KvWrite, kv_row_bytes};
use bw_core::time::Timestamp;
use rusqlite::types::{ToSqlOutput, ValueRef};
use rusqlite::{Connection, OptionalExtension, ToSql, Transaction, params};

use crate::codec::{from_sql_int, to_sql_int};

/// A key is live when it has no expiry or expires after `?2`.
const LIVE: &str = "(expires_at IS NULL OR expires_at > ?2)";

/// The plugin's expired rows, with what each counted, key and value.
pub(crate) const EXPIRED: &str = "DELETE FROM plugin_kv WHERE plugin_id = ?1 AND expires_at <= ?2
     RETURNING length(CAST(key AS BLOB)), length(value)";
/// What the row a write replaces counted.
pub(crate) const REPLACED: &str =
    "SELECT length(CAST(key AS BLOB)), length(value) FROM plugin_kv WHERE plugin_id = ?1 AND key = ?2";
/// The plugin's running total.
pub(crate) const TOTAL: &str = "SELECT kv_bytes FROM plugins WHERE id = ?1";
/// A deleted row, with what it counted.
const DELETED: &str = "DELETE FROM plugin_kv WHERE plugin_id = ?1 AND key = ?2
     RETURNING length(CAST(key AS BLOB)), length(value)";

pub fn get(connection: &mut Connection, key: &KvKey, now: Timestamp) -> rusqlite::Result<Option<Vec<u8>>> {
    connection
        .query_row(
            &format!("SELECT value FROM plugin_kv WHERE plugin_id = ?1 AND {LIVE} AND key = ?3"),
            params![key.plugin.as_str(), now.0, key.key],
            |row| row.get(0),
        )
        .optional()
}

/// What the rows `statement` returned the key and value lengths of counted.
fn counted(statement: &mut rusqlite::Statement<'_>, values: impl rusqlite::Params) -> rusqlite::Result<u64> {
    let rows = statement.query_map(values, |row| {
        let (key, value): (i64, i64) = (row.get(0)?, row.get(1)?);
        Ok(kv_row_bytes(
            usize::try_from(key).unwrap_or(usize::MAX),
            usize::try_from(value).unwrap_or(usize::MAX),
        ))
    })?;
    rows.sum()
}

fn total(transaction: &Transaction<'_>, plugin: &str) -> rusqlite::Result<Option<u64>> {
    transaction
        .query_row(TOTAL, [plugin], |row| row.get(0).map(from_sql_int))
        .optional()
}

fn keep_total(transaction: &Transaction<'_>, plugin: &str, bytes: u64) -> rusqlite::Result<()> {
    transaction.execute(
        "UPDATE plugins SET kv_bytes = ?2 WHERE id = ?1",
        params![plugin, to_sql_int(bytes)],
    )?;
    Ok(())
}

/// `None` when there is no such plugin.
pub fn set(connection: &mut Connection, write: &KvWrite) -> rusqlite::Result<Option<KvSet>> {
    let transaction = connection.transaction()?;
    let entry = write.entry();
    let plugin = entry.key.plugin.as_str();
    let Some(total) = total(&transaction, plugin)? else {
        return Ok(None);
    };
    let expired = counted(&mut transaction.prepare(EXPIRED)?, params![plugin, write.now().0])?;
    let replaced = counted(
        &mut transaction.prepare(REPLACED)?,
        params![plugin, entry.key.key],
    )?;
    let kept = total.saturating_sub(expired);
    let written = kept.saturating_sub(replaced).saturating_add(write.row_bytes());
    if written > write.quota() {
        keep_total(&transaction, plugin, kept)?;
        transaction.commit()?;
        return Ok(Some(KvSet::QuotaExceeded));
    }
    transaction.execute(
        "INSERT INTO plugin_kv (plugin_id, key, value, expires_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (plugin_id, key) DO UPDATE SET value = excluded.value, expires_at = excluded.expires_at",
        params![
            plugin,
            entry.key.key,
            entry.value,
            entry.expires_at.map(|at| at.0)
        ],
    )?;
    keep_total(&transaction, plugin, written)?;
    transaction.commit()?;
    Ok(Some(KvSet::Stored))
}

pub fn delete(connection: &mut Connection, key: &KvKey) -> rusqlite::Result<()> {
    let transaction = connection.transaction()?;
    let plugin = key.plugin.as_str();
    let removed = counted(&mut transaction.prepare(DELETED)?, params![plugin, key.key])?;
    if let Some(total) = total(&transaction, plugin)? {
        keep_total(&transaction, plugin, total.saturating_sub(removed))?;
    }
    transaction.commit()
}

/// Text bound as raw bytes: a prefix's end need not be UTF-8, and SQLite
/// compares text byte by byte under the key's binary collation.
struct TextBytes<'a>(&'a [u8]);

impl ToSql for TextBytes<'_> {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(ToSqlOutput::Borrowed(ValueRef::Text(self.0)))
    }
}

/// The read behind one listing: a range on the table's `(plugin_id, key)`
/// key, from the listing's start (`?3`) to below its prefix's end (`?5`),
/// so `%` and `_` in a prefix are not patterns and no key outside the
/// page's range is read.
pub(crate) fn listing_query(listing: &KvListing) -> String {
    let from = if listing.start().1 { ">=" } else { ">" };
    let below = if listing.end().is_some() {
        "AND key < ?5"
    } else {
        ""
    };
    format!(
        "SELECT key FROM plugin_kv WHERE plugin_id = ?1 AND key {from} ?3 {below} AND {LIVE}
         ORDER BY key LIMIT ?4"
    )
}

pub fn keys(
    connection: &mut Connection,
    listing: &KvListing,
    now: Timestamp,
) -> rusqlite::Result<Vec<String>> {
    let mut statement = connection.prepare(&listing_query(listing))?;
    let (plugin, start, limit) = (listing.plugin().as_str(), listing.start().0, listing.limit());
    let end = listing.end();
    let end = end.as_deref().map(TextBytes);
    let mut values: Vec<&dyn ToSql> = vec![&plugin, &now.0, &start, &limit];
    if let Some(end) = &end {
        values.push(end);
    }
    let rows = statement.query_map(values.as_slice(), |row| row.get(0))?;
    listing.page(rows)
}

pub fn bytes(connection: &mut Connection, plugin: &PluginId) -> rusqlite::Result<u64> {
    let bytes = connection
        .query_row(TOTAL, [plugin.as_str()], |row| row.get(0).map(from_sql_int))
        .optional()?;
    Ok(bytes.unwrap_or(0))
}
