//! The engine mark `credentials.scrub_owed`, set while the store's files
//! may still hold an erased request context or a moved login
//! (ARCHITECTURE §8.1). A commit that erases a sealed context sets it in
//! its own transaction, so the mark is durable before the checkpoint runs
//! and outlives a crash between the two (#570).

use rusqlite::{Connection, Transaction};

/// The mark's key, one of the engine's marks.
pub const KEY: &str = "credentials.scrub_owed";

/// Marks the scrub owed in the erasing `transaction`. Says whether the
/// mark is this commit's own: no earlier commit and none of its writes
/// set it.
pub fn set(transaction: &Transaction<'_>) -> rusqlite::Result<bool> {
    let sql = "INSERT INTO settings (key, value) VALUES (?1, '1') ON CONFLICT (key) DO NOTHING";
    Ok(transaction.execute(sql, [KEY])? == 1)
}

/// What the erasing commit's checkpoint leaves. Once it has emptied the
/// log, a mark of the commit's own is cleared by a commit of its own,
/// which erases nothing and so needs no checkpoint. Any other mark waits
/// for the engine's scrub, which also covers the backups (§7.3). A
/// checkpoint that fails, busy or otherwise, or a clear that fails, leaves
/// the mark owed for that scrub, and the commit stands: its writes are
/// stored.
pub fn settle(connection: &Connection, checkpointed: rusqlite::Result<()>, is_own: bool) {
    if checkpointed.is_ok() && is_own {
        drop(connection.execute("DELETE FROM settings WHERE key = ?1", [KEY]));
    }
}
