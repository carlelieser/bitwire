//! The desktop's own tray host (A-73): a watch that has ended, however it
//! ended, counts as no host, so a window hidden in the tray comes back; off
//! Linux the system tray is always there, and nothing else is ever told.

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::Poll;
use std::time::Duration;

use async_trait::async_trait;
use bitwire_desktop::{SystemTrayHost, TrayHost};
use bw_core::ports::ClockPort;

use super::{STILL_TURNS, TestHost, block_on, hidden};
use crate::activation::fakes::presented;

/// What `answer` gives once it gives it, turning the runtime between polls;
/// `None` if it has given nothing after [`STILL_TURNS`] turns.
async fn until<T>(answer: impl Future<Output = T>) -> Option<T> {
    let mut answer = pin!(answer);
    for _ in 0..STILL_TURNS {
        let polled = poll_fn(|context| Poll::Ready(answer.as_mut().poll(context))).await;
        if let Poll::Ready(given) = polled {
            return Some(given);
        }
        tokio::task::yield_now().await;
    }
    None
}

/// More answers than any host here gives.
const MOST: usize = 8;

/// Every answer `host` gives, in order, until it gives no more, or
/// [`MOST`] of them.
async fn answers_of(host: &SystemTrayHost) -> Vec<bool> {
    let mut answers = Vec::new();
    while answers.len() < MOST
        && let Some(is_present) = until(host.next()).await
    {
        answers.push(is_present);
    }
    answers
}

fn fail() {
    panic!("the watch failed");
}

#[test]
fn a_watch_that_ends_counts_as_no_host_after_what_it_told() {
    let answers = block_on(async {
        let host = SystemTrayHost::following(|tell| async move {
            let _ = tell.send(true);
        });
        answers_of(&host).await
    });

    assert_eq!(answers, [true, false]);
}

#[test]
fn a_watch_that_ends_before_it_tells_anything_counts_as_no_host() {
    let answers = block_on(async {
        let host = SystemTrayHost::following(|_tell| async {});
        answers_of(&host).await
    });

    assert_eq!(answers, [false]);
}

#[test]
fn a_watch_that_panics_counts_as_no_host() {
    let answers = block_on(async {
        let host = SystemTrayHost::following(|tell| async move {
            let _ = tell.send(true);
            fail();
        });
        answers_of(&host).await
    });

    assert_eq!(answers, [true, false]);
}

/// The system tray or menu bar never answers that no host is there, even
/// once it has nothing more to tell, so no window hidden there comes back.
#[cfg(not(target_os = "linux"))]
#[test]
fn off_linux_the_system_tray_is_there_and_nothing_more_is_told() {
    let answers = block_on(async { answers_of(&SystemTrayHost::watch()).await });

    assert_eq!(answers, [true]);
}

/// The system's tray host, following a watch a test gives it, with each
/// answer it gave.
struct Followed {
    host: SystemTrayHost,
    said: Mutex<Vec<bool>>,
}

#[async_trait]
impl TrayHost for Followed {
    async fn next(&self) -> bool {
        let is_present = self.host.next().await;
        self.said
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(is_present);
        is_present
    }
}

impl TestHost for Followed {
    /// Once it has said that no host is there, which is all a watch's end
    /// tells.
    fn has_told_all(&self) -> bool {
        self.said
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&false)
    }
}

#[test]
fn a_watch_whose_stream_ends_at_4_s_shows_the_hidden_window_at_14_s() {
    let started = hidden();
    let clock = Arc::clone(&started.clock);
    let host = SystemTrayHost::following(move |tell| async move {
        let _ = tell.send(true);
        clock.sleep(Duration::from_secs(4)).await;
    });
    started.set_up_on(Arc::new(Followed {
        host,
        said: Mutex::new(Vec::new()),
    }));

    let waits = started.run_out();

    assert_eq!(waits, [Duration::from_secs(4), Duration::from_secs(14)]);
    assert_eq!(started.activator.told(), [presented("main", None)]);
    assert!(started.dock_is_shown());
}
