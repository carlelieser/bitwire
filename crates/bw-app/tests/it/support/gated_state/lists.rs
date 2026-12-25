//! [`GatedState`]'s holds and faults of the reads a list view makes: of a
//! query's members, of which jobs it matches, and of jobs by id.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use bw_core::ports::{JobQuery, StateError, StateErrorKind};

use super::GatedState;

#[derive(Default)]
pub(super) struct Lists {
    is_holding: AtomicBool,
    /// The read of a query's jobs that waits, counted from 1; none when 0.
    held_read: AtomicUsize,
    /// Reads of lists or of jobs by id still to fail.
    failing: AtomicUsize,
    /// The most ids a list read may name; none when 0.
    most_ids: AtomicUsize,
    member_reads: AtomicUsize,
    match_reads: AtomicUsize,
}

impl GatedState {
    /// Every read of a list of jobs from now on waits for
    /// [`Self::release`] before it reads.
    pub fn hold_lists(&self) {
        self.is_released.send_replace(false);
        self.lists.is_holding.store(true, Ordering::SeqCst);
    }

    /// The next `count` reads of lists of jobs, or of jobs by id, fail as
    /// a failing disk.
    pub fn fail_next_view_reads(&self, count: usize) {
        self.lists.failing.store(count, Ordering::SeqCst);
    }

    /// A list read naming more than `most` ids fails, as a store bound to
    /// that many variables in one statement.
    pub fn refuse_ids_over(&self, most: usize) {
        self.lists.most_ids.store(most, Ordering::SeqCst);
    }

    /// How many reads of a query's jobs in order were made.
    pub fn member_reads(&self) -> usize {
        self.lists.member_reads.load(Ordering::SeqCst)
    }

    /// How many reads of which jobs a query matches were made.
    pub fn match_reads(&self) -> usize {
        self.lists.match_reads.load(Ordering::SeqCst)
    }

    /// How many reads wait at a hold now.
    pub fn reads_held(&self) -> usize {
        *self.held.borrow()
    }

    /// The `nth` read of a query's jobs in order, counted from the
    /// store's first, waits for [`Self::release`] before it reads.
    pub fn hold_member_read(&self, nth: usize) {
        self.is_released.send_replace(false);
        self.lists.held_read.store(nth, Ordering::SeqCst);
    }

    pub(super) async fn member_read(&self, query: &JobQuery) -> Result<(), StateError> {
        let nth = self.lists.member_reads.fetch_add(1, Ordering::SeqCst) + 1;
        let is_held = nth == self.lists.held_read.load(Ordering::SeqCst);
        self.list_read(query, is_held).await
    }

    pub(super) async fn match_read(&self, query: &JobQuery) -> Result<(), StateError> {
        self.lists.match_reads.fetch_add(1, Ordering::SeqCst);
        self.list_read(query, false).await
    }

    /// Fails one read, while reads are set to fail.
    pub(super) fn view_read(&self) -> Result<(), StateError> {
        let take_one = |left: usize| left.checked_sub(1);
        let failing = &self.lists.failing;
        match failing.fetch_update(Ordering::SeqCst, Ordering::SeqCst, take_one) {
            Ok(_) => Err(StateError::new(StateErrorKind::Io, crate::support::LEAKY_IO)),
            Err(_) => Ok(()),
        }
    }

    async fn list_read(&self, query: &JobQuery, is_held: bool) -> Result<(), StateError> {
        if is_held || self.lists.is_holding.load(Ordering::SeqCst) {
            self.held.send_modify(|count| *count += 1);
            let mut released = self.is_released.subscribe();
            released
                .wait_for(|is_released| *is_released)
                .await
                .expect("the store outlives its reads");
            self.held.send_modify(|count| *count -= 1);
        }
        let most = self.lists.most_ids.load(Ordering::SeqCst);
        if most > 0 && query.filter.ids.len() > most {
            return Err(StateError::new(StateErrorKind::Io, "too many SQL variables"));
        }
        self.view_read()
    }
}
