//! The engine mark `credentials.scrub_owed`, set while the store's files
//! or its backups may still hold an erased request context or a moved
//! login (ARCHITECTURE §8.1). A commit that erases a sealed context sets
//! it in its own transaction, so the mark is durable before the checkpoint
//! runs and outlives a crash between the two (#570). The store never
//! clears it: only the engine's scrub does, once the log and the backups
//! are clean (#607).

use rusqlite::Transaction;

/// The mark's key, one of the engine's marks.
pub const KEY: &str = "credentials.scrub_owed";

/// Marks the scrub owed in the erasing `transaction`.
pub fn set(transaction: &Transaction<'_>) -> rusqlite::Result<()> {
    let sql = "INSERT INTO settings (key, value) VALUES (?1, '1') ON CONFLICT (key) DO NOTHING";
    transaction.execute(sql, [KEY]).map(drop)
}
