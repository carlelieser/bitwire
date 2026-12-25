//! A commit that erases a sealed request context leaves the scrub owed in
//! the store, whose copy taken before the migration still holds the
//! context. The engine scrubs once no such commit has come for 1 s, at
//! most 5 s after the first, and only its scrub clears the mark (#607). A
//! checkpoint that fails on disk is logged when it happens; a busy one is
//! not.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use bw_app::{Data, JobChange, LoginWarning, RequestChange};
use bw_core::ports::{Checkpoint, StorageErrorKind};
use bw_testkit::fakes::{MemoryCredentials, Sleeper};
use rusqlite::Connection;
use tempfile::TempDir;

use super::fixture::{INTERVAL, JOB, Opened, Setup, backup, protected, stored_before};

/// How long the store must go without an erasing commit before the scrub.
const QUIET: Duration = Duration::from_secs(1);
/// The longest the scrub waits after the first erasing commit.
const SOON: Duration = Duration::from_secs(5);
/// The waits before each retry of the scrub's checkpoint.
const RETRIES: [Duration; 3] = [
    Duration::from_millis(100),
    Duration::from_millis(400),
    Duration::from_millis(1_600),
];

struct Folders {
    data: TempDir,
    folder: TempDir,
    credentials: Arc<MemoryCredentials>,
}

