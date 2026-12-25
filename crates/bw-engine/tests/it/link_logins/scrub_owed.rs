//! What a move owes the store's files when they cannot be overwritten
//! (A-164): the write-ahead log's checkpoint is tried again after 100 ms,
//! 400 ms and 1.6 s; past that the start goes on, with the scrub marked
//! owed in the move's own commit and a warning, and the scrub is tried
//! again at each checkpoint, at a clean exit and at the next start. The
//! mark clears only once the checkpoint, the purge and the backups' scrub
//! have all worked.

use std::sync::Arc;
use std::time::Duration;

use bw_app::LoginWarning;
use bw_testkit::fakes::MemoryCredentials;
use tempfile::TempDir;

use super::fixture::{INTERVAL, JOB, Opened, PATH, Setup, assert_not_stored, protected, stored_before};

/// The waits before each retry of the checkpoint.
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
    async fn stored() -> Self {
        let (_server, link) = protected().await;
        let data = tempfile::tempdir().expect("data");
        stored_before(&data.path().join("bitwire.db"), &link, "paused:user");
        Self {
            data,
            folder: tempfile::tempdir().expect("folder"),
            credentials: Arc::new(MemoryCredentials::default()),
        }
    }

    fn setup(&self) -> Setup {
        Setup::new(self.data.path(), self.folder.path(), &self.credentials)
    }

    /// An engine whose start moved the login but could never empty the
    /// write-ahead log.
    async fn owed(&self) -> Opened {
        let setup = self.setup();
        setup.store.fail_checkpoints(usize::MAX);
        let (opened, _) = setup.open_driven().await;
        assert_eq!(opened.mark().await.as_deref(), Some("1"), "the scrub is owed");
        opened
    }
}

fn assert_settled(opened: &Opened) {
    assert!(!*opened.engine.scrub_owed().borrow(), "the scrub is still owed");
    assert_eq!(opened.engine.login_warnings(), Vec::new());
}

#[tokio::test]
async fn a_checkpoint_that_fails_once_is_tried_again_after_100_ms() {
    let folders = Folders::stored().await;
    let setup = folders.setup();
    setup.store.fail_checkpoints(1);

    let (opened, waits) = setup.open_driven().await;

    assert_eq!(waits, RETRIES[..1]);
    assert_eq!(opened.mark().await, None);
    assert_settled(&opened);
    assert_not_stored(folders.data.path());
    opened.engine.stop().await;
}

#[tokio::test]
async fn a_checkpoint_that_keeps_failing_leaves_the_scrub_owed_and_the_start_goes_on() {
    let folders = Folders::stored().await;
    let setup = folders.setup();
    setup.store.fail_checkpoints(usize::MAX);

    let (opened, waits) = setup.open_driven().await;

    assert_eq!(waits, RETRIES);
    assert_eq!(opened.mark().await.as_deref(), Some("1"));
    assert!(*opened.engine.scrub_owed().borrow());
    let owed = LoginWarning::CredentialsScrubOwed;
    assert_eq!(opened.engine.login_warnings(), vec![owed]);
    let lines = opened.lines();
    let is_warned = lines
        .iter()
        .any(|line| line.starts_with("credentials_scrub_owed"));
    assert!(is_warned, "{lines:?}");
    assert!(!opened.engine.job(JOB).await.expect("job").input.has_login());
    // The exit tries the scrub again, so it must not wait on the clock.
    opened.store.fail_checkpoints(0);
    opened.engine.stop().await;
}

#[tokio::test]
async fn an_owed_scrub_is_settled_at_the_next_checkpoint() {
    let folders = Folders::stored().await;
    let opened = folders.owed().await;
    opened.store.fail_checkpoints(0);
    let mut owed = opened.engine.scrub_owed();

    let retry = opened
        .clock
        .sleeping(|sleeper| sleeper.due - sleeper.started == INTERVAL);
    opened.clock.advance_to(retry.await.due);
    owed.wait_for(|is_owed| !is_owed).await.expect("the engine lives");

    assert_eq!(opened.mark().await, None);
    assert_settled(&opened);
    assert_not_stored(folders.data.path());
    opened.engine.stop().await;
}

#[tokio::test]
async fn an_owed_scrub_is_settled_at_a_clean_exit() {
    let folders = Folders::stored().await;
    let opened = folders.owed().await;
    opened.store.fail_checkpoints(0);

    opened.engine.stop().await;

    assert_eq!(opened.mark().await, None);
    assert!(!*opened.engine.scrub_owed().borrow());
    assert_not_stored(folders.data.path());
}

