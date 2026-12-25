//! The tray follows the engine on a connection of its own: when that
//! stream ends, or a step fails, it starts again after a wait, so a stream
//! that ended alone leaves no tray stuck on what it last heard (A-2).

use std::sync::atomic::{AtomicUsize, Ordering};

use bitwire_desktop::logged::Why;
use bitwire_desktop::tray::{RETRY, again_and_again};
use tokio::sync::Notify;

use crate::clock::ManualClock;

#[tokio::test]
async fn the_tray_follows_again_after_its_stream_ends_or_a_step_fails() {
    let clock = ManualClock::new();
    let runs = AtomicUsize::new(0);
    let third = Notify::new();
    let once = || {
        let run = runs.fetch_add(1, Ordering::SeqCst) + 1;
        if run == 3 {
            third.notify_one();
        }
        async move {
            // The third run stays open, so no third wait starts while the
            // test hears of it.
            if run == 3 {
                std::future::pending::<()>().await;
            }
            match run {
                2 => Err(("the tray can't load the downloads", Why::Said("a test"))),
                _ => Ok(()),
            }
        }
    };
    let mut wakes = Vec::new();

    clock
        .run(
            async {
                tokio::select! {
                    () = again_and_again(once, &clock) => panic!("the tray stopped following"),
                    () = third.notified() => {}
                }
            },
            |wake| wakes.push(wake),
        )
        .await;

    assert_eq!(runs.load(Ordering::SeqCst), 3);
    assert_eq!(wakes, [RETRY, RETRY * 2]);
}
