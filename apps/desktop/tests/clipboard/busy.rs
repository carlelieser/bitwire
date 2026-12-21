use std::time::Duration;

use bitwire_desktop::clipboard::busy::{ATTEMPTS, Busy, PAUSE, retry};

use crate::clock::ManualClock;

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a runtime")
}

#[test]
fn a_clipboard_held_for_a_moment_is_read_once_it_is_free() {
    let clock = ManualClock::new();
    let mut tries = 0;

    let read = runtime().block_on(clock.run(
        retry(&clock, || {
            tries += 1;
            if tries < 3 { Err(Busy) } else { Ok("text") }
        }),
        |_| {},
    ));

    assert_eq!((read, tries, clock.elapsed()), (Ok("text"), 3, PAUSE * 2));
}

#[test]
fn a_clipboard_held_through_every_try_is_a_failure_with_why() {
    let clock = ManualClock::new();
    let mut tries = 0;

    let read: Result<(), String> = runtime().block_on(clock.run(
        retry(&clock, || {
            tries += 1;
            Err(Busy)
        }),
        |_| {},
    ));

    assert_eq!(read, Err("Another program is using the clipboard.".to_owned()));
    assert_eq!((tries, clock.elapsed()), (ATTEMPTS, PAUSE * (ATTEMPTS - 1)));
}

#[test]
fn a_free_clipboard_is_read_without_waiting() {
    let clock = ManualClock::new();

    let read = runtime().block_on(clock.run(retry(&clock, || Ok(1)), |_| {}));

    assert_eq!((read, clock.elapsed()), (Ok(1), Duration::ZERO));
}
