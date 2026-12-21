use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::sync::Notify;

/// Holds the first `exists` call on a path until a second arrives.
#[derive(Debug, Default)]
pub(super) struct Meeting {
    at: Mutex<Option<(PathBuf, Duration)>>,
    arrivals: AtomicUsize,
    notify: Notify,
}

impl Meeting {
    pub(super) fn set(&self, path: PathBuf, wait: Duration) {
        *self.at.lock().expect("meeting lock") = Some((path, wait));
    }

    pub(super) fn arrivals(&self) -> usize {
        self.arrivals.load(Ordering::SeqCst)
    }

    pub(super) async fn meet(&self, file: &Path) {
        let wait = match &*self.at.lock().expect("meeting lock") {
            Some((path, wait)) if path == file => *wait,
            _ => return,
        };
        match self.arrivals.fetch_add(1, Ordering::SeqCst) {
            0 => drop(tokio::time::timeout(wait, self.notify.notified()).await),
            1 => self.notify.notify_one(),
            _ => {}
        }
    }
}
