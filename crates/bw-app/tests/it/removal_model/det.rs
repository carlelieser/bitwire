//! Hash maps and sets with fixed keys, so the model walks them in the same
//! order on every run and a seed replays its sequence exactly.

use std::hash::{BuildHasherDefault, DefaultHasher};

pub type HashMap<K, V> = std::collections::HashMap<K, V, BuildHasherDefault<DefaultHasher>>;
pub type HashSet<T> = std::collections::HashSet<T, BuildHasherDefault<DefaultHasher>>;

/// A value tasks wait on, waking its waiters in the order they began to
/// wait: tokio's `watch` wakes them in a random order.
pub struct Signal<T> {
    value: std::sync::Mutex<T>,
    changed: tokio::sync::Notify,
}

impl<T: Default> Default for Signal<T> {
    fn default() -> Self {
        Self {
            value: std::sync::Mutex::default(),
            changed: tokio::sync::Notify::new(),
        }
    }
}

impl<T> Signal<T> {
    pub fn modify(&self, change: impl FnOnce(&mut T)) {
        change(&mut self.value.lock().expect("signal"));
        self.changed.notify_waiters();
    }

    pub fn read<R>(&self, look: impl FnOnce(&T) -> R) -> R {
        look(&self.value.lock().expect("signal"))
    }

    /// Returns once `is_ready` holds of the value.
    pub async fn wait_for(&self, is_ready: impl Fn(&T) -> bool) {
        loop {
            let changed = self.changed.notified();
            let mut changed = std::pin::pin!(changed);
            changed.as_mut().enable();
            if self.read(&is_ready) {
                return;
            }
            changed.await;
        }
    }
}
