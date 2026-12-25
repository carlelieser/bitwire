//! A clean exit runs the scrub the store's durable mark says is owed,
//! even before the scrub that follows the commit has run, within the
//! checkpoint's retries, and clears the mark only when it works. An exit
//! forced by a signal or by the system leaves it to the next start (#622).

use std::time::Duration;

use bw_app::LoginWarning;
use bw_testkit::fakes::Sleeper;

use super::backed::{Folders, QUIET, RETRIES, quiet_wait, remove};
use super::fixture::Opened;

/// Stops the engine cleanly, moving the clock to the end of each of the
/// checkpoint's retries as it begins, and gives those waits in order.
async fn stopped_driven(opened: &Opened) -> Vec<Duration> {
    let stopping = opened.engine.stop();
    tokio::pin!(stopping);
    let mut waits = Vec::new();
    loop {
        let reached = opened.clock.elapsed();
        let is_retry = move |sleeper: &Sleeper| {
            let length = sleeper.due - sleeper.started;
            sleeper.due > reached && RETRIES.contains(&length)
        };
        tokio::select! {
            biased;
            () = &mut stopping => return waits,
            sleeper = opened.clock.sleeping(is_retry) => {
                waits.push(sleeper.due - sleeper.started);
                opened.clock.advance_to(sleeper.due);
            }
        }
    }
}

/// R5: the store has not gone 1 s quiet since the deletion.
#[tokio::test]
async fn a_clean_exit_within_1_s_of_a_deletion_runs_the_scrub_and_clears_the_mark() {
    let (folders, opened) = Folders::opened().await;
    remove(&opened).await;
    let wait = quiet_wait(&opened).await;
    assert_eq!(wait.due - wait.started, QUIET, "the scrub ran before the exit");

    let waits = stopped_driven(&opened).await;

    assert_eq!(waits, Vec::<Duration>::new());
    assert_eq!(opened.mark().await, None);
    assert_eq!(folders.contexts_in_backup(), 0, "the backup holds the context");
    assert!(!*opened.engine.scrub_owed().borrow());
    assert_eq!(opened.engine.login_warnings(), Vec::new());
}

/// R5: an exit whose checkpoint keeps failing waits out the retries, and
/// the mark stays, with its warning.
#[tokio::test]
async fn a_clean_exit_whose_scrub_keeps_failing_waits_out_the_retries_and_keeps_the_mark() {
    let (folders, opened) = Folders::opened().await;
    opened.store.fail_checkpoints(usize::MAX);
    remove(&opened).await;

    let waits = stopped_driven(&opened).await;

    assert_eq!(waits, RETRIES);
    assert_eq!(opened.mark().await.as_deref(), Some("1"));
    assert_eq!(folders.contexts_in_backup(), 1, "the backup was scrubbed");
    assert!(*opened.engine.scrub_owed().borrow());
    let warning = LoginWarning::CredentialsScrubOwed;
    assert_eq!(opened.engine.login_warnings(), vec![warning]);
}

/// R6: the mark alone, with no scrub failed yet.
#[tokio::test]
async fn an_exit_forced_after_a_deletion_leaves_the_scrub_to_the_next_start() {
    let (folders, opened) = Folders::opened().await;
    remove(&opened).await;

    opened.engine.stop_forced().await;

    assert_eq!(
        opened.mark().await.as_deref(),
        Some("1"),
        "the forced exit scrubbed"
    );
    assert_eq!(folders.contexts_in_backup(), 1, "the forced exit scrubbed");
    drop(opened);
    let again = Opened::start(folders.data.path(), folders.folder.path(), &folders.credentials).await;
    assert_eq!(again.mark().await, None);
    assert_eq!(folders.contexts_in_backup(), 0, "the next start left the backup");
    again.engine.stop().await;
}
