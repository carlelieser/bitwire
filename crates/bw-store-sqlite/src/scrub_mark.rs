//! Set in the erasing commit's own transaction, so the mark is durable
//! before the checkpoint runs and outlives a crash between the two. The
//! store never clears it: only the engine's scrub does, once the log and
//! the backups are clean.

use rusqlite::Transaction;

pub const KEY: &str = "credentials.scrub_owed";

pub fn set(transaction: &Transaction<'_>) -> rusqlite::Result<()> {
    let sql = "INSERT INTO settings (key, value) VALUES (?1, '1') ON CONFLICT (key) DO NOTHING";
    transaction.execute(sql, [KEY]).map(drop)
}
