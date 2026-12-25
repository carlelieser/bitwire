//! An engine whose start moved the stored link's login into the job's
//! sealed context and copied that context into the backup, the commits
//! that erase it, and the waits of the scrub that follows them (#607).

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use bw_app::{Data, JobChange, RequestChange};
use bw_testkit::fakes::{MemoryCredentials, Sleeper};
use rusqlite::Connection;
use tempfile::TempDir;

use super::fixture::{JOB, Opened, Setup, backup, protected, stored_before};

/// How long the store must go without an erasing commit before the scrub.
pub const QUIET: Duration = Duration::from_secs(1);
/// The longest the scrub waits after the first erasing commit.
pub const SOON: Duration = Duration::from_secs(5);
/// The waits before each retry of the scrub's checkpoint.
pub const RETRIES: [Duration; 3] = [
    Duration::from_millis(100),
    Duration::from_millis(400),
    Duration::from_millis(1_600),
];

pub struct Folders {
    pub data: TempDir,
    pub folder: TempDir,
    pub credentials: Arc<MemoryCredentials>,
}

impl Folders {
    /// An engine whose start moved the stored link's login into the job's
    /// sealed context, and copied that context into the backup.
    pub async fn opened() -> (Self, Opened) {
        let (_server, link) = protected().await;
        let data = tempfile::tempdir().expect("data");
        stored_before(&data.path().join("bitwire.db"), &link, "paused:user");
        let folders = Self {
            data,
            folder: tempfile::tempdir().expect("folder"),
            credentials: Arc::new(MemoryCredentials::default()),
        };
        let setup = Setup::new(folders.data.path(), folders.folder.path(), &folders.credentials);
        let opened = setup.open().await;
        assert_eq!(folders.contexts_in_backup(), 1, "the backup holds the context");
        (folders, opened)
    }

    /// How many rows of the backup hold the job's sealed context.
    pub fn contexts_in_backup(&self) -> i64 {
        contexts_in(&backup(self.data.path()))
    }
}

fn contexts_in(path: &Path) -> i64 {
    let copy = Connection::open(path).expect("the backup");
    let sql = "SELECT count(*) FROM request_ctx WHERE job_id = ?1";
    copy.query_row(sql, [JOB.to_string()], |row| row.get(0))
        .expect("count")
}

/// The scrub's wait for a quiet store, begun now.
pub async fn quiet_wait(opened: &Opened) -> Sleeper {
    let now = opened.clock.elapsed();
    let is_quiet_wait = move |sleeper: &Sleeper| sleeper.started == now && sleeper.due - now <= QUIET;
    opened.clock.sleeping(is_quiet_wait).await
}

/// Moves the clock to the end of the sleep of `length` begun now.
pub async fn pass(opened: &Opened, length: Duration) {
    let now = opened.clock.elapsed();
    let is_begun = move |sleeper: &Sleeper| sleeper.started == now && sleeper.due - now == length;
    let sleeper = opened.clock.sleeping(is_begun).await;
    opened.clock.advance_to(sleeper.due);
}

pub async fn remove(opened: &Opened) {
    opened.engine.remove(JOB, Data::Keep).await.expect("remove");
    let mark = opened.mark().await;
    assert_eq!(mark.as_deref(), Some("1"), "the commit cleared the mark");
}

/// Seals the job's context again, with a new user agent.
pub async fn reseal(opened: &Opened, agent: u32) {
    let request = RequestChange {
        user_agent: Some(Some(format!("Agent/{agent}"))),
        ..RequestChange::default()
    };
    let change = JobChange {
        request,
        ..JobChange::default()
    };
    opened.engine.update_job(JOB, change).await.expect("update");
}
