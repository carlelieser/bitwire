//! A clean exit runs the scrub the store's durable mark says is owed,
//! even before the scrub that follows the commit has run, within the
//! checkpoint's retries, and clears the mark only when it works. An exit
//! forced by a signal or by the system leaves it to the next start (#622).
//! Once an exit begins, no other scrub starts or tries again (#676).

use std::sync::Arc;
use std::time::Duration;

use bw_app::LoginWarning;
use bw_testkit::fakes::Sleeper;

use super::backed::{Folders, QUIET, RETRIES, quiet_wait, remove};
use super::fixture::{OWED_MARK, Opened};

/// A retry of the scrub's checkpoint, begun or due after `reached`.
fn is_retry_after(reached: Duration) -> impl Fn(&Sleeper) -> bool {
    move |sleeper: &Sleeper| {
        let length = sleeper.due - sleeper.started;
        sleeper.due > reached && RETRIES.contains(&length)
    }
}

/// Stops the engine cleanly, moving the clock to the end of each of the
/// checkpoint's retries as it begins, and gives those waits in order.
async fn stopped_driven(opened: &Opened) -> Vec<Duration> {
    let stopping = opened.engine.stop();
    tokio::pin!(stopping);
    let mut waits = Vec::new();
    loop {
        let reached = opened.clock.elapsed();
        tokio::select! {
            biased;
            () = &mut stopping => return waits,
            sleeper = opened.clock.sleeping(is_retry_after(reached)) => {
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

/// As [`stopped_driven`], but before the clock passes the end of `quiet`,
/// the scrub's quiet wait, it moves there and waits until that scrub has
/// read the mark, so it holds the engine and waits for the lock.
async fn stopped_waking(opened: &Opened, quiet: &Sleeper) -> Vec<Duration> {
    let mut reads = opened.store.read_settings();
    let stopping = opened.engine.stop();
    tokio::pin!(stopping);
    let mut waits = Vec::new();
    loop {
        let reached = opened.clock.elapsed();
        tokio::select! {
            biased;
            () = &mut stopping => return waits,
            sleeper = opened.clock.sleeping(is_retry_after(reached)) => {
                waits.push(sleeper.due - sleeper.started);
                if (reached..sleeper.due).contains(&quiet.due) {
                    let before = reads.borrow_and_update().len();
                    opened.clock.advance_to(quiet.due);
                    let is_read = |keys: &Vec<String>| keys[before..].iter().any(|key| key == OWED_MARK);
                    reads.wait_for(is_read).await.expect("the store reads");
                }
                opened.clock.advance_to(sleeper.due);
            }
        }
    }
}

/// Drops the engine, moving the clock to the end of each retry begun
/// until every task has let it go, and gives those waits in order.
async fn retried_until_gone(opened: Opened) -> Vec<Duration> {
    let mut owed = opened.engine.scrub_owed();
    let clock = Arc::clone(&opened.clock);
    drop(opened);
    let mut waits = Vec::new();
    loop {
        let reached = clock.elapsed();
        tokio::select! {
            biased;
            changed = owed.changed() => if changed.is_err() { return waits },
            sleeper = clock.sleeping(is_retry_after(reached)) => {
                waits.push(sleeper.due - sleeper.started);
                clock.advance_to(sleeper.due);
            }
        }
    }
}

/// #676: the scrub that follows the deletion ends its quiet wait while
/// the exit's scrub waits out its last retry, and reads the mark, so it
/// holds the engine and waits only on the exit's scrub. The exit's retries
/// are the only ones, before the stop returns and after, until the engine
/// is gone.
#[tokio::test]
async fn a_scrub_due_during_the_exits_retries_runs_no_retry_of_its_own() {
    let (_folders, opened) = Folders::opened().await;
    opened.store.fail_checkpoints(usize::MAX);
    remove(&opened).await;
    let quiet = quiet_wait(&opened).await;

    let mut waits = stopped_waking(&opened, &quiet).await;
    assert_eq!(opened.mark().await.as_deref(), Some("1"));
    assert!(*opened.engine.scrub_owed().borrow());
    waits.extend(retried_until_gone(opened).await);

    assert_eq!(waits, RETRIES, "a scrub besides the exit's tried again");
}

/// #676: the scrub that follows the deletion is inside its first retry's
/// wait when the stop begins. That wait ends and its attempt runs, but no
/// further wait or attempt follows: the exit's three retries come next,
/// and are the last.
#[tokio::test]
async fn a_scrub_inside_its_retries_as_the_stop_begins_gives_up_after_its_attempt() {
    let (_folders, opened) = Folders::opened().await;
    opened.store.fail_checkpoints(usize::MAX);
    remove(&opened).await;
    let quiet = quiet_wait(&opened).await;
    opened.clock.advance_to(quiet.due);
    let first = opened.clock.sleeping(is_retry_after(quiet.started)).await;
    assert_eq!(first.started, quiet.due, "the scrub's first retry waits");

    let mut waits = stopped_driven(&opened).await;
    waits.extend(retried_until_gone(opened).await);

    let [first, ..] = RETRIES;
    assert_eq!(
        waits,
        [&[first][..], &RETRIES].concat(),
        "the scrub went on after the stop began"
    );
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
