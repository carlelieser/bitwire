//! A count that tasks wait on to change. It wakes its waiters in the order
//! they began to wait. Tokio's `watch` spreads its waiters over slots it
//! picks at random, so the order it wakes them in, and with it which job
//! takes a free place first, changed from run to run.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::sync::Notify;

#[derive(Default)]
struct Shared {
    count: AtomicU64,
    notify: Notify,
}

/// The count, bumped at each change.
#[derive(Default)]
pub(crate) struct Version(Arc<Shared>);

impl Version {
    /// Counts a change and wakes every task waiting for one.
    pub fn bump(&self) {
        self.0.count.fetch_add(1, Ordering::SeqCst);
        self.0.notify.notify_waiters();
    }

    pub fn get(&self) -> u64 {
        self.0.count.load(Ordering::SeqCst)
    }

    /// Sees each change after this call.
    pub fn subscribe(&self) -> Changes {
        Changes {
            seen: self.get(),
            shared: Arc::clone(&self.0),
        }
    }
}

/// One task's view of a [`Version`].
pub(crate) struct Changes {
    shared: Arc<Shared>,
    seen: u64,
}

impl Changes {
    /// The count now.
    pub fn get(&self) -> u64 {
        self.shared.count.load(Ordering::SeqCst)
    }

    /// Returns once the count differs from the one last seen, and sees it.
    /// Cancelling it loses nothing.
    pub async fn changed(&mut self) {
        loop {
            let notified = self.shared.notify.notified();
            tokio::pin!(notified);
            // Waits from here on, so a bump after the look below wakes it.
            notified.as_mut().enable();
            let count = self.get();
            if count != self.seen {
                self.seen = count;
                return;
            }
            notified.await;
        }
    }
}