impl Folders {
    /// An engine whose start moved the stored link's login into the job's
    /// sealed context, and copied that context into the backup.
    async fn opened() -> (Self, Opened) {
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
    fn contexts_in_backup(&self) -> i64 {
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
async fn quiet_wait(opened: &Opened) -> Sleeper {
    let now = opened.clock.elapsed();
    let is_quiet_wait = move |sleeper: &Sleeper| sleeper.started == now && sleeper.due - now <= QUIET;
    opened.clock.sleeping(is_quiet_wait).await
}

/// Moves the clock to the end of the sleep of `length` begun now.
async fn pass(opened: &Opened, length: Duration) {
    let now = opened.clock.elapsed();
    let is_begun = move |sleeper: &Sleeper| sleeper.started == now && sleeper.due - now == length;
    let sleeper = opened.clock.sleeping(is_begun).await;
    opened.clock.advance_to(sleeper.due);
}

async fn remove(opened: &Opened) {
    opened.engine.remove(JOB, Data::Keep).await.expect("remove");
    let mark = opened.mark().await;
    assert_eq!(mark.as_deref(), Some("1"), "the commit cleared the mark");
}

/// Seals the job's context again, with a new user agent.
async fn reseal(opened: &Opened, agent: u32) {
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

fn store_lines(opened: &Opened) -> Vec<String> {
    let is_store_line = |line: &String| {
        let is_owed = line.starts_with("credentials_scrub_owed");
        is_owed || line.starts_with("store_checkpoint_failed")
    };
    opened.lines().into_iter().filter(is_store_line).collect()
}

fn assert_settled(folders: &Folders, opened: &Opened) {
    assert!(!*opened.engine.scrub_owed().borrow(), "the scrub is still owed");
    assert_eq!(folders.contexts_in_backup(), 0, "the backup holds the context");
    assert_eq!(opened.engine.login_warnings(), Vec::new());
}

/// M1, M2, M3.
#[tokio::test]
async fn a_removed_sign_in_stays_owed_until_the_engines_scrub_clears_it_from_the_backup() {
    let (folders, opened) = Folders::opened().await;
    let mut owed = opened.engine.scrub_owed();

    remove(&opened).await;

    assert_eq!(folders.contexts_in_backup(), 1, "the backup was scrubbed");
    let wait = quiet_wait(&opened).await;
    assert_eq!(wait.due - wait.started, QUIET);
    opened.clock.advance_to(wait.due);
    owed.changed().await.expect("the engine lives");
    assert_eq!(opened.mark().await, None);
    assert_settled(&folders, &opened);
    assert_eq!(store_lines(&opened), Vec::<String>::new());
    opened.engine.stop().await;
}

/// M2: commits that keep erasing put the scrub off, but by no more than
/// 5 s after the first.
#[tokio::test]
async fn erasing_commits_that_keep_coming_put_the_scrub_off_by_at_most_5_s() {
    let (_folders, opened) = Folders::opened().await;
    let first = opened.clock.elapsed();
    let mut owed = opened.engine.scrub_owed();
    reseal(&opened, 0).await;
    assert_eq!(
        opened.mark().await.as_deref(),
        Some("1"),
        "the commit cleared the mark"
    );
    let mut wait = quiet_wait(&opened).await;

    for agent in 1..=5 {
        opened.clock.advance(Duration::from_millis(900));
        reseal(&opened, agent).await;
        wait = quiet_wait(&opened).await;
    }

    assert_eq!(wait.due, first + SOON);
    opened.clock.advance_to(wait.due);
    owed.changed().await.expect("the engine lives");
    assert_eq!(opened.mark().await, None);
    assert!(!*opened.engine.scrub_owed().borrow());
    opened.engine.stop().await;
}

/// The owed scrub's next chance, at the checkpoint interval, settles it.
async fn retried(folders: &Folders, opened: &Opened, owed: &mut tokio::sync::watch::Receiver<bool>) {
    assert_eq!(opened.mark().await.as_deref(), Some("1"));
    assert_eq!(folders.contexts_in_backup(), 1);
    let warning = LoginWarning::CredentialsScrubOwed;
    assert_eq!(opened.engine.login_warnings(), vec![warning]);
    let lines = store_lines(opened);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].starts_with("credentials_scrub_owed"), "{lines:?}");
    opened.store.fail_checkpoints(0);
    opened.store.fail_backup_scrubs(false);
    pass(opened, INTERVAL).await;
    owed.wait_for(|is_owed| !is_owed).await.expect("the engine lives");
    assert_eq!(opened.mark().await, None);
    assert_settled(folders, opened);
}

/// M4.
#[tokio::test]
async fn a_scrub_whose_backup_scrub_fails_stays_owed_with_its_warning_until_its_next_chance() {
    let (folders, opened) = Folders::opened().await;
    opened.store.fail_backup_scrubs(true);
    let mut owed = opened.engine.scrub_owed();
    remove(&opened).await;

    let wait = quiet_wait(&opened).await;
    opened.clock.advance_to(wait.due);
    owed.wait_for(|is_owed| *is_owed).await.expect("the engine lives");

    retried(&folders, &opened, &mut owed).await;
    opened.engine.stop().await;
}

/// M4.
#[tokio::test]
async fn a_scrub_whose_checkpoint_fails_stays_owed_with_its_warning_until_its_next_chance() {
    let (folders, opened) = Folders::opened().await;
    opened.store.fail_checkpoints(usize::MAX);
    let mut owed = opened.engine.scrub_owed();
    remove(&opened).await;

    let wait = quiet_wait(&opened).await;
    opened.clock.advance_to(wait.due);
    for retry in RETRIES {
        pass(&opened, retry).await;
    }
    owed.wait_for(|is_owed| *is_owed).await.expect("the engine lives");

    retried(&folders, &opened, &mut owed).await;
    opened.engine.stop().await;
}

/// M5, M6.
#[tokio::test]
async fn a_commit_whose_checkpoint_fails_on_disk_is_stored_and_logged_once() {
    let (_folders, opened) = Folders::opened().await;
    let failed = Checkpoint::Failed(StorageErrorKind::NoSpace);
    opened.store.report_checkpoints(failed);

    let removed = opened.engine.remove(JOB, Data::Keep).await;

    assert!(removed.is_ok(), "{removed:?}");
    assert!(
        opened.engine.job(JOB).await.is_err(),
        "the removal was not stored"
    );
    let lines = store_lines(&opened);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let is_named = lines[0].starts_with("store_checkpoint_failed { kind: no_space }");
    assert!(is_named, "{lines:?}");
    assert_eq!(opened.mark().await.as_deref(), Some("1"));
    opened.engine.stop().await;
}

/// M6: a busy checkpoint is normal and logs nothing; the scrub that
/// follows clears its mark.
#[tokio::test]
async fn a_commit_whose_checkpoint_is_busy_logs_nothing_and_its_mark_waits_for_the_scrub() {
    let (folders, opened) = Folders::opened().await;
    opened.store.report_checkpoints(Checkpoint::Busy);
    let mut owed = opened.engine.scrub_owed();
    remove(&opened).await;

    let wait = quiet_wait(&opened).await;
    opened.clock.advance_to(wait.due);
    owed.changed().await.expect("the engine lives");

    assert_eq!(opened.mark().await, None);
    assert_settled(&folders, &opened);
    assert_eq!(store_lines(&opened), Vec::<String>::new());
    opened.engine.stop().await;
}
