use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tokio::sync::watch;

/// Holds the first `exists` call on a path until a second arrives or the
/// test releases it.
#[derive(Debug, Default)]
pub(super) struct Meeting {
    at: Mutex<Option<PathBuf>>,
    progress: watch::Sender<Progress>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Progress {
    arrivals: usize,
    is_released: bool,
}

impl Meeting {
    pub(super) fn set(&self, path: PathBuf) {
        *self.at.lock().expect("meeting lock") = Some(path);
    }

    pub(super) fn arrivals(&self) -> usize {
        self.progress.borrow().arrivals
    }

    /// Completes once a call is held, or one has been.
    pub(super) async fn held(&self) {
        let _ = self
            .progress
            .subscribe()
            .wait_for(|progress| progress.arrivals >= 1)
            .await;
    }

    /// Lets the held call and every later one go.
    pub(super) fn release(&self) {
        self.progress.send_modify(|progress| progress.is_released = true);
    }

    pub(super) async fn meet(&self, file: &Path) {
        if self.at.lock().expect("meeting lock").as_deref() != Some(file) {
            return;
        }
        let mut place = 0;
        self.progress.send_modify(|progress| {
            place = progress.arrivals;
            progress.arrivals += 1;
        });
        if place == 0 {
            let mut progress = self.progress.subscribe();
            let _ = progress
                .wait_for(|now| now.arrivals >= 2 || now.is_released)
                .await;
        }
    }
}
