//! Rows of `plugin_kv`: each plugin's private key-value store. A write
//! drops the plugin's expired keys and checks the quota in the same
//! transaction, so two instances writing at once cannot overrun it; the
//! expired keys stay dropped when the write is refused.

use bw_core::ports::{KV_ROW_OVERHEAD_BYTES, KvKey, KvSet, KvWrite};
use bw_core::time::Timestamp;
use rusqlite::{Connection, OptionalExtension, params};

use crate::codec::to_sql_int;

/// A key is live when it has no expiry or expires after `?2`.
const LIVE: &str = "(expires_at IS NULL OR expires_at > ?2)";

pub fn get(connection: &mut Connection, key: &KvKey, now: Timestamp) -> rusqlite::Result<Option<Vec<u8>>> {
    connection
        .query_row(
            &format!("SELECT value FROM plugin_kv WHERE plugin_id = ?1 AND {LIVE} AND key = ?3"),
            params![key.plugin.as_str(), now.0, key.key],
            |row| row.get(0),
        )
        .optional()
}

pub fn set(connection: &mut Connection, write: &KvWrite) -> rusqlite::Result<KvSet> {
    let transaction = connection.transaction()?;
    let entry = write.entry();
    let plugin = entry.key.plugin.as_str();
    transaction.execute(
        "DELETE FROM plugin_kv WHERE plugin_id = ?1 AND expires_at <= ?2",
        params![plugin, write.now().0],
    )?;
    let others: i64 = transaction.query_row(
        "SELECT COALESCE(SUM(length(CAST(key AS BLOB)) + length(value) + ?3), 0) FROM plugin_kv
         WHERE plugin_id = ?1 AND key != ?2",
        params![plugin, entry.key.key, to_sql_int(KV_ROW_OVERHEAD_BYTES)],
        |row| row.get(0),
    )?;
    let total = others.saturating_add(to_sql_int(write.row_bytes()));
    if total > to_sql_int(write.quota()) {
        transaction.commit()?;
        return Ok(KvSet::QuotaExceeded);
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
    transaction.commit()?;
    Ok(KvSet::Stored)
}

pub fn delete(connection: &mut Connection, key: &KvKey) -> rusqlite::Result<()> {
    connection.execute(
        "DELETE FROM plugin_kv WHERE plugin_id = ?1 AND key = ?2",
        params![key.plugin.as_str(), key.key],
    )?;
    Ok(())
}

/// Keys starting with the prefix in `key`, compared as bytes, so `%` and
/// `_` in a prefix are not patterns.
pub fn keys(connection: &mut Connection, prefix: &KvKey, now: Timestamp) -> rusqlite::Result<Vec<String>> {
    let mut statement = connection.prepare(&format!(
        "SELECT key FROM plugin_kv WHERE plugin_id = ?1 AND {LIVE}
         AND substr(CAST(key AS BLOB), 1, length(CAST(?3 AS BLOB))) = CAST(?3 AS BLOB)
         ORDER BY CAST(key AS BLOB)"
    ))?;
    let rows = statement.query_map(params![prefix.plugin.as_str(), now.0, prefix.key], |row| {
        row.get(0)
    })?;
    rows.collect()
}
