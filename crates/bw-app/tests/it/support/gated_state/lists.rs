use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use bw_core::ports::{StateError, StateErrorKind};

use super::GatedState;

#[derive(Default)]
pub(super) struct Lists {
    is_holding: AtomicBool,
    /// The read of a query's jobs that waits, counted from 1; none when 0.
    held_read: AtomicUsize,
    failing: AtomicUsize,
    member_reads: AtomicUsize,
    match_reads: AtomicUsize,
}

impl GatedState {
    pub fn hold_lists(&self) {
        self.is_released.send_replace(false);
        self.lists.is_holding.store(true, Ordering::SeqCst);
    }

    pub fn fail_next_view_reads(&self, count: usize) {
        self.lists.failing.store(count, Ordering::SeqCst);
    }

    pub fn member_reads(&self) -> usize {
        self.lists.member_reads.load(Ordering::SeqCst)
    }

    pub fn match_reads(&self) -> usize {
        self.lists.match_reads.load(Ordering::SeqCst)
    }

    pub fn reads_held(&self) -> usize {
        *self.held.borrow()
    }

    /// The `nth` read of a query's jobs in order, counted from the
    /// store's first, waits for [`Self::release`] before it reads.
    pub fn hold_member_read(&self, nth: usize) {
        self.is_released.send_replace(false);
        self.lists.held_read.store(nth, Ordering::SeqCst);
    }

    pub(super) async fn member_read(&self) -> Result<(), StateError> {
        let nth = self.lists.member_reads.fetch_add(1, Ordering::SeqCst) + 1;
        let is_held = nth == self.lists.held_read.load(Ordering::SeqCst);
        self.list_read(is_held).await
    }

    pub(super) async fn match_read(&self) -> Result<(), StateError> {
        self.lists.match_reads.fetch_add(1, Ordering::SeqCst);
        self.list_read(false).await
    }

    pub(super) fn view_read(&self) -> Result<(), StateError> {
        let take_one = |left: usize| left.checked_sub(1);
        let failing = &self.lists.failing;
        match failing.fetch_update(Ordering::SeqCst, Ordering::SeqCst, take_one) {
            Ok(_) => Err(StateError::new(StateErrorKind::Io, crate::support::LEAKY_IO)),
            Err(_) => Ok(()),
        }
    }

    async fn list_read(&self, is_held: bool) -> Result<(), StateError> {
        if is_held || self.lists.is_holding.load(Ordering::SeqCst) {
            self.held.send_modify(|count| *count += 1);
            let mut released = self.is_released.subscribe();
            released
                .wait_for(|is_released| *is_released)
                .await
                .expect("the store outlives its reads");
            self.held.send_modify(|count| *count -= 1);
        }
        self.view_read()
    }
}
