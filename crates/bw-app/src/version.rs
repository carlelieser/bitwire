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

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::sync::Mutex;
    use std::task::{Context, Poll, Waker};

    use tokio::sync::oneshot;

    use super::*;

    fn poll_once<F: Future<Output = ()>>(future: &mut std::pin::Pin<&mut F>) -> Poll<()> {
        let mut context = Context::from_waker(Waker::noop());
        future.as_mut().poll(&mut context)
    }

    #[tokio::test]
    async fn a_bump_between_subscribe_and_changed_is_seen() {
        let version = Version::default();
        let mut changes = version.subscribe();
        version.bump();

        changes.changed().await;
        assert_eq!(version.get(), 1);
    }

    #[tokio::test]
    async fn cancelling_a_wait_loses_nothing() {
        let version = Version::default();
        let mut changes = version.subscribe();
        {
            let mut waiting = std::pin::pin!(changes.changed());
            assert!(matches!(poll_once(&mut waiting), Poll::Pending));
        }

        version.bump();
        changes.changed().await;
    }

    #[tokio::test]
    async fn a_wait_does_not_return_without_a_bump() {
        let version = Version::default();
        let mut changes = version.subscribe();
        let mut waiting = std::pin::pin!(changes.changed());
        assert!(matches!(poll_once(&mut waiting), Poll::Pending));
    }

    #[tokio::test]
    async fn a_dropped_waiter_does_not_stop_others_waking() {
        let version = Arc::new(Version::default());
        let mut survivor = version.subscribe();
        let (release, gate) = oneshot::channel::<()>();
        let (entered, entered_signal) = oneshot::channel::<()>();
        let task_version = Arc::clone(&version);
        let dropped = tokio::spawn(async move {
            let _ = gate.await;
            let _ = entered.send(());
            let mut changes = task_version.subscribe();
            changes.changed().await;
        });
        let _ = release.send(());
        let _ = entered_signal.await;
        dropped.abort();
        version.bump();
        survivor.changed().await;
    }

    #[tokio::test]
    async fn waiters_wake_in_the_order_they_began_to_wait() {
        let version = Version::default();
        let order = Arc::new(Mutex::new(Vec::new()));
        let mut gates = Vec::new();
        let mut handles = Vec::new();
        for index in 0..3 {
            let mut changes = version.subscribe();
            let (release, gate) = oneshot::channel::<()>();
            let (entered, entered_signal) = oneshot::channel::<()>();
            let recorded = Arc::clone(&order);
            handles.push(tokio::spawn(async move {
                let _ = gate.await;
                let _ = entered.send(());
                changes.changed().await;
                recorded.lock().expect("order lock").push(index);
            }));
            gates.push((release, entered_signal));
        }
        for (release, entered_signal) in gates {
            let _ = release.send(());
            let _ = entered_signal.await;
        }
        version.bump();
        for handle in handles {
            handle.await.expect("waiter task");
        }
        assert_eq!(*order.lock().expect("order lock"), [0, 1, 2]);
    }
}
