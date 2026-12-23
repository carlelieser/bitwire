use std::cell::Cell;
use std::sync::Arc;
use std::time::Duration;

use bitwire_desktop::clipboard::watcher::{Display, FIRST_RETRY, LONGEST_RETRY, Restarting, display_of};
use bw_core::ports::ClockPort;

use crate::clock::ManualClock;
use crate::setup::block_on;

#[test]
fn wayland_is_watched_wherever_it_runs_and_x11_only_without_it() {
    assert_eq!(display_of(true, true), Some(Display::Wayland));
    assert_eq!(display_of(true, false), Some(Display::Wayland));
    assert_eq!(display_of(false, true), Some(Display::X11));
    assert_eq!(display_of(false, false), None);
}

/// A watcher that tells which start made it.
struct Watch(u32);

struct Starts(Cell<u32>);

impl Starts {
    fn new() -> Self {
        Self(Cell::new(0))
    }

    fn start(&self) -> Result<Watch, String> {
        self.0.set(self.0.get() + 1);
        Ok(Watch(self.0.get()))
    }

    fn fail(&self) -> Result<Watch, String> {
        self.0.set(self.0.get() + 1);
        Err("no display".to_owned())
    }
}

fn watcher() -> (Restarting<Watch>, Arc<ManualClock>) {
    let clock = Arc::new(ManualClock::new());
    (Restarting::new(clock.clone()), clock)
}

fn pass(clock: &ManualClock, wait: Duration) {
    block_on(clock.run(clock.sleep(wait), |_| {}));
}

fn broken(_: &Watch) -> Result<u32, String> {
    Err("gone".to_owned())
}

#[test]
fn a_working_watcher_is_started_once() {
    let ((watcher, _clock), starts) = (watcher(), Starts::new());

    for _ in 0..3 {
        let found = watcher.with(|| starts.start(), |watch| Ok(watch.0));
        assert_eq!(found, Ok(1));
    }
}

#[test]
fn a_watcher_that_failed_is_started_again_once_the_first_wait_passed() {
    let ((watcher, clock), starts) = (watcher(), Starts::new());

    let failed = watcher.with(|| starts.start(), broken);
    let too_soon = watcher.with(|| starts.start(), |watch| Ok(watch.0));
    pass(&clock, FIRST_RETRY);
    let next = watcher.with(|| starts.start(), |watch| Ok(watch.0));

    assert_eq!(failed, Err("gone".to_owned()));
    assert_eq!(too_soon, Err("gone".to_owned()));
    assert_eq!(next, Ok(2));
}

#[test]
fn a_start_that_failed_is_not_tried_again_before_its_wait() {
    let ((watcher, clock), starts) = (watcher(), Starts::new());

    let failed = watcher.get(|| starts.fail()).err();
    let too_soon = watcher.get(|| starts.start()).err();
    pass(&clock, FIRST_RETRY - Duration::from_millis(1));
    let still = watcher.get(|| starts.start()).err();
    pass(&clock, Duration::from_millis(1));
    let next = watcher.get(|| starts.start()).map(|watch| watch.0);

    let cause = Some("no display".to_owned());
    assert_eq!((failed, too_soon, still), (cause.clone(), cause.clone(), cause));
    assert_eq!(next, Ok(2));
}

#[test]
fn each_failure_in_a_row_doubles_the_wait_up_to_the_longest() {
    let ((watcher, clock), starts) = (watcher(), Starts::new());
    let mut waits = Vec::new();

    drop(watcher.get(|| starts.fail()));
    while waits.len() < 9 {
        let before = starts.0.get();
        let started_at = clock.now();
        while starts.0.get() == before {
            pass(&clock, Duration::from_millis(500));
            drop(watcher.get(|| starts.fail()));
        }
        waits.push(clock.now() - started_at);
    }

    let seconds: Vec<u64> = waits.iter().map(Duration::as_secs).collect();
    assert_eq!(seconds, [1, 2, 4, 8, 16, 32, 60, 60, 60]);
    assert_eq!(LONGEST_RETRY, Duration::from_secs(60));
}

#[test]
fn a_use_that_works_makes_the_next_failure_wait_the_first_wait_again() {
    let ((watcher, clock), starts) = (watcher(), Starts::new());
    drop(watcher.get(|| starts.fail()));
    pass(&clock, FIRST_RETRY);
    drop(watcher.get(|| starts.fail()));
    pass(&clock, FIRST_RETRY * 2);

    assert_eq!(watcher.with(|| starts.start(), |watch| Ok(watch.0)), Ok(3));
    assert_eq!(watcher.with(|| starts.start(), broken), Err("gone".to_owned()));
    pass(&clock, FIRST_RETRY);

    assert_eq!(watcher.with(|| starts.start(), |watch| Ok(watch.0)), Ok(4));
}

#[test]
fn a_stopped_watcher_is_started_anew_at_once() {
    let ((watcher, _clock), starts) = (watcher(), Starts::new());
    watcher.get(|| starts.start()).expect("started");
    drop(watcher.with(|| starts.start(), broken));

    watcher.stop();

    assert_eq!(watcher.get(|| starts.start()).map(|watch| watch.0), Ok(2));
}
