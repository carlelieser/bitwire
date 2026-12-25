//! `StatePort` adapter backed by SQLite (ARCHITECTURE §8.1): one database
//! per engine, WAL mode, `synchronous=NORMAL`, embedded forward-only
//! migrations. Queries run on Tokio's blocking pool.

mod add_keys;
mod backup_scrub;
mod by_ids;
mod checksums;
mod codec;
mod counts;
#[cfg(test)]
mod counts_tests;
mod find;
#[cfg(test)]
mod full_tests;
/// The retention pass's queries, public so their plans can be checked.
pub mod history;
mod jobs;
mod kept_options;
mod log;
mod marks;
mod migrate;
mod option_keys;
mod plugin_kv;
#[cfg(test)]
mod plugin_kv_tests;
mod plugin_state;
mod plugins;
mod port;
mod queries;
mod removal_files;
mod removal_work;
mod responses;
mod scrub_mark;
#[cfg(test)]
mod scrub_mark_tests;
mod search_index;
#[cfg(test)]
mod search_index_tests;
mod swarm_options;
mod torrent_hashes;
mod torrents;
mod wal;
#[cfg(test)]
mod wal_tests;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use bw_core::ports::{StateError, StateErrorKind};
use rusqlite::Connection;

pub use marks::{ENGINE_MARKS, ENGINE_MARKS_AT_V26};
pub use migrate::{current_schema, latest_schema};

/// The engine's state database.
#[derive(Clone, Debug)]
pub struct SqliteStore {
    connection: Arc<Mutex<Connection>>,
    /// Where the database is, so its backups can be found; `None` in memory.
    path: Option<Arc<Path>>,
}

impl SqliteStore {
    /// Opens or creates the database at `path` and migrates it.
    pub fn open(path: &Path) -> Result<Self, StateError> {
        let connection = Connection::open(path).map_err(codec::state_error)?;
        Self::configure(connection, Some(path))
    }

    /// A private database that vanishes when the store is dropped.
    pub fn in_memory() -> Result<Self, StateError> {
        let connection = Connection::open_in_memory().map_err(codec::state_error)?;
        Self::configure(connection, None)
    }

    fn configure(mut connection: Connection, path: Option<&Path>) -> Result<Self, StateError> {
        connection
            .execute_batch(
                "PRAGMA journal_mode = WAL;
                 PRAGMA synchronous = NORMAL;
                 PRAGMA foreign_keys = ON;
                 PRAGMA busy_timeout = 5000;
                 PRAGMA secure_delete = ON;",
            )
            .map_err(codec::state_error)?;
        search_index::register(&connection).map_err(codec::state_error)?;
        kept_options::register(&connection).map_err(codec::state_error)?;
        migrate::migrate(&mut connection, path)?;
        jobs::categorize_unsorted(&mut connection).map_err(codec::state_error)?;
        log::recount(&mut connection).map_err(codec::state_error)?;
        wal::truncate_wal_at_open(&connection).map_err(codec::state_error)?;
        Ok(Self {
            connection: Arc::new(Mutex::new(connection)),
            path: path.map(Arc::from),
        })
    }

    /// Where the backup taken before migrating away from `schema` is written.
    pub fn backup_path(path: &Path, schema: u32) -> PathBuf {
        migrate::backup_path(path, schema)
    }

    async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Connection) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, StateError> {
        let connection = Arc::clone(&self.connection);
        let joined = tokio::task::spawn_blocking(move || {
            let mut connection = connection
                .lock()
                .map_err(|_| StateError::new(StateErrorKind::Io, "connection lock poisoned"))?;
            work(&mut connection).map_err(codec::state_error)
        })
        .await;
        joined.map_err(|error| StateError::new(StateErrorKind::Io, format!("store task failed: {error}")))?
    }
}
