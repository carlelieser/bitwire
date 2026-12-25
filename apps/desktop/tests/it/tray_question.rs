//! The question the close asks about a tray host: a watcher that hangs
//! counts as no host after 5 s, a late answer is never heard, and what the
//! question holds is released at the deadline. Pure, on every system, with
//! a fake bus and tokio's paused clock.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bitwire_desktop::tray_host::{ANSWER_PATIENCE, answered_in_time};
use tokio::time::{Instant, sleep};

/// A fake bus: answers `answer` after `delay`, counting the connections it
/// has open (a guard held while the question lives).
async fn watcher(delay: Duration, answer: bool, open: Arc<AtomicUsize>) -> bool {
    struct Connection(Arc<AtomicUsize>);
    impl Drop for Connection {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }
    open.fetch_add(1, Ordering::SeqCst);
    let _connection = Connection(open);
    sleep(delay).await;
    answer
}

#[test]
fn the_patience_is_the_watchs_5_s() {
    assert_eq!(ANSWER_PATIENCE, Duration::from_secs(5));
}

#[tokio::test(start_paused = true)]
async fn an_answer_within_the_patience_is_the_answer() {
    let open = Arc::new(AtomicUsize::new(0));
    assert!(answered_in_time(watcher(Duration::from_secs(1), true, open.clone())).await);
    assert!(!answered_in_time(watcher(Duration::from_secs(1), false, open)).await);
}

#[tokio::test(start_paused = true)]
async fn a_watcher_that_answers_after_the_patience_counts_as_no_host_at_5_s() {
    let start = Instant::now();
    let open = Arc::new(AtomicUsize::new(0));
    let is_present = answered_in_time(watcher(Duration::from_secs(20), true, open)).await;
    assert!(!is_present, "a late yes must not be heard");
    assert_eq!(start.elapsed(), ANSWER_PATIENCE);
}

#[tokio::test(start_paused = true)]
async fn a_timed_out_question_releases_its_connection() {
    let open = Arc::new(AtomicUsize::new(0));
    answered_in_time(watcher(Duration::from_secs(20), true, open.clone())).await;
    assert_eq!(open.load(Ordering::SeqCst), 0);
}

#[tokio::test(start_paused = true)]
async fn clicks_during_a_hang_each_end_at_their_own_5_s_and_nothing_acts_after() {
    let open = Arc::new(AtomicUsize::new(0));
    let start = Instant::now();
    let acted = Arc::new(AtomicUsize::new(0));
    let mut clicks = Vec::new();
    for click in 0..3u64 {
        let (open, acted) = (open.clone(), acted.clone());
        clicks.push(tokio::spawn(async move {
            sleep(Duration::from_secs(click)).await;
            // The watcher answers yes at 30 s, long after every deadline.
            let late = Duration::from_secs(30 - click);
            if answered_in_time(watcher(late, true, open)).await {
                acted.fetch_add(1, Ordering::SeqCst);
            }
            start.elapsed()
        }));
    }
    for (click, ended) in clicks.into_iter().enumerate() {
        assert_eq!(ended.await.unwrap(), Duration::from_secs(5 + click as u64));
    }
    sleep(Duration::from_secs(60)).await;
    assert_eq!(acted.load(Ordering::SeqCst), 0, "no late answer acts");
    assert_eq!(open.load(Ordering::SeqCst), 0);
}
