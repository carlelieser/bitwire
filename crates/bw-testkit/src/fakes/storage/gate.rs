use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use tokio::sync::watch;

/// Holds the next call it is set for until the test lets it through.
#[derive(Debug)]
pub(super) struct Gate {
    is_set: AtomicBool,
    /// Calls let through before the one held.
    passing: AtomicUsize,
    /// Calls held now.
    held: watch::Sender<usize>,
    is_open: watch::Sender<bool>,
}

impl Default for Gate {
    fn default() -> Self {
        Self {
            is_set: AtomicBool::new(false),
            passing: AtomicUsize::new(0),
            held: watch::Sender::new(0),
            is_open: watch::Sender::new(true),
        }
    }
}

impl Gate {
    pub(super) fn set(&self) {
        self.set_after(0);
    }

    /// Holds the call after the next `passing`.
    pub(super) fn set_after(&self, passing: usize) {
        self.passing.store(passing, Ordering::SeqCst);
        self.is_open.send_replace(false);
        self.is_set.store(true, Ordering::SeqCst);
    }

    pub(super) fn open(&self) {
        self.is_open.send_replace(true);
    }

    /// Once a call waits at the gate.
    pub(super) async fn reached(&self) {
        let mut held = self.held.subscribe();
        held.wait_for(|count| *count > 0)
            .await
            .expect("the storage outlives the wait");
    }

    pub(super) async fn pass(&self) {
        if !self.is_set.load(Ordering::SeqCst) {
            return;
        }
        let passing = self.passing.load(Ordering::SeqCst);
        if passing > 0 {
            self.passing.store(passing - 1, Ordering::SeqCst);
            return;
        }
        if !self.is_set.swap(false, Ordering::SeqCst) {
            return;
        }
        self.held.send_modify(|count| *count += 1);
        let mut open = self.is_open.subscribe();
        open.wait_for(|is_open| *is_open)
            .await
            .expect("the storage outlives its calls");
        self.held.send_modify(|count| *count -= 1);
    }
}
