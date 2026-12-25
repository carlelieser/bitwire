//! Emptying the WAL after a commit that erased what must leave the disk at
//! once: a sealed request context, or a private job's row (ARCHITECTURE
//! §8.1). A reader of another connection can hold the WAL, so the store
//! never waits for one: it keeps the truncation owed, and tries again
//! after each later call, once that call's own transaction has ended.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bw_core::ports::StateError;
use rusqlite::{Connection, ErrorCode};

use crate::codec::state_error;

/// How long a statement waits for another connection's lock; the store's
/// connection is opened with it.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// Sets `connection` to wait [`BUSY_TIMEOUT`] for another connection's lock.
pub(crate) fn wait_for_locks(connection: &Connection) -> Result<(), StateError> {
    connection.busy_timeout(BUSY_TIMEOUT).map_err(state_error)
}

/// Whether a commit erased something the WAL still holds.
#[derive(Debug, Default)]
pub(crate) struct OwedTruncation(AtomicBool);

impl OwedTruncation {
    /// The truncation every open owes, for a commit a crash cut off before
    /// its own, made at once unless a reader holds the WAL.
    pub(crate) fn at_open(connection: &Connection) -> Result<Arc<Self>, StateError> {
        let owed = Arc::new(Self(AtomicBool::new(true)));
        owed.settled(Ok(()), connection)?;
        Ok(owed)
    }

    pub(crate) fn owe(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// `done`, after emptying the WAL if a commit owes it.
    pub(crate) fn settled<T>(
        &self,
        done: rusqlite::Result<T>,
        connection: &Connection,
    ) -> Result<T, StateError> {
        let done = done.map_err(state_error)?;
        self.settle(connection).map_err(state_error)?;
        Ok(done)
    }

    /// Empties the WAL if a commit owes it; one a reader holds stays owed.
    fn settle(&self, connection: &Connection) -> rusqlite::Result<()> {
        if !self.0.load(Ordering::SeqCst) {
            return Ok(());
        }
        if is_emptied(connection)? {
            self.0.store(false, Ordering::SeqCst);
        }
        Ok(())
    }
}

/// Tries `wal_checkpoint(TRUNCATE)` without waiting for a reader; whether
/// the WAL was emptied.
fn is_emptied(connection: &Connection) -> rusqlite::Result<bool> {
    connection.busy_timeout(Duration::ZERO)?;
    let busy = connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get::<_, i64>(0));
    connection.busy_timeout(BUSY_TIMEOUT)?;
    match busy {
        Ok(busy) => Ok(busy == 0),
        Err(error) if error.sqlite_error_code() == Some(ErrorCode::DatabaseBusy) => Ok(false),
        Err(error) => Err(error),
    }
}
