//! The removed jobs Undo holds, in memory only. A removal stays open while
//! anything that uses it runs (the call that removes, each batch of it, a
//! restore), and for `undo_window` after the last of them ends; it closes
//! then, or at once when it holds nothing.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Instant;

use bw_core::ids::{JobId, RemovalId};
use bw_core::path::TargetPath;
use bw_core::ports::Trashed;

use crate::AppError;
use crate::claims::{Claim, claims_at};
use crate::undo::Removed;

#[derive(Debug, Default)]
pub(crate) struct Removals {
    open: Mutex<HashMap<RemovalId, Held>>,
    /// Told each time a batch has dealt with its records' data.
    settled: tokio::sync::Notify,
    /// Jobs whose file work ended while the store refused to clear what
    /// they owed: the next removal's commit clears it, before another job
    /// can be removed on their names.
    uncleared: Mutex<Vec<JobId>>,
}

#[derive(Debug)]
struct Held {
    /// How many calls, batches and restores use it now.
    users: usize,
    /// When its window closes once nothing uses it.
    until: Option<Instant>,
    /// A final removal holds names only until its files are dealt with.
    is_final: bool,
    jobs: Vec<Removed>,
}

impl Held {
    fn is_open(&self, now: Instant) -> bool {
        self.users > 0 || self.until.is_some_and(|until| now < until)
    }
}

impl Removals {
    /// Opens removal `id`, empty and used by the call that opens it.
    pub fn open(&self, id: RemovalId, is_final: bool) {
        let held = Held {
            users: 1,
            until: None,
            is_final,
            jobs: Vec::new(),
        };
        self.lock().insert(id, held);
    }

    /// Uses removal `id` while it is open at `now`, so it stays open
    /// until [`Removals::release`]. Whether it was open.
    pub fn use_open(&self, id: RemovalId, now: Instant) -> bool {
        let mut open = self.lock();
        close_by(&mut open, now);
        open.get_mut(&id).map(|held| held.users += 1).is_some()
    }

    /// Ends one use of removal `id`. When none is left, its window starts,
    /// to close at `until`, or it is forgotten when it holds nothing or is
    /// final. Whether a window started.
    pub fn release(&self, id: RemovalId, until: Instant) -> bool {
        let mut open = self.lock();
        let Some(held) = open.get_mut(&id) else {
            return false;
        };
        held.users = held.users.saturating_sub(1);
        if held.users > 0 {
            return false;
        }
        if held.jobs.is_empty() || held.is_final {
            open.remove(&id);
            return false;
        }
        held.until = Some(until);
        true
    }

    /// Adds the records of a batch about to be stored, so their names are
    /// held before the jobs leave the list.
    pub fn add(&self, id: RemovalId, removed: Vec<Removed>) {
        if let Some(held) = self.lock().get_mut(&id) {
            held.jobs.extend(removed);
        }
    }

    /// Keeps, of the records of `jobs`, those `keep` says can come back.
    pub fn settle(&self, id: RemovalId, jobs: &HashSet<JobId>, keep: impl FnMut(&mut Removed) -> bool) {
        self.settle_held(id, jobs, keep);
        self.settled.notify_waiters();
    }

    fn settle_held(&self, id: RemovalId, jobs: &HashSet<JobId>, mut keep: impl FnMut(&mut Removed) -> bool) {
        if let Some(held) = self.lock().get_mut(&id) {
            held.jobs.retain_mut(|removed| {
                if !jobs.contains(&removed.job.id) {
                    return true;
                }
                removed.is_settled = keep(removed);
                removed.is_settled
            });
        }
    }

    /// What `make` makes of the first `count` records of removal `id`
    /// whose batches dealt with their data.
    pub fn peek<T>(&self, id: RemovalId, count: usize, make: impl FnOnce(&mut [Removed]) -> T) -> T {
        let mut open = self.lock();
        let held = open.get_mut(&id).map_or(&mut [][..], |held| &mut held.jobs[..]);
        let settled = held.iter().take_while(|removed| removed.is_settled).count();
        let end = count.min(settled);
        make(&mut held[..end])
    }

    /// Where the files of the first `count` records of removal `id` are,
    /// once their batches have dealt with them; none once it holds none.
    pub async fn settled_files(&self, id: RemovalId, count: usize) -> Vec<(JobId, Files)> {
        loop {
            let mut settled = std::pin::pin!(self.settled.notified());
            settled.as_mut().enable();
            let files = self.peek(id, count, |records| {
                records.iter().map(file_of).collect::<Vec<_>>()
            });
            if !files.is_empty() || self.left(id) == 0 {
                return files;
            }
            settled.await;
        }
    }

    /// Takes the first `count` records of removal `id` out, as their jobs
    /// are back on the list.
    pub fn take_first(&self, id: RemovalId, count: usize) -> Vec<Removed> {
        let mut open = self.lock();
        let Some(held) = open.get_mut(&id) else {
            return Vec::new();
        };
        held.jobs.drain(..count.min(held.jobs.len())).collect()
    }

    /// Whether removal `id` holds jobs Undo can bring back.
    pub fn can_restore(&self, id: RemovalId) -> bool {
        let open = self.lock();
        open.get(&id)
            .is_some_and(|held| !held.is_final && !held.jobs.is_empty())
    }

    /// How many records removal `id` still holds.
    pub fn left(&self, id: RemovalId) -> usize {
        self.lock().get(&id).map_or(0, |held| held.jobs.len())
    }

    /// Forgets every removal whose window closed by `now`.
    pub fn close(&self, now: Instant) {
        close_by(&mut self.lock(), now);
    }

    /// What removed jobs hold while Undo can bring them back: a torrent
    /// job's folder and part store too.
    pub fn held_claims(&self, now: Instant) -> Result<Vec<Claim>, AppError> {
        let mut open = self.lock();
        close_by(&mut open, now);
        let mut claims = Vec::new();
        for removed in open.values().flat_map(|held| &held.jobs) {
            claims.extend(claims_at(&removed.target, &removed.job)?);
        }
        Ok(claims)
    }

    /// Keeps `ids` for the next removal's commit to clear.
    pub(crate) fn clear_later(&self, ids: impl IntoIterator<Item = JobId>) {
        self.uncleared.lock().expect("uncleared").extend(ids);
    }

    pub(crate) fn take_uncleared(&self) -> Vec<JobId> {
        std::mem::take(&mut *self.uncleared.lock().expect("uncleared"))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<RemovalId, Held>> {
        self.open.lock().expect("removals lock")
    }
}

/// Where a record's files are, for a restore to bring them back first:
/// its file, then a torrent's files that went to the Trash.
pub(crate) fn file_of(removed: &Removed) -> (JobId, Files) {
    let own = (removed.target.clone(), removed.trashed.clone());
    let torrent = removed
        .files
        .iter()
        .map(|(file, trashed)| (file.clone(), Some(trashed.clone())));
    (removed.job.id, std::iter::once(own).chain(torrent).collect())
}

/// A removed job's files, each with how it left for the Trash, if it did.
pub(crate) type Files = Vec<(TargetPath, Option<Trashed>)>;

fn close_by(open: &mut HashMap<RemovalId, Held>, now: Instant) {
    open.retain(|_, held| held.is_open(now));
}
