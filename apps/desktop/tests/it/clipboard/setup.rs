//! A monitor over a fake clipboard and desk, on a manual clock.

use std::sync::Arc;

use bitwire_desktop::clipboard::monitor::{Monitor, Way};
use bw_core::ports::ClockPort;

use super::fakes::{FakeBoard, FakeDesk};
use crate::clock::ManualClock;

pub const LINK: &str = "https://mirror.example/disk.iso";

pub struct Setup {
    pub board: Arc<FakeBoard>,
    pub clock: Arc<ManualClock>,
    pub monitor: Monitor,
}

pub fn setup() -> Setup {
    let board = FakeBoard::new();
    let clock = Arc::new(ManualClock::new());
    let monitor = Monitor::new(board.clone(), clock.clone() as Arc<dyn ClockPort>);
    Setup {
        board,
        clock,
        monitor,
    }
}

pub fn block_on<F: Future>(work: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a runtime")
        .block_on(work)
}

/// Looks once; the first look after the setting goes on only learns the count.
pub fn look(setup: &mut Setup, desk: &FakeDesk) {
    block_on(setup.monitor.look(desk));
}

pub fn toast(urls: &[&str]) -> (Vec<String>, Way) {
    (urls.iter().map(|&url| url.to_owned()).collect(), Way::Toast)
}
