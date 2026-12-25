//! A count tasks wait on, waking waiters in the order they began to wait:
//! tokio's `watch` wakes them in a random order, so which job takes a free
//! place first would vary between runs.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::sync::Notify;

#[derive(Default)]
struct Shared {
    count: AtomicU64,
    notify: Notify,
}

#[derive(Default)]
pub(crate) struct Version(Arc<Shared>);

impl Version {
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

pub(crate) struct Changes {
    shared: Arc<Shared>,
    seen: u64,
}

impl Changes {
    pub fn get(&self) -> u64 {
        self.shared.count.load(Ordering::SeqCst)
    }

    /// Returns once the count differs from the one last seen. Cancelling it
    /// loses nothing.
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
