use std::cell::Cell;

use bitwire_desktop::clipboard::watcher::{Display, Restarting, display_of};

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
    fn start(&self) -> Result<Watch, String> {
        self.0.set(self.0.get() + 1);
        Ok(Watch(self.0.get()))
    }
}

#[test]
fn a_working_watcher_is_started_once() {
    let (watcher, starts) = (Restarting::default(), Starts(Cell::new(0)));

    for _ in 0..3 {
        let found = watcher.with(|| starts.start(), |watch| Ok(watch.0));
        assert_eq!(found, Ok(1));
    }
}

#[test]
fn a_watcher_that_failed_is_started_again_on_the_next_use() {
    let (watcher, starts) = (Restarting::default(), Starts(Cell::new(0)));

    let failed = watcher.with(|| starts.start(), |_: &Watch| Err::<u32, _>("gone".to_owned()));
    let next = watcher.with(|| starts.start(), |watch| Ok(watch.0));

    assert_eq!((failed, next), (Err("gone".to_owned()), Ok(2)));
}

#[test]
fn a_start_that_failed_is_tried_again_on_the_next_use() {
    let watcher = Restarting::default();

    let failed = watcher.get(|| Err::<Watch, _>("no display".to_owned()));
    let next = watcher.get(|| Ok(Watch(7))).map(|watch| watch.0);

    assert_eq!((failed.err(), next), (Some("no display".to_owned()), Ok(7)));
}

#[test]
fn a_stopped_watcher_is_started_anew() {
    let (watcher, starts) = (Restarting::default(), Starts(Cell::new(0)));
    watcher.get(|| starts.start()).expect("started");

    watcher.stop();

    assert_eq!(watcher.get(|| starts.start()).map(|watch| watch.0), Ok(2));
}