#[tokio::test]
async fn an_owed_scrub_is_settled_at_the_next_start() {
    let folders = Folders::stored().await;
    let opened = folders.owed().await;
    opened.store.fail_checkpoints(0);
    opened.store.fail_purges(true);
    opened.engine.stop().await;
    assert_eq!(
        opened.mark().await.as_deref(),
        Some("1"),
        "an exit that fails leaves it owed"
    );
    drop(opened);

    let again = folders.setup().open().await;

    assert_eq!(again.mark().await, None);
    assert_settled(&again);
    assert_not_stored(folders.data.path());
    again.engine.stop().await;
}

#[tokio::test]
async fn a_start_whose_checkpoint_stays_busy_keeps_an_earlier_scrub_owed() {
    let folders = Folders::stored().await;
    let opened = folders.owed().await;
    opened.store.fail_checkpoints(0);
    opened.store.fail_purges(true);
    opened.engine.stop().await;
    drop(opened);
    let setup = folders.setup();
    setup.store.fail_checkpoints(usize::MAX);

    let (again, waits) = setup.open_driven().await;

    assert_eq!(waits, RETRIES);
    assert_eq!(again.mark().await.as_deref(), Some("1"));
    assert!(*again.engine.scrub_owed().borrow());
    let owed = LoginWarning::CredentialsScrubOwed;
    assert_eq!(again.engine.login_warnings(), vec![owed]);
    let lines = again.lines();
    let is_warned = lines
        .iter()
        .any(|line| line.starts_with("credentials_scrub_owed"));
    assert!(is_warned, "{lines:?}");
    let retry = again
        .clock
        .sleeping(|sleeper| sleeper.due - sleeper.started == INTERVAL);
    retry.await;
    again.store.fail_checkpoints(0);
    again.engine.stop().await;
}

#[tokio::test]
async fn an_exit_forced_by_a_signal_leaves_the_scrub_owed_for_the_next_start() {
    let folders = Folders::stored().await;
    let opened = folders.owed().await;
    opened.store.fail_checkpoints(0);

    opened.engine.stop_forced().await;

    assert_eq!(
        opened.mark().await.as_deref(),
        Some("1"),
        "the forced exit tried the scrub"
    );
    assert!(*opened.engine.scrub_owed().borrow());
    drop(opened);
    let again = folders.setup().open().await;
    assert_eq!(again.mark().await, None);
    assert_settled(&again);
    again.engine.stop().await;
}

/// K6: with no mark, the log holds no erased secret, so a checkpoint that
/// cannot finish owes nothing and warns of nothing (#570).
#[tokio::test]
async fn a_start_whose_checkpoints_fail_with_no_scrub_owed_warns_of_nothing() {
    let (server, _) = protected().await;
    let data = tempfile::tempdir().expect("data");
    stored_before(&data.path().join("bitwire.db"), &server.url(PATH), "paused:user");
    let folders = Folders {
        data,
        folder: tempfile::tempdir().expect("folder"),
        credentials: Arc::new(MemoryCredentials::default()),
    };
    let setup = folders.setup();
    setup.store.fail_checkpoints(usize::MAX);

    let opened = setup.open().await;

    assert_eq!(opened.mark().await, None);
    assert_settled(&opened);
    let lines = opened.lines();
    let is_warned = lines
        .iter()
        .any(|line| line.starts_with("credentials_scrub_owed"));
    assert!(!is_warned, "{lines:?}");
    opened.engine.stop().await;
}

#[tokio::test]
async fn a_purge_that_fails_after_a_checkpoint_leaves_the_scrub_owed() {
    let folders = Folders::stored().await;
    let setup = folders.setup();
    setup.store.fail_purges(true);

    let (opened, waits) = setup.open_driven().await;

    assert_eq!(waits, Vec::<Duration>::new(), "the checkpoint worked");
    assert_eq!(opened.mark().await.as_deref(), Some("1"));
    let owed = LoginWarning::CredentialsScrubOwed;
    assert_eq!(opened.engine.login_warnings(), vec![owed]);
    opened.engine.stop().await;
}

#[tokio::test]
async fn a_backup_scrub_that_fails_leaves_the_scrub_owed() {
    let folders = Folders::stored().await;
    let setup = folders.setup();
    setup.store.fail_backup_scrubs(true);

    let (opened, _) = setup.open_driven().await;

    assert_eq!(opened.mark().await.as_deref(), Some("1"));
    let owed = LoginWarning::CredentialsScrubOwed;
    assert_eq!(opened.engine.login_warnings(), vec![owed]);
    opened.engine.stop().await;
}
