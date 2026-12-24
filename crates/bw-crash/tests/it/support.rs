//! A data folder, a clock the test sets, and a panic on a thread.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use bw_core::time::Timestamp;
use bw_crash::{Process, Reports, Switch};
use serde_json::Value;

/// The second the next report is written at.
#[derive(Clone, Default)]
pub struct Clock(Arc<AtomicI64>);

impl Clock {
    pub fn set(&self, seconds: i64) {
        self.0.store(seconds, Ordering::SeqCst);
    }
}

/// The engine's hook installed over `data_dir`, timed by the clock.
pub fn installed(data_dir: &Path) -> (Reports, Switch, Clock) {
    let clock = Clock::default();
    let read = clock.clone();
    let reports = Reports::in_data_dir(
        data_dir,
        Arc::new(move || Timestamp(read.0.load(Ordering::SeqCst))),
    );
    let switch = bw_crash::install(reports.clone(), Process::Engine);
    (reports, switch, clock)
}

/// Panics with `message` on a thread of its own, and returns the line of
/// the panic.
pub fn panic_with(message: &str) -> u32 {
    let message = message.to_owned();
    let line = line!() + 1;
    let failed = std::thread::spawn(move || panic!("{message}")).join();
    assert!(failed.is_err(), "the thread panicked");
    line
}

/// The only report saved, as text.
pub fn only_report(reports: &Reports) -> String {
    let saved = reports.list().expect("list the reports");
    assert_eq!(saved.len(), 1, "{saved:?}");
    reports.text(&saved[0]).expect("read the report")
}

/// An object's keys, sorted.
pub fn keys(value: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = value
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    keys
}
